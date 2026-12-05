use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::Utc;
use futures::future::join_all;
use uuid::Uuid;

use crate::db::Database;
use crate::error::{AppResult, WranglerError};
use crate::models::{
    AddonStatus, AppSettings, BackupScope, DownloadTarget, ExecuteMirrorRequest, InstalledAddon,
    MirrorAvailability, MirrorExecutionResult, MirrorPlan, MirrorPlanItem, ProviderError,
    ProviderKind, WowInstallation,
};
use crate::providers::Aggregator;
use crate::wow::installer::extract_addon_zip;
use crate::wow::scanner::scan_and_reconcile_installation;
use crate::wow::wtf::{create_wtf_zip, resolve_wtf_path, save_local_backup_file};

/// List account folder names inside `<wtf_dir>/Account/` (excluding `SavedVariables` itself).
fn list_account_dirs(wtf_dir: &Path) -> Vec<PathBuf> {
    let account_root = wtf_dir.join("Account");
    if !account_root.is_dir() {
        return Vec::new();
    }
    let mut dirs = Vec::new();
    if let Ok(entries) = fs::read_dir(&account_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.eq_ignore_ascii_case("savedvariables") {
                continue;
            }
            dirs.push(path);
        }
    }
    dirs.sort();
    dirs
}

/// Find matching account-level SavedVariables `.lua` filenames for an addon's `owned_folders`.
pub fn find_addon_saved_variables(wtf_dir: &Path, owned_folders: &[String]) -> Vec<String> {
    let target_stems: HashSet<String> = owned_folders
        .iter()
        .map(|f| f.to_ascii_lowercase())
        .collect();
    if target_stems.is_empty() {
        return Vec::new();
    }

    let mut matched = Vec::new();
    let mut seen = HashSet::new();

    for acct_dir in list_account_dirs(wtf_dir) {
        let sv_dir = acct_dir.join("SavedVariables");
        if !sv_dir.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&sv_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let is_lua = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("lua"));
                if !is_lua {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if target_stems.contains(&stem) {
                    let filename = entry.file_name().to_string_lossy().to_string();
                    if seen.insert(filename.to_ascii_lowercase()) {
                        matched.push(filename);
                    }
                }
            }
        }
    }

    matched.sort();
    matched
}

/// Safely copy only the SavedVariables `.lua` files belonging to `selected_folders`
/// from `source_wtf` into `dest_wtf`, saving a local pre-mirror safety snapshot first.
pub fn copy_addon_saved_variables(
    source_wtf: &Path,
    dest_wtf: &Path,
    safety_dir: &Path,
    dest_target: DownloadTarget,
    selected_folders: &[String],
) -> AppResult<(usize, Option<String>)> {
    let target_stems: HashSet<String> = selected_folders
        .iter()
        .map(|f| f.to_ascii_lowercase())
        .collect();
    if target_stems.is_empty() || !source_wtf.is_dir() {
        return Ok((0, None));
    }

    let source_accounts = list_account_dirs(source_wtf);
    if source_accounts.is_empty() {
        return Ok((0, None));
    }

    // Collect candidate (account_name, src_file, filename) triples first so we only
    // create a safety snapshot if there is actually at least one file to copy.
    let mut to_copy: Vec<(String, PathBuf, String)> = Vec::new();
    for acct_dir in &source_accounts {
        let acct_name = acct_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let sv_dir = acct_dir.join("SavedVariables");
        if !sv_dir.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&sv_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let is_lua = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("lua"));
                if !is_lua {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if target_stems.contains(&stem) {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    to_copy.push((acct_name.clone(), path, fname));
                }
            }
        }
    }

    if to_copy.is_empty() {
        return Ok((0, None));
    }

    // Save automatic local pre-mirror safety snapshot of destination WTF if non-empty
    let safety_backup_path = if dest_wtf.is_dir() {
        if let Ok((zip_bytes, manifest)) = create_wtf_zip(
            dest_wtf,
            dest_target,
            BackupScope::FullWtf,
            "Pre-Mirror Safety Snapshot",
        ) {
            let rec = save_local_backup_file(safety_dir, &zip_bytes, &manifest)?;
            rec.local_path
        } else {
            None
        }
    } else {
        None
    };

    let dest_accounts = list_account_dirs(dest_wtf);
    let mut copied = 0usize;

    for (src_acct_name, src_file, filename) in to_copy {
        // Prefer matching account folder name; otherwise if destination has a single account folder, use it;
        // otherwise mirror the account folder name under dest_wtf/Account/<src_acct_name>/SavedVariables.
        let target_acct_dir = dest_accounts
            .iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(&src_acct_name))
            })
            .cloned()
            .or_else(|| {
                if dest_accounts.len() == 1 {
                    Some(dest_accounts[0].clone())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| dest_wtf.join("Account").join(&src_acct_name));

        let dest_sv_dir = target_acct_dir.join("SavedVariables");
        fs::create_dir_all(&dest_sv_dir)?;
        fs::copy(&src_file, dest_sv_dir.join(&filename))?;
        copied += 1;
    }

    Ok((copied, safety_backup_path))
}

fn validate_folder_name(name: &str) -> AppResult<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
    {
        return Err(WranglerError::Security(format!(
            "Unsafe addon folder name: {name}"
        )));
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn copy_local_addon_folders(
    source_addons_dir: &Path,
    dest_addons_dir: &Path,
    folders: &[String],
) -> AppResult<Vec<String>> {
    fs::create_dir_all(dest_addons_dir)?;
    let mut copied = Vec::new();
    for folder in folders {
        validate_folder_name(folder)?;
        let src = source_addons_dir.join(folder);
        if !src.is_dir() {
            continue;
        }
        let dst = dest_addons_dir.join(folder);
        if dst.exists() {
            fs::remove_dir_all(&dst)?;
        }
        copy_dir_recursive(&src, &dst)?;
        copied.push(folder.clone());
    }
    if copied.is_empty() {
        return Err(WranglerError::NotFound(
            "None of the local addon folders exist in the source directory".into(),
        ));
    }
    Ok(copied)
}

/// Analyze all addons installed in `source_inst` and check which ones are available
/// for `dest_inst`'s version of WoW (e.g. WoW Retail -> WoW Forever).
/// Strictly user-initiated.
pub async fn build_mirror_plan(
    db: &Database,
    aggregator: &Aggregator,
    source_inst: &WowInstallation,
    dest_inst: &WowInstallation,
    settings: &AppSettings,
) -> AppResult<MirrorPlan> {
    if source_inst.id == dest_inst.id {
        return Err(WranglerError::InvalidInput(
            "Source and destination WoW versions must be different.".into(),
        ));
    }

    // Re-scan both disks locally first so the plan reflects reality
    let source_addons = scan_and_reconcile_installation(db, source_inst)?;
    let dest_addons = scan_and_reconcile_installation(db, dest_inst)?;

    let dest_by_folder: HashMap<String, InstalledAddon> = dest_addons
        .iter()
        .map(|a| (a.primary_folder.to_ascii_lowercase(), a.clone()))
        .collect();
    let dest_by_ext: HashMap<(ProviderKind, String), InstalledAddon> = dest_addons
        .iter()
        .filter_map(|a| {
            a.external_id
                .as_ref()
                .map(|id| ((a.provider, id.to_ascii_lowercase()), a.clone()))
        })
        .collect();

    let source_wtf = resolve_wtf_path(Path::new(&source_inst.addons_path));
    let source_target = DownloadTarget::from_flavor(source_inst.flavor);
    let dest_target = DownloadTarget::from_flavor(dest_inst.flavor);
    let dest_flavor = dest_inst.flavor;

    let checks = source_addons.into_iter().map(|addon| {
        let existing_dest = dest_by_folder
            .get(&addon.primary_folder.to_ascii_lowercase())
            .cloned()
            .or_else(|| {
                addon.external_id.as_ref().and_then(|id| {
                    dest_by_ext
                        .get(&(addon.provider, id.to_ascii_lowercase()))
                        .cloned()
                })
            });
        let sv_files = find_addon_saved_variables(&source_wtf, &addon.owned_folders);
        let has_sv = !sv_files.is_empty();

        async move {
            if let Some(dest_existing) = existing_dest {
                return MirrorPlanItem {
                    source_addon_id: addon.id,
                    name: addon.name,
                    primary_folder: addon.primary_folder,
                    owned_folders: addon.owned_folders,
                    source_provider: addon.provider,
                    source_version: addon.installed_version,
                    availability: MirrorAvailability::AlreadyInstalled,
                    reason: Some(format!(
                        "Already installed in {}",
                        dest_target.display_name()
                    )),
                    dest_installed_version: dest_existing.installed_version,
                    resolved_provider: Some(dest_existing.provider),
                    resolved_external_id: dest_existing.external_id,
                    resolved_version: None,
                    resolved_download_url: None,
                    resolved_external_url: dest_existing.external_url,
                    resolved_changelog: None,
                    release_channel: addon.release_channel,
                    is_local_dev: addon.is_local_dev,
                    has_saved_variables: has_sv,
                    saved_variables_files: sv_files,
                };
            }

            if addon.is_local_dev {
                return MirrorPlanItem {
                    source_addon_id: addon.id,
                    name: addon.name,
                    primary_folder: addon.primary_folder,
                    owned_folders: addon.owned_folders,
                    source_provider: addon.provider,
                    source_version: addon.installed_version,
                    availability: MirrorAvailability::LocalCopyable,
                    reason: Some("Local / Dev addon — can copy folder directly".into()),
                    dest_installed_version: None,
                    resolved_provider: None,
                    resolved_external_id: None,
                    resolved_version: None,
                    resolved_download_url: None,
                    resolved_external_url: None,
                    resolved_changelog: None,
                    release_channel: addon.release_channel,
                    is_local_dev: true,
                    has_saved_variables: has_sv,
                    saved_variables_files: sv_files,
                };
            }

            // 1. Try the addon's tracked provider for the destination WoW flavor
            if let Some(ext_id) = addon.external_id.as_deref() {
                if addon.provider != ProviderKind::Local
                    && addon.provider != ProviderKind::DirectUrl
                {
                    match aggregator
                        .fetch_remote_addon(
                            addon.provider,
                            ext_id,
                            dest_flavor,
                            addon.release_channel,
                            settings,
                        )
                        .await
                    {
                        Ok(remote) => {
                            return MirrorPlanItem {
                                source_addon_id: addon.id,
                                name: addon.name,
                                primary_folder: addon.primary_folder,
                                owned_folders: addon.owned_folders,
                                source_provider: addon.provider,
                                source_version: addon.installed_version,
                                availability: MirrorAvailability::Available,
                                reason: None,
                                dest_installed_version: None,
                                resolved_provider: Some(remote.provider),
                                resolved_external_id: Some(remote.external_id),
                                resolved_version: Some(remote.version),
                                resolved_download_url: Some(remote.download_url),
                                resolved_external_url: remote.external_url,
                                resolved_changelog: remote.changelog,
                                release_channel: addon.release_channel,
                                is_local_dev: false,
                                has_saved_variables: has_sv,
                                saved_variables_files: sv_files,
                            };
                        }
                        Err(err) => {
                            return MirrorPlanItem {
                                source_addon_id: addon.id,
                                name: addon.name,
                                primary_folder: addon.primary_folder,
                                owned_folders: addon.owned_folders,
                                source_provider: addon.provider,
                                source_version: addon.installed_version,
                                availability: MirrorAvailability::Unavailable,
                                reason: Some(format!(
                                    "No {} build on {}: {}",
                                    dest_target.display_name(),
                                    addon.provider.display_name(),
                                    err
                                )),
                                dest_installed_version: None,
                                resolved_provider: None,
                                resolved_external_id: None,
                                resolved_version: None,
                                resolved_download_url: None,
                                resolved_external_url: addon.external_url,
                                resolved_changelog: None,
                                release_channel: addon.release_channel,
                                is_local_dev: false,
                                has_saved_variables: has_sv,
                                saved_variables_files: sv_files,
                            };
                        }
                    }
                }
            }

            // 2. Unmatched source addon: try an exact-name search across enabled providers for dest_flavor
            let (results, _) = aggregator
                .search(&addon.name, dest_flavor, None, settings)
                .await;
            let exact = results.into_iter().find(|r| {
                r.download_url.is_some()
                    && (r.name.eq_ignore_ascii_case(&addon.name)
                        || r.name.eq_ignore_ascii_case(&addon.primary_folder))
            });

            if let Some(matched) = exact {
                return MirrorPlanItem {
                    source_addon_id: addon.id,
                    name: addon.name,
                    primary_folder: addon.primary_folder,
                    owned_folders: addon.owned_folders,
                    source_provider: addon.provider,
                    source_version: addon.installed_version,
                    availability: MirrorAvailability::Available,
                    reason: Some(format!(
                        "Matched on {}",
                        matched.provider.display_name()
                    )),
                    dest_installed_version: None,
                    resolved_provider: Some(matched.provider),
                    resolved_external_id: Some(matched.external_id),
                    resolved_version: matched.latest_version,
                    resolved_download_url: matched.download_url,
                    resolved_external_url: matched.external_url,
                    resolved_changelog: matched.changelog,
                    release_channel: addon.release_channel,
                    is_local_dev: false,
                    has_saved_variables: has_sv,
                    saved_variables_files: sv_files,
                };
            }

            MirrorPlanItem {
                source_addon_id: addon.id,
                name: addon.name,
                primary_folder: addon.primary_folder,
                owned_folders: addon.owned_folders,
                source_provider: addon.provider,
                source_version: addon.installed_version,
                availability: MirrorAvailability::LocalCopyable,
                reason: Some(format!(
                    "Unmatched remotely for {} — can copy folder directly",
                    dest_target.display_name()
                )),
                dest_installed_version: None,
                resolved_provider: None,
                resolved_external_id: None,
                resolved_version: None,
                resolved_download_url: None,
                resolved_external_url: addon.external_url,
                resolved_changelog: None,
                release_channel: addon.release_channel,
                is_local_dev: false,
                has_saved_variables: has_sv,
                saved_variables_files: sv_files,
            }
        }
    });

    let mut items = join_all(checks).await;
    items.sort_by(|a, b| {
        let rank = |av: MirrorAvailability| match av {
            MirrorAvailability::Available => 0,
            MirrorAvailability::LocalCopyable => 1,
            MirrorAvailability::AlreadyInstalled => 2,
            MirrorAvailability::Unavailable => 3,
        };
        rank(a.availability)
            .cmp(&rank(b.availability))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let total_source_addons = items.len();
    let available_count = items
        .iter()
        .filter(|i| i.availability == MirrorAvailability::Available)
        .count();
    let already_installed_count = items
        .iter()
        .filter(|i| i.availability == MirrorAvailability::AlreadyInstalled)
        .count();
    let local_copyable_count = items
        .iter()
        .filter(|i| i.availability == MirrorAvailability::LocalCopyable)
        .count();
    let unavailable_count = items
        .iter()
        .filter(|i| i.availability == MirrorAvailability::Unavailable)
        .count();
    let addons_with_settings_count = items.iter().filter(|i| i.has_saved_variables).count();

    Ok(MirrorPlan {
        source_target,
        dest_target,
        source_installation_id: source_inst.id.clone(),
        dest_installation_id: dest_inst.id.clone(),
        checked_at: Utc::now().to_rfc3339(),
        total_source_addons,
        available_count,
        already_installed_count,
        local_copyable_count,
        unavailable_count,
        addons_with_settings_count,
        items,
    })
}

/// Execute a user-approved cross-version mirror: downloads flavor-compatible builds for
/// selected addons, optionally copies local folders, and optionally copies matching
/// `SavedVariables` with an automatic pre-mirror safety snapshot of destination `WTF`.
pub async fn execute_mirror_plan<F>(
    db: &Database,
    aggregator: &Aggregator,
    source_inst: &WowInstallation,
    dest_inst: &WowInstallation,
    settings: &AppSettings,
    safety_dir: &Path,
    request: ExecuteMirrorRequest,
    mut on_progress: F,
) -> AppResult<MirrorExecutionResult>
where
    F: FnMut(usize, usize, &str, &str),
{
    let total = request.items.len();
    let dest_addons_dir = Path::new(&dest_inst.addons_path);
    let source_addons_dir = Path::new(&source_inst.addons_path);
    let dest_target = DownloadTarget::from_flavor(dest_inst.flavor);

    let mut installed_count = 0usize;
    let mut copied_local_count = 0usize;
    let mut errors = Vec::new();
    let mut folders_for_settings: Vec<String> = Vec::new();

    for (idx, item) in request.items.iter().enumerate() {
        let step = idx + 1;
        match item.availability {
            MirrorAvailability::Available => {
                on_progress(step, total, &item.name, "downloading");
                let provider = item.resolved_provider.unwrap_or(item.source_provider);
                let Some(download_url) = item.resolved_download_url.as_deref() else {
                    errors.push(ProviderError {
                        provider,
                        addon_name: Some(item.name.clone()),
                        message: "Missing download URL for destination version".into(),
                    });
                    continue;
                };

                match aggregator
                    .download_archive(download_url, provider, settings)
                    .await
                {
                    Ok(bytes) => {
                        on_progress(step, total, &item.name, "extracting");
                        match extract_addon_zip(&bytes, dest_addons_dir, dest_inst.flavor, &[]) {
                            Ok(extracted) => {
                                let now = Utc::now().to_rfc3339();
                                let version = item
                                    .resolved_version
                                    .clone()
                                    .or_else(|| extracted.primary_toc.version.clone());
                                folders_for_settings.extend(item.owned_folders.clone());
                                folders_for_settings.extend(extracted.owned_folders.clone());

                                let record = InstalledAddon {
                                    id: Uuid::new_v4().to_string(),
                                    installation_id: dest_inst.id.clone(),
                                    name: if item.name.is_empty() {
                                        extracted.primary_toc.title.clone()
                                    } else {
                                        item.name.clone()
                                    },
                                    primary_folder: extracted.primary_folder,
                                    owned_folders: extracted.owned_folders,
                                    author: extracted.primary_toc.author.clone(),
                                    summary: extracted.primary_toc.notes.clone(),
                                    installed_version: version.clone(),
                                    latest_version: version,
                                    latest_download_url: Some(download_url.to_string()),
                                    latest_changelog: item.resolved_changelog.clone(),
                                    provider,
                                    external_id: item.resolved_external_id.clone(),
                                    external_url: item.resolved_external_url.clone(),
                                    release_channel: item.release_channel,
                                    is_ignored: false,
                                    is_local_dev: false,
                                    status: AddonStatus::UpToDate,
                                    status_message: None,
                                    toc: Some(extracted.primary_toc),
                                    has_note: false,
                                    updated_at: now.clone(),
                                    last_checked_at: Some(now),
                                };
                                if let Err(err) = db.upsert_addon(&record) {
                                    errors.push(ProviderError {
                                        provider,
                                        addon_name: Some(item.name.clone()),
                                        message: err.to_string(),
                                    });
                                } else {
                                    installed_count += 1;
                                }
                            }
                            Err(err) => errors.push(ProviderError {
                                provider,
                                addon_name: Some(item.name.clone()),
                                message: err.to_string(),
                            }),
                        }
                    }
                    Err(err) => errors.push(ProviderError {
                        provider,
                        addon_name: Some(item.name.clone()),
                        message: err.to_string(),
                    }),
                }
            }
            MirrorAvailability::LocalCopyable => {
                on_progress(step, total, &item.name, "copying");
                match copy_local_addon_folders(
                    source_addons_dir,
                    dest_addons_dir,
                    &item.owned_folders,
                ) {
                    Ok(copied_folders) => {
                        folders_for_settings.extend(copied_folders.clone());
                        copied_local_count += 1;
                    }
                    Err(err) => errors.push(ProviderError {
                        provider: ProviderKind::Local,
                        addon_name: Some(item.name.clone()),
                        message: err.to_string(),
                    }),
                }
            }
            MirrorAvailability::AlreadyInstalled => {
                // User explicitly selected an already-installed addon (e.g. to copy its settings)
                folders_for_settings.extend(item.owned_folders.clone());
            }
            MirrorAvailability::Unavailable => {}
        }
    }

    // Re-scan destination disk so any copied local folders are indexed in SQLite
    let _ = scan_and_reconcile_installation(db, dest_inst);

    let mut copied_settings_files = 0usize;
    let mut safety_backup_path = None;
    if request.copy_settings && !folders_for_settings.is_empty() {
        on_progress(total, total, "SavedVariables", "copying_settings");
        let source_wtf = resolve_wtf_path(source_addons_dir);
        let dest_wtf = resolve_wtf_path(dest_addons_dir);
        let (copied, safety) = copy_addon_saved_variables(
            &source_wtf,
            &dest_wtf,
            safety_dir,
            dest_target,
            &folders_for_settings,
        )?;
        copied_settings_files = copied;
        safety_backup_path = safety;
    }

    Ok(MirrorExecutionResult {
        installed_count,
        copied_local_count,
        copied_settings_files,
        safety_backup_path,
        errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use std::sync::Arc;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    use zip::write::SimpleFileOptions;

    use crate::models::{GameFlavor, ReleaseChannel};
    use crate::providers::github::GitHubProvider;
    use crate::providers::tukui::TukUiProvider;
    use crate::providers::wowup_hub::WowUpHubProvider;

    fn make_addon_zip(folder: &str, title: &str, version: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default();
            zip.start_file(format!("{folder}/{folder}.toc"), opts)
                .unwrap();
            zip.write_all(format!("## Title: {title}\n## Version: {version}\n").as_bytes())
                .unwrap();
            zip.start_file(format!("{folder}/Core.lua"), opts).unwrap();
            zip.write_all(b"-- lua").unwrap();
            zip.finish().unwrap();
        }
        buf
    }

    #[tokio::test]
    async fn test_mirror_retail_to_wow_forever_checks_compatibility_downloads_and_copies_settings() {
        let server = MockServer::start().await;
        let elv_zip = make_addon_zip("ElvUI", "ElvUI", "13.85-forever");
        let gh_zip = make_addon_zip("CrossAddon", "CrossAddon", "2.0.0-forever");

        // 1. ElvUI available on TukUI for WoW Forever
        Mock::given(method("GET"))
            .and(path("/tukui/addon/elvui"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": 1,
                "slug": "elvui",
                "name": "ElvUI",
                "author": "Tukui",
                "version": "13.85-forever",
                "url": format!("{}/dl/elvui.zip", server.uri()),
                "web_url": "https://tukui.org/elvui"
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/dl/elvui.zip"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(elv_zip))
            .mount(&server)
            .await;

        // 2. RetailOnlyAddon on GitHub ONLY ships a -retail.zip -> MUST be marked Unavailable for WoW Forever!
        Mock::given(method("GET"))
            .and(path("/gh/repos/dev/retail-only/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "tag_name": "v5.0.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    { "name": "RetailOnly-v5.0.0-retail.zip", "browser_download_url": "https://example.com/retail.zip" }
                ]
            }])))
            .mount(&server)
            .await;

        // 3. CrossAddon on GitHub ships both -retail and -forever zips -> MUST pick -forever.zip!
        Mock::given(method("GET"))
            .and(path("/gh/repos/dev/cross-addon/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "tag_name": "v2.0.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    { "name": "CrossAddon-v2.0.0-retail.zip", "browser_download_url": format!("{}/dl/cross-retail.zip", server.uri()) },
                    { "name": "CrossAddon-v2.0.0-forever.zip", "browser_download_url": format!("{}/dl/cross-forever.zip", server.uri()) }
                ]
            }])))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/dl/cross-forever.zip"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(gh_zip))
            .mount(&server)
            .await;

        let aggregator = Aggregator::with_providers(vec![
            Arc::new(TukUiProvider::with_base_url(format!("{}/tukui", server.uri()))),
            Arc::new(GitHubProvider::with_base_url(format!("{}/gh", server.uri()))),
            Arc::new(WowUpHubProvider::with_base_url(format!("{}/hub", server.uri()))),
        ]);

        let dir = tempfile::tempdir().unwrap();
        let retail_addons = dir.path().join("_retail_/Interface/AddOns");
        let retail_wtf = dir.path().join("_retail_/WTF");
        let forever_addons = dir.path().join("_classic_era_/Interface/AddOns");
        let forever_wtf = dir.path().join("_classic_era_/WTF");
        let safety_dir = dir.path().join("backups");

        fs::create_dir_all(retail_addons.join("ElvUI")).unwrap();
        fs::create_dir_all(retail_addons.join("RetailOnly")).unwrap();
        fs::create_dir_all(retail_addons.join("CrossAddon")).unwrap();
        fs::create_dir_all(forever_addons.clone()).unwrap();
        fs::create_dir_all(retail_wtf.join("Account/MYACCT/SavedVariables")).unwrap();
        fs::create_dir_all(forever_wtf.join("Account/MYACCT/SavedVariables")).unwrap();

        fs::write(retail_addons.join("ElvUI/ElvUI.toc"), "## Title: ElvUI\n## Version: 13.85\n").unwrap();
        fs::write(
            retail_addons.join("RetailOnly/RetailOnly.toc"),
            "## Title: RetailOnly\n## Version: 5.0.0\n## X-GitHub-Repo: dev/retail-only\n",
        )
        .unwrap();
        fs::write(
            retail_addons.join("CrossAddon/CrossAddon.toc"),
            "## Title: CrossAddon\n## Version: 2.0.0\n## X-GitHub-Repo: dev/cross-addon\n",
        )
        .unwrap();
        // Existing SavedVariables in Retail + existing config in Forever (to trigger safety backup)
        fs::write(
            retail_wtf.join("Account/MYACCT/SavedVariables/ElvUI.lua"),
            "ElvDB = { mirrored = true }",
        )
        .unwrap();
        fs::write(
            forever_wtf.join("Account/MYACCT/SavedVariables/OldForever.lua"),
            "OldForeverDB = { keep = 1 }",
        )
        .unwrap();

        let db = Database::open_in_memory().unwrap();
        let retail_inst = db
            .upsert_target_installation(
                DownloadTarget::WowRetail,
                dir.path().to_string_lossy().to_string(),
                retail_addons.to_string_lossy().to_string(),
            )
            .unwrap();
        let forever_inst = db
            .upsert_target_installation(
                DownloadTarget::WowForever,
                dir.path().to_string_lossy().to_string(),
                forever_addons.to_string_lossy().to_string(),
            )
            .unwrap();

        let settings = AppSettings {
            enabled_providers: vec![ProviderKind::TukUi, ProviderKind::GitHub],
            default_release_channel: ReleaseChannel::Stable,
            ..Default::default()
        };

        let plan = build_mirror_plan(&db, &aggregator, &retail_inst, &forever_inst, &settings)
            .await
            .unwrap();

        assert_eq!(plan.total_source_addons, 3);
        assert_eq!(plan.available_count, 2);
        assert_eq!(plan.unavailable_count, 1);
        assert_eq!(plan.addons_with_settings_count, 1);

        let retail_only = plan
            .items
            .iter()
            .find(|i| i.primary_folder == "RetailOnly")
            .unwrap();
        assert_eq!(retail_only.availability, MirrorAvailability::Unavailable);

        let cross = plan
            .items
            .iter()
            .find(|i| i.primary_folder == "CrossAddon")
            .unwrap();
        assert_eq!(cross.availability, MirrorAvailability::Available);
        assert!(cross
            .resolved_download_url
            .as_deref()
            .unwrap()
            .ends_with("/dl/cross-forever.zip"));

        // Execute mirroring for the 2 available addons + copy settings
        let selected: Vec<MirrorPlanItem> = plan
            .items
            .into_iter()
            .filter(|i| i.availability == MirrorAvailability::Available)
            .collect();

        let result = execute_mirror_plan(
            &db,
            &aggregator,
            &retail_inst,
            &forever_inst,
            &settings,
            &safety_dir,
            ExecuteMirrorRequest {
                source_installation_id: retail_inst.id.clone(),
                dest_installation_id: forever_inst.id.clone(),
                items: selected,
                copy_settings: true,
            },
            |_, _, _, _| {},
        )
        .await
        .unwrap();

        assert_eq!(result.installed_count, 2);
        assert_eq!(result.copied_settings_files, 1);
        assert!(result.safety_backup_path.is_some());
        assert!(result.errors.is_empty());

        // Verify both addons extracted into WoW Forever and SavedVariables copied cleanly
        assert!(forever_addons.join("ElvUI/ElvUI.toc").exists());
        assert!(forever_addons.join("CrossAddon/CrossAddon.toc").exists());
        let copied_lua =
            fs::read_to_string(forever_wtf.join("Account/MYACCT/SavedVariables/ElvUI.lua"))
                .unwrap();
        assert!(copied_lua.contains("mirrored = true"));
        // Verify pre-existing Forever SavedVariables were NOT wiped
        assert!(forever_wtf
            .join("Account/MYACCT/SavedVariables/OldForever.lua")
            .exists());
        assert_eq!(db.list_addons(&forever_inst.id).unwrap().len(), 2);
        assert_eq!(forever_inst.flavor, GameFlavor::ClassicEra);
    }
}
