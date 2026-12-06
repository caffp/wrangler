use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use futures::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::{AppResult, WranglerError};
use crate::models::AppUpdateInfo;

pub const DEFAULT_GITHUB_REPO: &str = "caffp/wrangler";
pub const DEFAULT_GITHUB_API: &str = "https://api.github.com";
pub const CURRENT_APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Parse a SemVer-like string (`v1.2.3`, `1.2.3-beta.1`) into `(major, minor, patch, is_prerelease)`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, is_pre) = match trimmed.split_once('-') {
        Some((c, _)) => (c, true),
        None => (trimmed, false),
    };
    let core = core.split('+').next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch, is_pre))
}

/// Returns true strictly when `latest` is a newer version than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some((c_maj, c_min, c_pat, c_pre)), Some((l_maj, l_min, l_pat, l_pre))) => {
            if (l_maj, l_min, l_pat) != (c_maj, c_min, c_pat) {
                (l_maj, l_min, l_pat) > (c_maj, c_min, c_pat)
            } else {
                // Same numeric triple: stable release is newer than a prerelease
                c_pre && !l_pre
            }
        }
        _ => {
            let c = current.trim().trim_start_matches(['v', 'V']);
            let l = latest.trim().trim_start_matches(['v', 'V']);
            !l.is_empty() && l != c
        }
    }
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn select_windows_installer(assets: &[GhAsset]) -> Option<&GhAsset> {
    // 1. Prefer NSIS setup `.exe` (smooth per-user Windows 11 in-place upgrade)
    if let Some(setup_exe) = assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower.ends_with(".exe") && lower.contains("setup")
    }) {
        return Some(setup_exe);
    }
    if let Some(any_exe) = assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
    {
        return Some(any_exe);
    }
    // 2. Fallback to WiX `.msi`
    assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
}

fn select_checksum_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower == "sha256sums.txt" || lower.ends_with(".sha256") || lower.contains("sha256")
    })
}

/// Strip the GitHub-only installer download table from a release body so the in-app
/// updater displays clean release notes only.
pub fn extract_release_notes(raw_body: &str) -> String {
    let mut text = raw_body.replace("\r\n", "\n");

    // 1. Strip explicit marker block if present
    const START_MARKER: &str = "<!-- wrangler-downloads:start -->";
    const END_MARKER: &str = "<!-- wrangler-downloads:end -->";
    if let (Some(start), Some(end)) = (text.find(START_MARKER), text.find(END_MARKER)) {
        if end > start {
            let before = &text[..start];
            let after = &text[end + END_MARKER.len()..];
            text = format!("{before}\n{after}");
        }
    }

    // 2. Also strip legacy v0.1.0 header (`## Download Wrangler ...` through first `---`)
    let trimmed = text.trim_start();
    if trimmed.starts_with("## Download Wrangler") {
        if let Some(sep_idx) = trimmed.find("\n---") {
            let after_sep = &trimmed[sep_idx + 4..];
            text = after_sep.trim_start_matches(['-', '\n', ' ']).to_string();
        }
    }

    text.trim().to_string()
}

fn parse_expected_sha256(checksum_text: &str, asset_name: &str) -> Option<String> {
    let target_lower = asset_name.to_ascii_lowercase();
    for line in checksum_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if let Some(file_part) = parts.next() {
            let clean_file = file_part.trim_start_matches('*');
            let base = Path::new(clean_file)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(clean_file);
            if base.eq_ignore_ascii_case(&target_lower) {
                return Some(hash.to_ascii_lowercase());
            }
        } else {
            // Single-hash `.sha256` file with no filename column
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn validate_installer_filename(name: &str) -> AppResult<()> {
    let lower = name.to_ascii_lowercase();
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains(':')
        || (!lower.ends_with(".exe") && !lower.ends_with(".msi"))
    {
        return Err(WranglerError::Security(format!(
            "Unsafe or unsupported installer asset name: {name}"
        )));
    }
    Ok(())
}

fn validate_download_url(url: &str, allow_localhost: bool) -> AppResult<()> {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Ok(());
    }
    if allow_localhost
        && (lower.starts_with("http://127.0.0.1:") || lower.starts_with("http://localhost:"))
    {
        return Ok(());
    }
    Err(WranglerError::Security(format!(
        "Refusing to download application update over non-HTTPS URL: {url}"
    )))
}

pub struct AppUpdater {
    client: reqwest::Client,
    api_base: String,
    repo: String,
    allow_localhost: bool,
}

impl AppUpdater {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent(format!(
                "Wrangler/{CURRENT_APP_VERSION} (+https://github.com/{DEFAULT_GITHUB_REPO})"
            ))
            .timeout(Duration::from_secs(120))
            .build()
            .expect("failed to build updater http client");

        Self {
            client,
            api_base: DEFAULT_GITHUB_API.to_string(),
            repo: DEFAULT_GITHUB_REPO.to_string(),
            allow_localhost: false,
        }
    }

    pub fn with_config(api_base: impl Into<String>, repo: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Wrangler-Updater-Test")
            .timeout(Duration::from_secs(15))
            .build()
            .expect("failed to build test updater client");
        Self {
            client,
            api_base: api_base.into().trim_end_matches('/').to_string(),
            repo: repo.into(),
            allow_localhost: true,
        }
    }

    fn apply_headers(
        req: reqwest::RequestBuilder,
        github_token: Option<&str>,
    ) -> reqwest::RequestBuilder {
        let req = req.header("Accept", "application/vnd.github+json");
        if let Some(tok) = github_token.map(str::trim).filter(|t| !t.is_empty()) {
            req.bearer_auth(tok)
        } else {
            req
        }
    }

    /// Check GitHub Releases for a newer version of Wrangler.
    /// Strictly user-initiated — never called automatically on startup or timer.
    pub async fn check_for_update(
        &self,
        current_version: &str,
        github_token: Option<&str>,
    ) -> AppResult<AppUpdateInfo> {
        let url = format!("{}/repos/{}/releases/latest", self.api_base, self.repo);
        let checked_at = Utc::now().to_rfc3339();

        let resp = Self::apply_headers(self.client.get(&url), github_token)
            .send()
            .await?;

        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(AppUpdateInfo {
                current_version: current_version.to_string(),
                latest_version: current_version.to_string(),
                update_available: false,
                release_name: format!("v{current_version}"),
                release_notes: "No GitHub releases have been published yet for this repository."
                    .to_string(),
                release_url: format!("https://github.com/{}/releases", self.repo),
                published_at: None,
                asset_name: None,
                asset_download_url: None,
                asset_size_bytes: None,
                checksum_url: None,
                checked_at,
            });
        }

        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "GitHub Releases".into(),
                message: format!("HTTP {} checking for Wrangler updates", resp.status()),
            });
        }

        let release: GhRelease = resp.json().await?;
        let latest_clean = release
            .tag_name
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string();
        let update_available = is_newer_version(current_version, &release.tag_name);

        let installer = select_windows_installer(&release.assets);
        let checksum = select_checksum_asset(&release.assets);

        Ok(AppUpdateInfo {
            current_version: current_version.to_string(),
            latest_version: latest_clean,
            update_available,
            release_name: release
                .name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| release.tag_name.clone()),
            release_notes: extract_release_notes(release.body.as_deref().unwrap_or_default()),
            release_url: release.html_url,
            published_at: release.published_at,
            asset_name: installer.map(|a| a.name.clone()),
            asset_download_url: installer.map(|a| a.browser_download_url.clone()),
            asset_size_bytes: installer.map(|a| a.size),
            checksum_url: checksum.map(|c| c.browser_download_url.clone()),
            checked_at,
        })
    }

    /// Download the release installer to `target_dir`, streaming progress and verifying SHA-256
    /// when a checksum manifest is attached to the release.
    pub async fn download_and_verify_installer<F>(
        &self,
        update: &AppUpdateInfo,
        target_dir: &Path,
        github_token: Option<&str>,
        mut on_progress: F,
    ) -> AppResult<(PathBuf, String, bool)>
    where
        F: FnMut(u64, Option<u64>),
    {
        let asset_name = update.asset_name.as_deref().ok_or_else(|| {
            WranglerError::NotFound(
                "This GitHub release does not have a Windows installer (.exe or .msi) attached."
                    .into(),
            )
        })?;
        let download_url = update.asset_download_url.as_deref().ok_or_else(|| {
            WranglerError::NotFound("Missing download URL for release installer".into())
        })?;

        validate_installer_filename(asset_name)?;
        validate_download_url(download_url, self.allow_localhost)?;

        fs::create_dir_all(target_dir)?;
        let dest_path = target_dir.join(asset_name);

        let mut req = self.client.get(download_url);
        if let Some(tok) = github_token.map(str::trim).filter(|t| !t.is_empty()) {
            req = req.bearer_auth(tok);
        }

        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "GitHub Releases".into(),
                message: format!("Installer download failed (HTTP {})", resp.status()),
            });
        }

        let total_bytes = resp.content_length().or(update.asset_size_bytes);
        let mut file = File::create(&dest_path)?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;

        let mut stream = resp.bytes_stream();
        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res?;
            file.write_all(&chunk)?;
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;
            on_progress(downloaded, total_bytes);
        }
        file.flush()?;
        drop(file);

        let computed_sha256 = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        let mut checksum_verified = false;
        if let Some(checksum_url) = update.checksum_url.as_deref() {
            validate_download_url(checksum_url, self.allow_localhost)?;
            let mut c_req = self.client.get(checksum_url);
            if let Some(tok) = github_token.map(str::trim).filter(|t| !t.is_empty()) {
                c_req = c_req.bearer_auth(tok);
            }
            let c_resp = c_req.send().await?;
            if c_resp.status().is_success() {
                let text = c_resp.text().await?;
                if let Some(expected) = parse_expected_sha256(&text, asset_name) {
                    if expected != computed_sha256 {
                        let _ = fs::remove_file(&dest_path);
                        return Err(WranglerError::Security(format!(
                            "SHA-256 checksum mismatch for {asset_name}! Expected {expected}, got {computed_sha256}. Download removed."
                        )));
                    }
                    checksum_verified = true;
                }
            }
        }

        Ok((dest_path, computed_sha256, checksum_verified))
    }
}

/// Launch the downloaded Windows 11 installer cleanly so Wrangler updates in place.
/// Returns `Ok(true)` on Windows when the installer process was spawned.
#[cfg(target_os = "windows")]
pub fn launch_windows_installer(installer_path: &Path) -> AppResult<bool> {
    use std::process::Command;

    let ext = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if ext == "msi" {
        Command::new("msiexec.exe")
            .arg("/i")
            .arg(installer_path)
            .arg("/passive")
            .spawn()?;
    } else {
        Command::new(installer_path).spawn()?;
    }
    Ok(true)
}

#[cfg(not(target_os = "windows"))]
pub fn launch_windows_installer(_installer_path: &Path) -> AppResult<bool> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.2.0-beta.1", "v0.2.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.2.0", "v0.2.0-rc.1"));
    }

    #[tokio::test]
    async fn test_check_for_update_selects_nsis_exe_and_verifies_sha256() {
        let server = MockServer::start().await;
        let fake_installer = b"MZ_FAKE_WRANGLER_WINDOWS_INSTALLER_PAYLOAD";
        let expected_hash = Sha256::digest(fake_installer)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        Mock::given(method("GET"))
            .and(path("/repos/caffp/wrangler/releases/latest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "tag_name": "v0.2.0",
                "name": "Wrangler v0.2.0",
                "body": "## What's New\n- Self-contained updater",
                "html_url": "https://github.com/caffp/wrangler/releases/tag/v0.2.0",
                "published_at": "2026-12-04T18:00:00Z",
                "assets": [
                    {
                        "name": "Wrangler_0.2.0_x64_en-US.msi",
                        "browser_download_url": format!("{}/dl/Wrangler_0.2.0_x64_en-US.msi", server.uri()),
                        "size": 9000
                    },
                    {
                        "name": "Wrangler_0.2.0_x64-setup.exe",
                        "browser_download_url": format!("{}/dl/Wrangler_0.2.0_x64-setup.exe", server.uri()),
                        "size": fake_installer.len()
                    },
                    {
                        "name": "SHA256SUMS.txt",
                        "browser_download_url": format!("{}/dl/SHA256SUMS.txt", server.uri()),
                        "size": 120
                    }
                ]
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/dl/Wrangler_0.2.0_x64-setup.exe"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(fake_installer.to_vec()))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/dl/SHA256SUMS.txt"))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!(
                "{expected_hash}  Wrangler_0.2.0_x64-setup.exe\n"
            )))
            .mount(&server)
            .await;

        let updater = AppUpdater::with_config(server.uri(), "caffp/wrangler");
        let info = updater.check_for_update("0.1.0", None).await.unwrap();

        assert!(info.update_available);
        assert_eq!(info.latest_version, "0.2.0");
        assert_eq!(
            info.asset_name.as_deref(),
            Some("Wrangler_0.2.0_x64-setup.exe")
        );

        let dir = tempfile::tempdir().unwrap();
        let mut saw_progress = false;
        let (path, hash, verified) = updater
            .download_and_verify_installer(&info, dir.path(), None, |dl, _| {
                if dl > 0 {
                    saw_progress = true;
                }
            })
            .await
            .unwrap();

        assert!(saw_progress);
        assert!(verified);
        assert_eq!(hash, expected_hash);
        assert!(path.exists());
    }

    #[tokio::test]
    async fn test_rejects_tampered_installer_checksum() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/dl/Wrangler_0.2.0_x64-setup.exe"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"TAMPERED_BYTES".to_vec()))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/dl/SHA256SUMS.txt"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                "0000000000000000000000000000000000000000000000000000000000000000  Wrangler_0.2.0_x64-setup.exe\n",
            ))
            .mount(&server)
            .await;

        let updater = AppUpdater::with_config(server.uri(), "caffp/wrangler");
        let info = AppUpdateInfo {
            current_version: "0.1.0".into(),
            latest_version: "0.2.0".into(),
            update_available: true,
            release_name: "v0.2.0".into(),
            release_notes: String::new(),
            release_url: "https://github.com/caffp/wrangler/releases/tag/v0.2.0".into(),
            published_at: None,
            asset_name: Some("Wrangler_0.2.0_x64-setup.exe".into()),
            asset_download_url: Some(format!("{}/dl/Wrangler_0.2.0_x64-setup.exe", server.uri())),
            asset_size_bytes: Some(14),
            checksum_url: Some(format!("{}/dl/SHA256SUMS.txt", server.uri())),
            checked_at: Utc::now().to_rfc3339(),
        };

        let dir = tempfile::tempdir().unwrap();
        let err = updater
            .download_and_verify_installer(&info, dir.path(), None, |_, _| {})
            .await
            .unwrap_err();
        assert!(matches!(err, WranglerError::Security(_)));
        assert!(!dir.path().join("Wrangler_0.2.0_x64-setup.exe").exists());
    }

    #[tokio::test]
    async fn test_handles_404_when_no_releases_exist_yet() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/caffp/wrangler/releases/latest"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let updater = AppUpdater::with_config(server.uri(), "caffp/wrangler");
        let info = updater.check_for_update("0.1.0", None).await.unwrap();
        assert!(!info.update_available);
        assert_eq!(info.latest_version, "0.1.0");
    }

    #[test]
    fn test_extract_release_notes_strips_download_table() {
        let legacy = "## Download Wrangler v0.1.0 for Windows 11\n\n| Installer | Direct Download |\n| :--- | :--- |\n| .exe | link |\n\n---\n\n### What's Changed\n- Fixed Discover overlap\n- Added cross-version mirroring";
        let cleaned = extract_release_notes(legacy);
        assert!(!cleaned.contains("Download Wrangler"));
        assert!(!cleaned.contains("| Installer |"));
        assert!(cleaned.contains("### What's Changed"));
        assert!(cleaned.contains("Fixed Discover overlap"));

        let marked = "<!-- wrangler-downloads:start -->\n## Download Wrangler v0.2.0\n| a | b |\n<!-- wrangler-downloads:end -->\n\n## Release Notes\n- Faster updates";
        let cleaned_marked = extract_release_notes(marked);
        assert_eq!(cleaned_marked, "## Release Notes\n- Faster updates");
    }
}
