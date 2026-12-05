use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

use crate::error::{AppResult, WranglerError};
use crate::models::{
    AddonFlagsPatch, AddonStatus, AppSettings, AppUpdateInfo, AppUpdateInstallResult,
    AppUpdateProgress, BackupRecord, BackupScope, DownloadTarget, ExecuteMirrorRequest,
    GameFlavor, GoogleDriveStatus, InstalledAddon, MirrorExecutionResult, MirrorPlan,
    MirrorProgress, Note, ProviderError, ProviderKind, ReleaseChannel, RestoreResult,
    SaveNoteRequest, SearchResult, UpdateCheckSummary, WowInstallation, WtfSummary,
};
use crate::sync::gdrive::GoogleDriveClient;
use crate::updater::{launch_windows_installer, CURRENT_APP_VERSION};
use crate::wow::installer::{extract_addon_zip, uninstall_addon_folders};
use crate::wow::mirror::{build_mirror_plan, execute_mirror_plan};
use crate::wow::scanner::{
    detect_wow_installations, inspect_wow_path, resolve_target_path,
    scan_and_reconcile_installation,
};
use crate::wow::wtf::{
    create_wtf_zip, inspect_wtf, list_local_backups as list_local_backup_files,
    resolve_safe_local_backup, resolve_wtf_path, restore_wtf_zip, save_local_backup_file,
};
use crate::AppState;

// ── Installations (Local Only) ─────────────────────────────────────────────────

#[tauri::command]
pub fn list_installations(state: State<'_, AppState>) -> AppResult<Vec<WowInstallation>> {
    state.db.list_installations()
}

#[tauri::command]
pub fn detect_installations(state: State<'_, AppState>) -> AppResult<Vec<WowInstallation>> {
    let detected = detect_wow_installations();
    for item in detected {
        let _ = state.db.upsert_installation(
            item.label,
            item.root_path,
            item.addons_path,
            item.flavor,
        );
    }
    state.db.list_installations()
}

#[tauri::command]
pub fn add_installation(
    state: State<'_, AppState>,
    path: String,
    custom_label: Option<String>,
    flavor_override: Option<GameFlavor>,
) -> AppResult<Vec<WowInstallation>> {
    let p = Path::new(path.trim());
    if !p.exists() || !p.is_dir() {
        return Err(WranglerError::InvalidInput(format!(
            "Directory does not exist: {}",
            p.display()
        )));
    }

    let found = inspect_wow_path(p);
    if found.is_empty() {
        let flavor = flavor_override.unwrap_or(GameFlavor::Retail);
        let label = custom_label
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| flavor.display_name().to_string());
        let addons_path = p.to_string_lossy().to_string();
        let inst = state
            .db
            .upsert_installation(label, addons_path.clone(), addons_path, flavor)?;
        let _ = scan_and_reconcile_installation(&state.db, &inst);
        return Ok(vec![inst]);
    }

    let mut added = Vec::new();
    for item in found {
        let flavor = flavor_override.unwrap_or(item.flavor);
        let label = custom_label
            .clone()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or(item.label);
        let inst = state
            .db
            .upsert_installation(label, item.root_path, item.addons_path, flavor)?;
        let _ = scan_and_reconcile_installation(&state.db, &inst);
        added.push(inst);
    }
    Ok(added)
}

#[tauri::command]
pub fn remove_installation(state: State<'_, AppState>, installation_id: String) -> AppResult<()> {
    state.db.remove_installation(&installation_id)
}

#[tauri::command]
pub fn set_download_target_path(
    state: State<'_, AppState>,
    target: DownloadTarget,
    path: String,
) -> AppResult<WowInstallation> {
    let p = Path::new(path.trim());
    if !p.exists() || !p.is_dir() {
        return Err(WranglerError::InvalidInput(format!(
            "Directory does not exist: {}",
            p.display()
        )));
    }
    let (root_path, addons_path) = resolve_target_path(target, p);
    let inst = state
        .db
        .upsert_target_installation(target, root_path, addons_path)?;
    let _ = scan_and_reconcile_installation(&state.db, &inst);
    Ok(inst)
}

#[tauri::command]
pub fn set_active_target(
    state: State<'_, AppState>,
    target: DownloadTarget,
) -> AppResult<AppSettings> {
    state.db.set_active_target(target)
}

// ── Addons (Local Disk Only — Zero Network) ────────────────────────────────────

#[tauri::command]
pub fn list_addons(
    state: State<'_, AppState>,
    installation_id: String,
) -> AppResult<Vec<InstalledAddon>> {
    state.db.list_addons(&installation_id)
}

#[tauri::command]
pub fn scan_installation(
    state: State<'_, AppState>,
    installation_id: String,
) -> AppResult<Vec<InstalledAddon>> {
    let inst = state.db.get_installation(&installation_id)?;
    scan_and_reconcile_installation(&state.db, &inst)
}

#[tauri::command]
pub fn update_addon_flags(
    state: State<'_, AppState>,
    addon_id: String,
    patch: AddonFlagsPatch,
) -> AppResult<InstalledAddon> {
    state.db.update_addon_flags(&addon_id, patch)
}

#[tauri::command]
pub fn uninstall_addon(state: State<'_, AppState>, addon_id: String) -> AppResult<()> {
    let addon = state.db.get_addon(&addon_id)?;
    if addon.is_local_dev {
        return Err(WranglerError::ProtectedAddon(
            "Disable Local / Dev protection before uninstalling this addon.".into(),
        ));
    }
    let inst = state.db.get_installation(&addon.installation_id)?;
    uninstall_addon_folders(Path::new(&inst.addons_path), &addon.owned_folders)?;
    state.db.delete_addon(&addon.id)?;
    Ok(())
}

#[tauri::command]
pub fn get_addon_folder_path(state: State<'_, AppState>, addon_id: String) -> AppResult<String> {
    let addon = state.db.get_addon(&addon_id)?;
    let inst = state.db.get_installation(&addon.installation_id)?;
    let folder = Path::new(&inst.addons_path).join(&addon.primary_folder);
    Ok(folder.to_string_lossy().to_string())
}

// ── Network Operations (Strictly User-Initiated) ───────────────────────────────

#[tauri::command]
pub async fn check_updates(
    state: State<'_, AppState>,
    installation_id: String,
) -> AppResult<UpdateCheckSummary> {
    let inst = state.db.get_installation(&installation_id)?;
    // Re-scan disk first so newly dropped/removed folders are accounted for
    let _ = scan_and_reconcile_installation(&state.db, &inst)?;
    let settings = state.db.get_settings()?;
    state
        .aggregator
        .check_updates_for_installation(&state.db, &inst, &settings)
        .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub results: Vec<SearchResult>,
    pub errors: Vec<ProviderError>,
}

#[tauri::command]
pub async fn search_addons(
    state: State<'_, AppState>,
    query: String,
    flavor: GameFlavor,
    provider: Option<ProviderKind>,
) -> AppResult<SearchResponse> {
    let settings = state.db.get_settings()?;
    let (results, errors) = state
        .aggregator
        .search(&query, flavor, provider, &settings)
        .await;
    Ok(SearchResponse { results, errors })
}

#[tauri::command]
pub async fn install_addon(
    state: State<'_, AppState>,
    installation_id: String,
    provider: ProviderKind,
    external_id: String,
    release_channel: Option<ReleaseChannel>,
) -> AppResult<InstalledAddon> {
    let inst = state.db.get_installation(&installation_id)?;
    let settings = state.db.get_settings()?;
    let channel = release_channel.unwrap_or(settings.default_release_channel);

    let remote = state
        .aggregator
        .fetch_remote_addon(provider, &external_id, inst.flavor, channel, &settings)
        .await?;

    let bytes = state
        .aggregator
        .download_archive(&remote.download_url, provider, &settings)
        .await?;

    let extracted = extract_addon_zip(&bytes, Path::new(&inst.addons_path), inst.flavor, &[])?;
    let now = Utc::now().to_rfc3339();

    let installed_version = Some(remote.version.clone());
    let addon = InstalledAddon {
        id: Uuid::new_v4().to_string(),
        installation_id: inst.id,
        name: if remote.name.is_empty() {
            extracted.primary_toc.title.clone()
        } else {
            remote.name
        },
        primary_folder: extracted.primary_folder,
        owned_folders: extracted.owned_folders,
        author: remote.author.or_else(|| extracted.primary_toc.author.clone()),
        summary: remote.summary.or_else(|| extracted.primary_toc.notes.clone()),
        installed_version,
        latest_version: Some(remote.version),
        latest_download_url: Some(remote.download_url),
        latest_changelog: remote.changelog,
        provider,
        external_id: Some(remote.external_id),
        external_url: remote.external_url,
        release_channel: channel,
        is_ignored: false,
        is_local_dev: false,
        status: AddonStatus::UpToDate,
        status_message: None,
        toc: Some(extracted.primary_toc),
        has_note: false,
        updated_at: now.clone(),
        last_checked_at: Some(now),
    };

    state.db.upsert_addon(&addon)
}

#[tauri::command]
pub async fn install_from_url(
    state: State<'_, AppState>,
    installation_id: String,
    url: String,
) -> AppResult<InstalledAddon> {
    let inst = state.db.get_installation(&installation_id)?;
    let settings = state.db.get_settings()?;

    let remote = state
        .aggregator
        .resolve_url(&url, inst.flavor, settings.default_release_channel, &settings)
        .await?;

    let bytes = state
        .aggregator
        .download_archive(&remote.download_url, remote.provider, &settings)
        .await?;

    let extracted = extract_addon_zip(&bytes, Path::new(&inst.addons_path), inst.flavor, &[])?;
    let now = Utc::now().to_rfc3339();
    let version = if remote.version == "direct" {
        extracted
            .primary_toc
            .version
            .clone()
            .unwrap_or_else(|| "direct".to_string())
    } else {
        remote.version.clone()
    };

    let addon = InstalledAddon {
        id: Uuid::new_v4().to_string(),
        installation_id: inst.id,
        name: extracted.primary_toc.title.clone(),
        primary_folder: extracted.primary_folder,
        owned_folders: extracted.owned_folders,
        author: remote.author.or_else(|| extracted.primary_toc.author.clone()),
        summary: remote.summary.or_else(|| extracted.primary_toc.notes.clone()),
        installed_version: Some(version.clone()),
        latest_version: Some(version),
        latest_download_url: Some(remote.download_url),
        latest_changelog: remote.changelog,
        provider: remote.provider,
        external_id: Some(remote.external_id),
        external_url: remote.external_url,
        release_channel: settings.default_release_channel,
        is_ignored: false,
        is_local_dev: false,
        status: AddonStatus::UpToDate,
        status_message: None,
        toc: Some(extracted.primary_toc),
        has_note: false,
        updated_at: now.clone(),
        last_checked_at: Some(now),
    };

    state.db.upsert_addon(&addon)
}

#[tauri::command]
pub async fn update_addon(
    state: State<'_, AppState>,
    addon_id: String,
) -> AppResult<InstalledAddon> {
    let mut addon = state.db.get_addon(&addon_id)?;
    if addon.is_local_dev {
        return Err(WranglerError::ProtectedAddon(
            "Local / Dev addons cannot be overwritten by updates.".into(),
        ));
    }
    let inst = state.db.get_installation(&addon.installation_id)?;
    let settings = state.db.get_settings()?;

    let (download_url, target_version, changelog) = match (
        addon.latest_download_url.clone(),
        addon.latest_version.clone(),
    ) {
        (Some(url), Some(ver)) => (url, ver, addon.latest_changelog.clone()),
        _ => {
            let ext_id = addon.external_id.clone().ok_or_else(|| {
                WranglerError::InvalidInput("Addon has no linked remote source".into())
            })?;
            let remote = state
                .aggregator
                .fetch_remote_addon(
                    addon.provider,
                    &ext_id,
                    inst.flavor,
                    addon.release_channel,
                    &settings,
                )
                .await?;
            (remote.download_url, remote.version, remote.changelog)
        }
    };

    let bytes = state
        .aggregator
        .download_archive(&download_url, addon.provider, &settings)
        .await?;

    let extracted = extract_addon_zip(
        &bytes,
        Path::new(&inst.addons_path),
        inst.flavor,
        &addon.owned_folders,
    )?;

    let now = Utc::now().to_rfc3339();
    addon.primary_folder = extracted.primary_folder;
    addon.owned_folders = extracted.owned_folders;
    addon.toc = Some(extracted.primary_toc);
    addon.installed_version = Some(target_version.clone());
    addon.latest_version = Some(target_version);
    addon.latest_download_url = Some(download_url);
    addon.latest_changelog = changelog;
    addon.status = AddonStatus::UpToDate;
    addon.status_message = None;
    addon.updated_at = now.clone();
    addon.last_checked_at = Some(now);

    state.db.upsert_addon(&addon)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchUpdateResult {
    pub updated: Vec<InstalledAddon>,
    pub errors: Vec<ProviderError>,
}

#[tauri::command]
pub async fn update_all_addons(
    state: State<'_, AppState>,
    installation_id: String,
) -> AppResult<BatchUpdateResult> {
    let addons = state.db.list_addons(&installation_id)?;
    let targets: Vec<InstalledAddon> = addons
        .into_iter()
        .filter(|a| {
            a.status == AddonStatus::UpdateAvailable && !a.is_ignored && !a.is_local_dev
        })
        .collect();

    let mut updated = Vec::new();
    let mut errors = Vec::new();

    for target in targets {
        match update_addon(state.clone(), target.id.clone()).await {
            Ok(done) => updated.push(done),
            Err(err) => errors.push(ProviderError {
                provider: target.provider,
                addon_name: Some(target.name),
                message: err.to_string(),
            }),
        }
    }

    Ok(BatchUpdateResult { updated, errors })
}

// ── Notes & Scratchpad (Local Only) ────────────────────────────────────────────

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>, addon_id: Option<String>) -> AppResult<Vec<Note>> {
    state.db.list_notes(addon_id.as_deref())
}

#[tauri::command]
pub fn save_note(state: State<'_, AppState>, request: SaveNoteRequest) -> AppResult<Note> {
    state.db.save_note(request)
}

#[tauri::command]
pub fn delete_note(state: State<'_, AppState>, note_id: String) -> AppResult<()> {
    state.db.delete_note(&note_id)
}

// ── Settings (Local Only) ──────────────────────────────────────────────────────

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.db.get_settings()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> AppResult<AppSettings> {
    state.db.save_settings(&settings)
}

#[tauri::command]
pub fn get_data_dir(state: State<'_, AppState>) -> String {
    state.data_dir.clone()
}

// ── SavedVariables / WTF Backups & Google Drive Sync (Strictly User-Initiated) ─

fn resolve_local_backup_dir(state: &AppState) -> PathBuf {
    if let Ok(settings) = state.db.get_settings() {
        if let Some(custom) = settings
            .local_backup_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return PathBuf::from(custom);
        }
    }
    PathBuf::from(&state.data_dir).join("backups")
}

#[tauri::command]
pub fn get_local_backup_dir(state: State<'_, AppState>) -> String {
    resolve_local_backup_dir(&state).to_string_lossy().to_string()
}

#[tauri::command]
pub fn inspect_target_wtf(
    state: State<'_, AppState>,
    installation_id: String,
) -> AppResult<WtfSummary> {
    let inst = state.db.get_installation(&installation_id)?;
    inspect_wtf(Path::new(&inst.addons_path))
}

#[tauri::command]
pub fn list_local_backups(
    state: State<'_, AppState>,
    target: Option<DownloadTarget>,
) -> AppResult<Vec<BackupRecord>> {
    let dir = resolve_local_backup_dir(&state);
    list_local_backup_files(&dir, target)
}

#[tauri::command]
pub fn create_local_backup(
    state: State<'_, AppState>,
    installation_id: String,
    scope: BackupScope,
    label: String,
) -> AppResult<BackupRecord> {
    let inst = state.db.get_installation(&installation_id)?;
    let target = DownloadTarget::from_flavor(inst.flavor);
    let wtf_dir = resolve_wtf_path(Path::new(&inst.addons_path));
    let (zip_bytes, manifest) = create_wtf_zip(&wtf_dir, target, scope, &label)?;
    let backup_dir = resolve_local_backup_dir(&state);
    save_local_backup_file(&backup_dir, &zip_bytes, &manifest)
}

#[tauri::command]
pub fn restore_local_backup(
    state: State<'_, AppState>,
    installation_id: String,
    backup_id: String,
) -> AppResult<RestoreResult> {
    let inst = state.db.get_installation(&installation_id)?;
    let target = DownloadTarget::from_flavor(inst.flavor);
    let wtf_dir = resolve_wtf_path(Path::new(&inst.addons_path));
    let backup_dir = resolve_local_backup_dir(&state);
    let zip_path = resolve_safe_local_backup(&backup_dir, &backup_id)?;
    if !zip_path.exists() {
        return Err(WranglerError::NotFound(format!(
            "Local backup not found: {backup_id}"
        )));
    }
    let bytes = fs::read(&zip_path)?;
    restore_wtf_zip(&bytes, &wtf_dir, &backup_dir, target)
}

#[tauri::command]
pub fn delete_local_backup(state: State<'_, AppState>, backup_id: String) -> AppResult<()> {
    let backup_dir = resolve_local_backup_dir(&state);
    let zip_path = resolve_safe_local_backup(&backup_dir, &backup_id)?;
    if zip_path.exists() {
        fs::remove_file(&zip_path)?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_gdrive_status(state: State<'_, AppState>) -> AppResult<GoogleDriveStatus> {
    let creds = state.db.get_gdrive_credentials()?;
    Ok(GoogleDriveClient::status_from_creds(&creds))
}

#[tauri::command]
pub fn save_gdrive_config(
    state: State<'_, AppState>,
    client_id: String,
    client_secret: Option<String>,
) -> AppResult<GoogleDriveStatus> {
    let mut creds = state.db.get_gdrive_credentials()?;
    let trimmed_id = client_id.trim();
    creds.client_id = if trimmed_id.is_empty() {
        None
    } else {
        Some(trimmed_id.to_string())
    };
    if let Some(secret) = client_secret {
        let trimmed_secret = secret.trim();
        creds.client_secret = if trimmed_secret.is_empty() {
            None
        } else {
            Some(trimmed_secret.to_string())
        };
    }
    let saved = state.db.save_gdrive_credentials(&creds)?;
    Ok(GoogleDriveClient::status_from_creds(&saved))
}

#[tauri::command]
pub async fn connect_google_drive(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<GoogleDriveStatus> {
    let creds = state.db.get_gdrive_credentials()?;
    let updated = state
        .gdrive
        .authenticate_loopback(creds, |auth_url| {
            app.opener()
                .open_url(auth_url, None::<&str>)
                .map_err(|e| WranglerError::Provider {
                    provider: "Google Drive".into(),
                    message: format!("Could not open browser for Google sign-in: {e}"),
                })
        })
        .await?;
    let saved = state.db.save_gdrive_credentials(&updated)?;
    Ok(GoogleDriveClient::status_from_creds(&saved))
}

#[tauri::command]
pub fn disconnect_google_drive(state: State<'_, AppState>) -> AppResult<GoogleDriveStatus> {
    let mut creds = state.db.get_gdrive_credentials()?;
    creds.access_token = None;
    creds.refresh_token = None;
    creds.expires_at = None;
    creds.connected_email = None;
    creds.backup_folder_id = None;
    let saved = state.db.save_gdrive_credentials(&creds)?;
    Ok(GoogleDriveClient::status_from_creds(&saved))
}

#[tauri::command]
pub async fn list_gdrive_backups(
    state: State<'_, AppState>,
    target: Option<DownloadTarget>,
) -> AppResult<Vec<BackupRecord>> {
    let mut creds = state.db.get_gdrive_credentials()?;
    let token = state.gdrive.ensure_fresh_access_token(&mut creds).await?;
    let folder_id = state.gdrive.ensure_backup_folder(&token, &mut creds).await?;
    state.db.save_gdrive_credentials(&creds)?;
    state
        .gdrive
        .list_backups(&token, &folder_id, target)
        .await
}

#[tauri::command]
pub async fn upload_gdrive_backup(
    state: State<'_, AppState>,
    installation_id: String,
    scope: BackupScope,
    label: String,
) -> AppResult<BackupRecord> {
    let inst = state.db.get_installation(&installation_id)?;
    let target = DownloadTarget::from_flavor(inst.flavor);
    let wtf_dir = resolve_wtf_path(Path::new(&inst.addons_path));
    let (zip_bytes, manifest) = create_wtf_zip(&wtf_dir, target, scope, &label)?;

    let mut creds = state.db.get_gdrive_credentials()?;
    let token = state.gdrive.ensure_fresh_access_token(&mut creds).await?;
    let folder_id = state.gdrive.ensure_backup_folder(&token, &mut creds).await?;
    state.db.save_gdrive_credentials(&creds)?;

    state
        .gdrive
        .upload_backup(&token, &folder_id, &zip_bytes, &manifest)
        .await
}

#[tauri::command]
pub async fn restore_gdrive_backup(
    state: State<'_, AppState>,
    installation_id: String,
    file_id: String,
) -> AppResult<RestoreResult> {
    let inst = state.db.get_installation(&installation_id)?;
    let target = DownloadTarget::from_flavor(inst.flavor);
    let wtf_dir = resolve_wtf_path(Path::new(&inst.addons_path));
    let safety_dir = resolve_local_backup_dir(&state);

    let mut creds = state.db.get_gdrive_credentials()?;
    let token = state.gdrive.ensure_fresh_access_token(&mut creds).await?;
    state.db.save_gdrive_credentials(&creds)?;

    let bytes = state.gdrive.download_backup(&token, &file_id).await?;
    restore_wtf_zip(&bytes, &wtf_dir, &safety_dir, target)
}

#[tauri::command]
pub async fn delete_gdrive_backup(
    state: State<'_, AppState>,
    file_id: String,
) -> AppResult<()> {
    let mut creds = state.db.get_gdrive_credentials()?;
    let token = state.gdrive.ensure_fresh_access_token(&mut creds).await?;
    state.db.save_gdrive_credentials(&creds)?;
    state.gdrive.delete_backup(&token, &file_id).await
}

// ── Wrangler Self-Update via GitHub Releases (Strictly User-Initiated) ────────

#[tauri::command]
pub fn get_app_version() -> String {
    CURRENT_APP_VERSION.to_string()
}

#[tauri::command]
pub async fn check_app_update(state: State<'_, AppState>) -> AppResult<AppUpdateInfo> {
    let settings = state.db.get_settings()?;
    state
        .updater
        .check_for_update(CURRENT_APP_VERSION, settings.github_token.as_deref())
        .await
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
    update: AppUpdateInfo,
) -> AppResult<AppUpdateInstallResult> {
    let settings = state.db.get_settings()?;
    let target_dir = std::env::temp_dir()
        .join("wrangler-updates")
        .join(&update.latest_version);

    let _ = app.emit(
        "app-update-progress",
        AppUpdateProgress {
            stage: "downloading".into(),
            downloaded_bytes: 0,
            total_bytes: update.asset_size_bytes,
            message: format!("Downloading Wrangler v{}...", update.latest_version),
        },
    );

    let app_for_progress = app.clone();
    let version_for_progress = update.latest_version.clone();
    let mut last_emitted: u64 = 0;

    let (installer_path, sha256, checksum_verified) = state
        .updater
        .download_and_verify_installer(
            &update,
            &target_dir,
            settings.github_token.as_deref(),
            |downloaded, total| {
                // Throttle progress events (~128 KB steps) to keep IPC smooth
                if downloaded.saturating_sub(last_emitted) >= 131_072
                    || total.is_some_and(|t| downloaded >= t)
                {
                    last_emitted = downloaded;
                    let _ = app_for_progress.emit(
                        "app-update-progress",
                        AppUpdateProgress {
                            stage: "downloading".into(),
                            downloaded_bytes: downloaded,
                            total_bytes: total,
                            message: format!("Downloading Wrangler v{version_for_progress}..."),
                        },
                    );
                }
            },
        )
        .await?;

    let _ = app.emit(
        "app-update-progress",
        AppUpdateProgress {
            stage: "launching".into(),
            downloaded_bytes: update.asset_size_bytes.unwrap_or(0),
            total_bytes: update.asset_size_bytes,
            message: if checksum_verified {
                "SHA-256 verified — launching installer...".into()
            } else {
                "Download complete — launching installer...".into()
            },
        },
    );

    let launched_installer = launch_windows_installer(&installer_path)?;

    if launched_installer {
        // Yield briefly so the IPC response reaches the UI before exiting so Windows
        // releases Wrangler.exe file locks for a seamless in-place upgrade.
        let app_exit = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
            app_exit.exit(0);
        });
    }

    Ok(AppUpdateInstallResult {
        version: update.latest_version,
        installer_path: installer_path.to_string_lossy().to_string(),
        sha256,
        checksum_verified,
        launched_installer,
    })
}

// ── Cross-Version Addon & Settings Mirroring (Strictly User-Initiated) ────────

#[tauri::command]
pub async fn plan_mirror(
    state: State<'_, AppState>,
    source_installation_id: String,
    dest_installation_id: String,
) -> AppResult<MirrorPlan> {
    let source_inst = state.db.get_installation(&source_installation_id)?;
    let dest_inst = state.db.get_installation(&dest_installation_id)?;
    let settings = state.db.get_settings()?;
    build_mirror_plan(&state.db, &state.aggregator, &source_inst, &dest_inst, &settings).await
}

#[tauri::command]
pub async fn execute_mirror(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ExecuteMirrorRequest,
) -> AppResult<MirrorExecutionResult> {
    let source_inst = state.db.get_installation(&request.source_installation_id)?;
    let dest_inst = state.db.get_installation(&request.dest_installation_id)?;
    let settings = state.db.get_settings()?;
    let safety_dir = resolve_local_backup_dir(&state);

    let app_for_progress = app.clone();
    execute_mirror_plan(
        &state.db,
        &state.aggregator,
        &source_inst,
        &dest_inst,
        &settings,
        &safety_dir,
        request,
        |current, total, addon_name, stage| {
            let _ = app_for_progress.emit(
                "mirror-progress",
                MirrorProgress {
                    current,
                    total,
                    addon_name: addon_name.to_string(),
                    stage: stage.to_string(),
                },
            );
        },
    )
    .await
}
