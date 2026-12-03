pub mod github;
pub mod tukui;
pub mod wago;
pub mod wowinterface;
pub mod wowup_hub;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use futures::future::join_all;
use regex::Regex;

use crate::db::Database;
use crate::error::{AppResult, WranglerError};
use crate::models::{
    AddonStatus, AppSettings, GameFlavor, InstalledAddon, ProviderError, ProviderKind,
    ReleaseChannel, SearchResult, UpdateCheckSummary, WowInstallation,
};
use crate::providers::github::GitHubProvider;
use crate::providers::tukui::TukUiProvider;
use crate::providers::wago::WagoProvider;
use crate::providers::wowinterface::WowInterfaceProvider;
use crate::providers::wowup_hub::WowUpHubProvider;

pub struct ProviderContext<'a> {
    pub client: &'a reqwest::Client,
    pub settings: &'a AppSettings,
}

#[derive(Debug, Clone)]
pub struct RemoteAddonInfo {
    pub provider: ProviderKind,
    pub external_id: String,
    pub name: String,
    pub author: Option<String>,
    pub summary: Option<String>,
    pub version: String,
    pub download_url: String,
    pub external_url: Option<String>,
    pub changelog: Option<String>,
}

#[async_trait]
pub trait AddonProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    async fn search(
        &self,
        ctx: &ProviderContext<'_>,
        query: &str,
        flavor: GameFlavor,
    ) -> AppResult<Vec<SearchResult>>;

    async fn get_addon(
        &self,
        ctx: &ProviderContext<'_>,
        external_id: &str,
        flavor: GameFlavor,
        channel: ReleaseChannel,
    ) -> AppResult<RemoteAddonInfo>;
}

/// Normalize version strings for comparison (`v1.2.3` == `1.2.3`).
pub fn normalize_version(v: &str) -> String {
    v.trim()
        .trim_start_matches(['v', 'V', '#'])
        .trim()
        .to_ascii_lowercase()
}

pub fn versions_differ(installed: Option<&str>, latest: &str) -> bool {
    match installed {
        None => true,
        Some(curr) if curr.trim().is_empty() => true,
        Some(curr) => normalize_version(curr) != normalize_version(latest),
    }
}

pub struct Aggregator {
    client: reqwest::Client,
    providers: HashMap<ProviderKind, Arc<dyn AddonProvider>>,
}

impl Aggregator {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Wrangler/0.1.0 (+https://github.com/caffp/wrangler)")
            .timeout(Duration::from_secs(20))
            .build()
            .expect("failed to build reqwest client");

        let mut providers: HashMap<ProviderKind, Arc<dyn AddonProvider>> = HashMap::new();
        providers.insert(ProviderKind::WowUpHub, Arc::new(WowUpHubProvider::new()));
        providers.insert(
            ProviderKind::WowInterface,
            Arc::new(WowInterfaceProvider::new()),
        );
        providers.insert(ProviderKind::TukUi, Arc::new(TukUiProvider::new()));
        providers.insert(ProviderKind::GitHub, Arc::new(GitHubProvider::new()));
        providers.insert(ProviderKind::Wago, Arc::new(WagoProvider::new()));

        Self { client, providers }
    }

    pub fn with_providers(providers: Vec<Arc<dyn AddonProvider>>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Wrangler/0.1.0-test")
            .timeout(Duration::from_secs(10))
            .build()
            .expect("failed to build test reqwest client");
        let map = providers.into_iter().map(|p| (p.kind(), p)).collect();
        Self {
            client,
            providers: map,
        }
    }

    pub fn provider(&self, kind: ProviderKind) -> Option<Arc<dyn AddonProvider>> {
        self.providers.get(&kind).cloned()
    }

    /// Multi-source concurrent search — called strictly when user searches in Discover.
    pub async fn search(
        &self,
        query: &str,
        flavor: GameFlavor,
        only_provider: Option<ProviderKind>,
        settings: &AppSettings,
    ) -> (Vec<SearchResult>, Vec<ProviderError>) {
        let target_kinds: Vec<ProviderKind> = match only_provider {
            Some(kind) => vec![kind],
            None => settings.enabled_providers.clone(),
        };

        let ctx = ProviderContext {
            client: &self.client,
            settings,
        };

        let futures = target_kinds.into_iter().filter_map(|kind| {
            let prov = self.providers.get(&kind)?.clone();
            let ctx_ref = &ctx;
            Some(async move {
                let res = prov.search(ctx_ref, query, flavor).await;
                (kind, res)
            })
        });

        let outcomes = join_all(futures).await;
        let mut results = Vec::new();
        let mut errors = Vec::new();

        for (kind, outcome) in outcomes {
            match outcome {
                Ok(items) => results.extend(items),
                Err(err) => errors.push(ProviderError {
                    provider: kind,
                    addon_name: None,
                    message: err.to_string(),
                }),
            }
        }

        // Rank results: exact name match > starts_with > download count
        let needle = query.trim().to_ascii_lowercase();
        results.sort_by(|a, b| {
            let a_exact = !needle.is_empty() && a.name.to_ascii_lowercase() == needle;
            let b_exact = !needle.is_empty() && b.name.to_ascii_lowercase() == needle;
            let a_prefix = !needle.is_empty() && a.name.to_ascii_lowercase().starts_with(&needle);
            let b_prefix = !needle.is_empty() && b.name.to_ascii_lowercase().starts_with(&needle);

            b_exact
                .cmp(&a_exact)
                .then_with(|| b_prefix.cmp(&a_prefix))
                .then_with(|| b.download_count.unwrap_or(0).cmp(&a.download_count.unwrap_or(0)))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });

        (results, errors)
    }

    pub async fn fetch_remote_addon(
        &self,
        provider: ProviderKind,
        external_id: &str,
        flavor: GameFlavor,
        channel: ReleaseChannel,
        settings: &AppSettings,
    ) -> AppResult<RemoteAddonInfo> {
        let prov = self.providers.get(&provider).ok_or_else(|| {
            WranglerError::InvalidInput(format!("Unsupported provider: {:?}", provider))
        })?;
        let ctx = ProviderContext {
            client: &self.client,
            settings,
        };
        prov.get_addon(&ctx, external_id, flavor, channel).await
    }

    /// Resolve a pasted URL (GitHub repo, WoWInterface page, TukUI page, or direct `.zip` link).
    pub async fn resolve_url(
        &self,
        raw_url: &str,
        flavor: GameFlavor,
        channel: ReleaseChannel,
        settings: &AppSettings,
    ) -> AppResult<RemoteAddonInfo> {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return Err(WranglerError::InvalidInput("URL cannot be empty".into()));
        }

        // GitHub repo URL: https://github.com/owner/repo
        let gh_re = Regex::new(r"^https?://(?:www\.)?github\.com/([^/\s]+)/([^/\s#?]+)").unwrap();
        if let Some(caps) = gh_re.captures(trimmed) {
            let owner = &caps[1];
            let repo = caps[2].trim_end_matches(".git");
            return self
                .fetch_remote_addon(
                    ProviderKind::GitHub,
                    &format!("{owner}/{repo}"),
                    flavor,
                    channel,
                    settings,
                )
                .await;
        }

        // WoWInterface URL: https://www.wowinterface.com/downloads/info12345-Name.html
        let wowi_re = Regex::new(r"wowinterface\.com/downloads/(?:info|fileinfo|download)(\d+)").unwrap();
        if let Some(caps) = wowi_re.captures(trimmed) {
            return self
                .fetch_remote_addon(ProviderKind::WowInterface, &caps[1], flavor, channel, settings)
                .await;
        }

        // TukUI / ElvUI URL
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("tukui.org/elvui") {
            return self
                .fetch_remote_addon(ProviderKind::TukUi, "elvui", flavor, channel, settings)
                .await;
        }
        if lower.contains("tukui.org/tukui") {
            return self
                .fetch_remote_addon(ProviderKind::TukUi, "tukui", flavor, channel, settings)
                .await;
        }

        // Direct ZIP URL
        if lower.starts_with("https://") || lower.starts_with("http://") {
            let filename = trimmed
                .split('/')
                .next_back()
                .unwrap_or("addon.zip")
                .split('?')
                .next()
                .unwrap_or("addon.zip")
                .trim_end_matches(".zip")
                .to_string();
            return Ok(RemoteAddonInfo {
                provider: ProviderKind::DirectUrl,
                external_id: trimmed.to_string(),
                name: filename,
                author: None,
                summary: Some("Installed from direct URL".to_string()),
                version: "direct".to_string(),
                download_url: trimmed.to_string(),
                external_url: Some(trimmed.to_string()),
                changelog: None,
            });
        }

        // Bare `owner/repo` shorthand for GitHub
        if trimmed.matches('/').count() == 1 && !trimmed.contains(' ') {
            return self
                .fetch_remote_addon(ProviderKind::GitHub, trimmed, flavor, channel, settings)
                .await;
        }

        Err(WranglerError::InvalidInput(
            "Unsupported URL. Paste a GitHub repo, WoWInterface page, TukUI link, or direct .zip URL."
                .into(),
        ))
    }

    pub async fn download_archive(
        &self,
        url: &str,
        provider: ProviderKind,
        settings: &AppSettings,
    ) -> AppResult<Vec<u8>> {
        let mut req = self.client.get(url);
        if provider == ProviderKind::Wago {
            if let Some(tok) = settings
                .wago_token
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
            {
                req = req.bearer_auth(tok);
            }
        } else if provider == ProviderKind::GitHub {
            if let Some(tok) = settings
                .github_token
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
            {
                req = req.bearer_auth(tok);
            }
        }

        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: provider.display_name().to_string(),
                message: format!("Download failed with HTTP {}", resp.status()),
            });
        }
        Ok(resp.bytes().await?.to_vec())
    }

    /// Manually check for updates across all tracked, non-ignored, non-local addons in an installation.
    /// This function is ONLY invoked when the user explicitly clicks "Check for Updates".
    pub async fn check_updates_for_installation(
        &self,
        db: &Database,
        installation: &WowInstallation,
        settings: &AppSettings,
    ) -> AppResult<UpdateCheckSummary> {
        let addons = db.list_addons(&installation.id)?;
        let checked_at = Utc::now().to_rfc3339();

        let mut skipped_local = 0usize;
        let mut skipped_ignored = 0usize;
        let mut unmatched = 0usize;
        let mut to_check: Vec<InstalledAddon> = Vec::new();

        for mut addon in addons {
            if addon.is_local_dev {
                skipped_local += 1;
                addon.status = AddonStatus::LocalDev;
                db.upsert_addon(&addon)?;
                continue;
            }
            if addon.is_ignored {
                skipped_ignored += 1;
                addon.status = AddonStatus::Ignored;
                db.upsert_addon(&addon)?;
                continue;
            }
            if addon.external_id.is_none() || addon.provider == ProviderKind::Local {
                unmatched += 1;
                addon.status = AddonStatus::Unmatched;
                db.upsert_addon(&addon)?;
                continue;
            }
            if addon.provider == ProviderKind::DirectUrl {
                unmatched += 1;
                continue;
            }
            to_check.push(addon);
        }

        let ctx = ProviderContext {
            client: &self.client,
            settings,
        };

        let check_futures = to_check.into_iter().map(|addon| {
            let prov = self.providers.get(&addon.provider).cloned();
            let flavor = installation.flavor;
            let ctx_ref = &ctx;
            async move {
                let ext_id = addon.external_id.clone().unwrap_or_default();
                let outcome = match prov {
                    Some(p) => p.get_addon(ctx_ref, &ext_id, flavor, addon.release_channel).await,
                    None => Err(WranglerError::Provider {
                        provider: addon.provider.display_name().into(),
                        message: "Provider not available".into(),
                    }),
                };
                (addon, outcome)
            }
        });

        let outcomes = join_all(check_futures).await;
        let total_checked = outcomes.len();
        let mut updates_available = 0usize;
        let mut up_to_date = 0usize;
        let mut errors = Vec::new();

        for (mut addon, outcome) in outcomes {
            addon.last_checked_at = Some(checked_at.clone());
            addon.updated_at = checked_at.clone();

            match outcome {
                Ok(remote) => {
                    addon.latest_version = Some(remote.version.clone());
                    addon.latest_download_url = Some(remote.download_url);
                    addon.latest_changelog = remote.changelog;
                    if addon.external_url.is_none() {
                        addon.external_url = remote.external_url;
                    }
                    if addon.summary.is_none() {
                        addon.summary = remote.summary;
                    }
                    if versions_differ(addon.installed_version.as_deref(), &remote.version) {
                        addon.status = AddonStatus::UpdateAvailable;
                        addon.status_message = None;
                        updates_available += 1;
                    } else {
                        addon.status = AddonStatus::UpToDate;
                        addon.status_message = None;
                        up_to_date += 1;
                    }
                }
                Err(err) => {
                    let msg = err.to_string();
                    addon.status = AddonStatus::Error;
                    addon.status_message = Some(msg.clone());
                    errors.push(ProviderError {
                        provider: addon.provider,
                        addon_name: Some(addon.name.clone()),
                        message: msg,
                    });
                }
            }
            db.upsert_addon(&addon)?;
        }

        db.touch_installation_checked(&installation.id, &checked_at)?;
        let refreshed = db.list_addons(&installation.id)?;

        Ok(UpdateCheckSummary {
            installation_id: installation.id.clone(),
            checked_at,
            total_checked,
            updates_available,
            up_to_date,
            skipped_local,
            skipped_ignored,
            unmatched,
            errors,
            addons: refreshed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn test_multisource_search_and_manual_update_check_respects_protections() {
        let server = MockServer::start().await;

        // Mock TukUI /v1/addon/elvui
        Mock::given(method("GET"))
            .and(path("/tukui/addon/elvui"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": 1,
                "slug": "elvui",
                "name": "ElvUI",
                "author": "Tukui",
                "version": "13.82",
                "url": format!("{}/downloads/elvui.zip", server.uri()),
                "web_url": "https://tukui.org/elvui",
                "small_desc": "User Interface replacement"
            })))
            .mount(&server)
            .await;

        // Mock WoWInterface /wowi/filedetails/23056.json
        Mock::given(method("GET"))
            .and(path("/wowi/filedetails/23056.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "23056",
                "title": "Details! Damage Meter",
                "author": "Terciob",
                "version": "1.0.0",
                "downloadUri": format!("{}/downloads/details.zip", server.uri())
            }])))
            .mount(&server)
            .await;

        // Mock GitHub /gh/repos/owner/myaddon/releases
        Mock::given(method("GET"))
            .and(path("/gh/repos/owner/myaddon/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "tag_name": "v2.5.0",
                "draft": false,
                "prerelease": false,
                "body": "Bug fixes",
                "assets": [
                    { "name": "MyAddon-v2.5.0-classic.zip", "browser_download_url": "https://example.com/classic.zip" },
                    { "name": "MyAddon-v2.5.0-retail.zip", "browser_download_url": "https://example.com/retail.zip" }
                ]
            }])))
            .mount(&server)
            .await;

        let aggregator = Aggregator::with_providers(vec![
            Arc::new(TukUiProvider::with_base_url(format!("{}/tukui", server.uri()))),
            Arc::new(WowInterfaceProvider::with_base_url(format!("{}/wowi", server.uri()))),
            Arc::new(GitHubProvider::with_base_url(format!("{}/gh", server.uri()))),
            Arc::new(WowUpHubProvider::with_base_url(format!("{}/hub", server.uri()))),
            Arc::new(WagoProvider::with_base_url(format!("{}/wago", server.uri()))),
        ]);

        let db = Database::open_in_memory().unwrap();
        let inst = db
            .upsert_installation(
                "Retail".into(),
                "/tmp/wow".into(),
                "/tmp/wow/_retail_/Interface/AddOns".into(),
                GameFlavor::Retail,
            )
            .unwrap();
        let now = Utc::now().to_rfc3339();

        // 1. ElvUI with outdated version -> should detect UpdateAvailable
        db.upsert_addon(&InstalledAddon {
            id: Uuid::new_v4().to_string(),
            installation_id: inst.id.clone(),
            name: "ElvUI".into(),
            primary_folder: "ElvUI".into(),
            owned_folders: vec!["ElvUI".into()],
            author: Some("Tukui".into()),
            summary: None,
            installed_version: Some("13.80".into()),
            latest_version: None,
            latest_download_url: None,
            latest_changelog: None,
            provider: ProviderKind::TukUi,
            external_id: Some("elvui".into()),
            external_url: None,
            release_channel: ReleaseChannel::Stable,
            is_ignored: false,
            is_local_dev: false,
            status: AddonStatus::Unknown,
            status_message: None,
            toc: None,
            has_note: false,
            updated_at: now.clone(),
            last_checked_at: None,
        })
        .unwrap();

        // 2. Details! already on 1.0.0 -> should detect UpToDate
        db.upsert_addon(&InstalledAddon {
            id: Uuid::new_v4().to_string(),
            installation_id: inst.id.clone(),
            name: "Details!".into(),
            primary_folder: "Details".into(),
            owned_folders: vec!["Details".into()],
            author: Some("Terciob".into()),
            summary: None,
            installed_version: Some("v1.0.0".into()),
            latest_version: None,
            latest_download_url: None,
            latest_changelog: None,
            provider: ProviderKind::WowInterface,
            external_id: Some("23056".into()),
            external_url: None,
            release_channel: ReleaseChannel::Stable,
            is_ignored: false,
            is_local_dev: false,
            status: AddonStatus::Unknown,
            status_message: None,
            toc: None,
            has_note: false,
            updated_at: now.clone(),
            last_checked_at: None,
        })
        .unwrap();

        // 3. GitHub addon -> should select retail zip and detect UpdateAvailable
        db.upsert_addon(&InstalledAddon {
            id: Uuid::new_v4().to_string(),
            installation_id: inst.id.clone(),
            name: "MyAddon".into(),
            primary_folder: "MyAddon".into(),
            owned_folders: vec!["MyAddon".into()],
            author: Some("owner".into()),
            summary: None,
            installed_version: Some("2.4.0".into()),
            latest_version: None,
            latest_download_url: None,
            latest_changelog: None,
            provider: ProviderKind::GitHub,
            external_id: Some("owner/myaddon".into()),
            external_url: None,
            release_channel: ReleaseChannel::Stable,
            is_ignored: false,
            is_local_dev: false,
            status: AddonStatus::Unknown,
            status_message: None,
            toc: None,
            has_note: false,
            updated_at: now.clone(),
            last_checked_at: None,
        })
        .unwrap();

        // 4. Local/Dev addon -> MUST be skipped and never queried
        db.upsert_addon(&InstalledAddon {
            id: Uuid::new_v4().to_string(),
            installation_id: inst.id.clone(),
            name: "MyDevProject".into(),
            primary_folder: "MyDevProject".into(),
            owned_folders: vec!["MyDevProject".into()],
            author: Some("Me".into()),
            summary: None,
            installed_version: Some("0.0.1".into()),
            latest_version: None,
            latest_download_url: None,
            latest_changelog: None,
            provider: ProviderKind::GitHub,
            external_id: Some("me/nonexistent".into()),
            external_url: None,
            release_channel: ReleaseChannel::Stable,
            is_ignored: false,
            is_local_dev: true,
            status: AddonStatus::LocalDev,
            status_message: None,
            toc: None,
            has_note: false,
            updated_at: now.clone(),
            last_checked_at: None,
        })
        .unwrap();

        let settings = AppSettings::default();
        let summary = aggregator
            .check_updates_for_installation(&db, &inst, &settings)
            .await
            .unwrap();

        assert_eq!(summary.total_checked, 3);
        assert_eq!(summary.updates_available, 2);
        assert_eq!(summary.up_to_date, 1);
        assert_eq!(summary.skipped_local, 1);
        assert!(summary.errors.is_empty());

        let gh_addon = summary
            .addons
            .iter()
            .find(|a| a.primary_folder == "MyAddon")
            .unwrap();
        assert_eq!(
            gh_addon.latest_download_url.as_deref(),
            Some("https://example.com/retail.zip")
        );
    }
}
