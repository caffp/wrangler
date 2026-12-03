use std::path::Path;

use chrono::Utc;
use tauri::State;
use uuid::Uuid;

use crate::error::{AppResult, WranglerError};
use crate::models::{
    AddonFlagsPatch, AddonStatus, AppSettings, DownloadTarget, GameFlavor, InstalledAddon, Note,
    ProviderError, ProviderKind, ReleaseChannel, SaveNoteRequest, SearchResult, UpdateCheckSummary,
    WowInstallation,
};
use crate::wow::installer::{extract_addon_zip, uninstall_addon_folders};
use crate::wow::scanner::{
    detect_wow_installations, inspect_wow_path, resolve_target_path,
    scan_and_reconcile_installation,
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
