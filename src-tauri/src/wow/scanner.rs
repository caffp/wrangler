use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use uuid::Uuid;

use crate::db::Database;
use crate::error::{AppResult, WranglerError};
use crate::models::{
    AddonStatus, DownloadTarget, GameFlavor, InstalledAddon, ProviderKind, ReleaseChannel,
    TocMetadata, WowInstallation,
};
use crate::wow::toc::{parse_toc_file, select_toc_file};

#[derive(Debug, Clone)]
pub struct DetectedInstallation {
    pub label: String,
    pub root_path: String,
    pub addons_path: String,
    pub flavor: GameFlavor,
}

/// Candidate default Windows World of Warcraft install roots.
fn candidate_wow_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let drives = ["C", "D", "E", "F", "G"];
    for drive in drives {
        roots.push(PathBuf::from(format!(
            "{drive}:\\Program Files (x86)\\World of Warcraft"
        )));
        roots.push(PathBuf::from(format!(
            "{drive}:\\Program Files\\World of Warcraft"
        )));
        roots.push(PathBuf::from(format!("{drive}:\\World of Warcraft")));
        roots.push(PathBuf::from(format!("{drive}:\\Games\\World of Warcraft")));
        roots.push(PathBuf::from(format!(
            "{drive}:\\Blizzard\\World of Warcraft"
        )));
    }

    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Games").join("World of Warcraft"));
        roots.push(home.join("World of Warcraft"));
    }
    roots
}

/// Inspect a user-chosen path, which may be:
/// 1) The WoW root folder containing `_retail_`, `_classic_`, etc.
/// 2) A specific flavor folder like `_retail_`
/// 3) Directly an `Interface/AddOns` folder.
pub fn inspect_wow_path(path: &Path) -> Vec<DetectedInstallation> {
    let mut found = Vec::new();
    if !path.exists() || !path.is_dir() {
        return found;
    }

    // Case 1: User selected an `AddOns` folder directly
    let folder_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if folder_name.eq_ignore_ascii_case("addons") {
        let flavor = path
            .ancestors()
            .filter_map(|a| a.file_name().and_then(|n| n.to_str()))
            .find_map(GameFlavor::from_folder_name)
            .unwrap_or(GameFlavor::Retail);
        let root = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .unwrap_or(path);
        found.push(DetectedInstallation {
            label: flavor.display_name().to_string(),
            root_path: root.to_string_lossy().to_string(),
            addons_path: path.to_string_lossy().to_string(),
            flavor,
        });
        return found;
    }

    // Case 2: User selected a flavor folder (`_retail_`, `_classic_`, etc.)
    if let Some(flavor) = GameFlavor::from_folder_name(folder_name) {
        let addons = path.join("Interface").join("AddOns");
        let root = path.parent().unwrap_or(path);
        found.push(DetectedInstallation {
            label: flavor.display_name().to_string(),
            root_path: root.to_string_lossy().to_string(),
            addons_path: addons.to_string_lossy().to_string(),
            flavor,
        });
        return found;
    }

    // Case 3: User selected a WoW root folder containing flavor subfolders
    for flavor in GameFlavor::all() {
        let flavor_dir = path.join(flavor.folder_name());
        if flavor_dir.is_dir() {
            let addons = flavor_dir.join("Interface").join("AddOns");
            found.push(DetectedInstallation {
                label: flavor.display_name().to_string(),
                root_path: path.to_string_lossy().to_string(),
                addons_path: addons.to_string_lossy().to_string(),
                flavor: *flavor,
            });
        }
    }

    found
}

/// Resolve a user-selected folder to `(root_path, addons_path)` for a specific WoW download target
/// (WoW Retail, WoW Classic, or WoW Forever).
pub fn resolve_target_path(target: DownloadTarget, path: &Path) -> (String, String) {
    let folder_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();

    // 1. User picked an `AddOns` folder directly
    if folder_name.eq_ignore_ascii_case("addons") {
        let root = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .unwrap_or(path);
        return (
            root.to_string_lossy().to_string(),
            path.to_string_lossy().to_string(),
        );
    }

    // 2. User picked an `Interface` folder directly
    if folder_name.eq_ignore_ascii_case("interface") {
        let addons = path.join("AddOns");
        let root = path.parent().and_then(|p| p.parent()).unwrap_or(path);
        return (
            root.to_string_lossy().to_string(),
            addons.to_string_lossy().to_string(),
        );
    }

    // 3. User picked a WoW flavor folder (`_retail_`, `_classic_`, `_classic_era_`, etc.)
    if GameFlavor::from_folder_name(folder_name).is_some() {
        let addons = path.join("Interface").join("AddOns");
        let root = path.parent().unwrap_or(path);
        return (
            root.to_string_lossy().to_string(),
            addons.to_string_lossy().to_string(),
        );
    }

    // 4. User picked a WoW root directory containing the target flavor folder (or other flavor folders)
    let preferred_flavor_dir = path.join(target.folder_name());
    if preferred_flavor_dir.is_dir() {
        let addons = preferred_flavor_dir.join("Interface").join("AddOns");
        return (
            path.to_string_lossy().to_string(),
            addons.to_string_lossy().to_string(),
        );
    }

    // For WoW Forever, also check `_classic_titan_` if `_classic_era_` isn't present
    if target == DownloadTarget::WowForever {
        let titan_dir = path.join(GameFlavor::ClassicTitan.folder_name());
        if titan_dir.is_dir() {
            let addons = titan_dir.join("Interface").join("AddOns");
            return (
                path.to_string_lossy().to_string(),
                addons.to_string_lossy().to_string(),
            );
        }
    }

    let looks_like_wow_root = GameFlavor::all()
        .iter()
        .any(|f| path.join(f.folder_name()).is_dir());
    if looks_like_wow_root {
        let addons = preferred_flavor_dir.join("Interface").join("AddOns");
        return (
            path.to_string_lossy().to_string(),
            addons.to_string_lossy().to_string(),
        );
    }

    // 5. User picked a custom download folder directly
    let p_str = path.to_string_lossy().to_string();
    (p_str.clone(), p_str)
}

/// Auto-detect WoW installations across standard paths (strictly local disk, no network).
pub fn detect_wow_installations() -> Vec<DetectedInstallation> {
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for root in candidate_wow_roots() {
        for inst in inspect_wow_path(&root) {
            let key = inst.addons_path.to_ascii_lowercase();
            if seen.insert(key) {
                results.push(inst);
            }
        }
    }
    results
}

#[derive(Debug, Clone)]
pub struct ScannedAddonGroup {
    pub primary_folder: String,
    pub owned_folders: Vec<String>,
    pub toc: TocMetadata,
}

/// Well-known multi-folder addon families when child TOCs lack `X-Part-Of`.
fn infer_parent_family(folder_name: &str, existing_folders_lower: &HashMap<String, String>) -> Option<String> {
    let lower = folder_name.to_ascii_lowercase();
    let rules: &[(&str, &str)] = &[
        ("elvui_", "elvui"),
        ("tukui_", "tukui"),
        ("dbm-", "dbm-core"),
        ("weakauras", "weakauras"),
        ("details_", "details"),
        ("bigwigs_", "bigwigs"),
        ("littlewigs_", "littlewigs"),
        ("bagnon_", "bagnon"),
        ("plater_", "plater"),
        ("raiderio_", "raiderio"),
        ("bugsack_", "bugsack"),
    ];

    for (prefix, parent_lower) in rules {
        if lower != *parent_lower && lower.starts_with(prefix) {
            if let Some(actual_parent) = existing_folders_lower.get(*parent_lower) {
                return Some(actual_parent.clone());
            }
        }
    }
    None
}

/// Scan a WoW `Interface/AddOns` directory and group sub-addons cleanly.
pub fn scan_addons_directory(
    addons_dir: &Path,
    flavor: GameFlavor,
    existing_addons: &[InstalledAddon],
) -> AppResult<Vec<ScannedAddonGroup>> {
    if !addons_dir.exists() {
        return Ok(Vec::new());
    }
    if !addons_dir.is_dir() {
        return Err(WranglerError::InvalidInput(format!(
            "AddOns path is not a directory: {}",
            addons_dir.display()
        )));
    }

    let mut raw_tocs: BTreeMap<String, TocMetadata> = BTreeMap::new();
    let mut folder_lookup_lower: HashMap<String, String> = HashMap::new();

    for entry in fs::read_dir(addons_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        if folder_name.starts_with('.') || folder_name.starts_with("Blizzard_") {
            continue;
        }
        if let Some(toc_path) = select_toc_file(&path, flavor) {
            if let Some(meta) = parse_toc_file(&toc_path, &folder_name) {
                folder_lookup_lower.insert(folder_name.to_ascii_lowercase(), folder_name.clone());
                raw_tocs.insert(folder_name, meta);
            }
        }
    }

    // Build reverse ownership map from existing DB records so previously installed
    // multi-folder packages remain grouped even if a child TOC omits X-Part-Of.
    let mut db_owner_by_child_lower: HashMap<String, String> = HashMap::new();
    for addon in existing_addons {
        if let Some(actual_primary) =
            folder_lookup_lower.get(&addon.primary_folder.to_ascii_lowercase())
        {
            for child in &addon.owned_folders {
                let child_lower = child.to_ascii_lowercase();
                if child_lower != actual_primary.to_ascii_lowercase() {
                    db_owner_by_child_lower.insert(child_lower, actual_primary.clone());
                }
            }
        }
    }

    // Determine parent folder for each scanned folder
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let folder_names: Vec<String> = raw_tocs.keys().cloned().collect();

    for folder in &folder_names {
        let toc = &raw_tocs[folder];
        let parent = db_owner_by_child_lower
            .get(&folder.to_ascii_lowercase())
            .cloned()
            .or_else(|| {
                toc.part_of.as_ref().and_then(|part_of| {
                    folder_lookup_lower
                        .get(&part_of.to_ascii_lowercase())
                        .cloned()
                })
            })
            .or_else(|| infer_parent_family(folder, &folder_lookup_lower))
            .filter(|p| !p.eq_ignore_ascii_case(folder));

        let owner = parent.unwrap_or_else(|| folder.clone());
        groups.entry(owner).or_default().push(folder.clone());
    }

    let mut result = Vec::new();
    for (primary_folder, mut owned) in groups {
        owned.sort();
        owned.dedup();
        if let Some(toc) = raw_tocs.get(&primary_folder) {
            result.push(ScannedAddonGroup {
                primary_folder,
                owned_folders: owned,
                toc: toc.clone(),
            });
        }
    }

    Ok(result)
}

/// Infer an initial provider & external ID strictly from local `.toc` tags (no network calls).
pub fn infer_provider_from_toc(toc: &TocMetadata) -> (ProviderKind, Option<String>, Option<String>) {
    if let Some(ref tukui_id) = toc.tukui_id {
        return (ProviderKind::TukUi, Some(tukui_id.clone()), None);
    }
    let lower_folder = toc.folder_name.to_ascii_lowercase();
    if lower_folder == "elvui" {
        return (
            ProviderKind::TukUi,
            Some("elvui".to_string()),
            Some("https://tukui.org/elvui".to_string()),
        );
    }
    if lower_folder == "tukui" {
        return (
            ProviderKind::TukUi,
            Some("tukui".to_string()),
            Some("https://tukui.org/tukui".to_string()),
        );
    }
    if let Some(ref gh) = toc.github_repo {
        let cleaned = gh
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_start_matches("http://github.com/")
            .trim_end_matches(".git")
            .trim_end_matches('/')
            .to_string();
        if cleaned.contains('/') {
            return (
                ProviderKind::GitHub,
                Some(cleaned.clone()),
                Some(format!("https://github.com/{cleaned}")),
            );
        }
    }
    if let Some(ref wowi_id) = toc.wowi_id {
        return (
            ProviderKind::WowInterface,
            Some(wowi_id.clone()),
            Some(format!("https://www.wowinterface.com/downloads/info{wowi_id}")),
        );
    }
    if let Some(ref wago_id) = toc.wago_id {
        return (
            ProviderKind::Wago,
            Some(wago_id.clone()),
            Some(format!("https://addons.wago.io/addons/{wago_id}")),
        );
    }
    (ProviderKind::Local, None, None)
}

/// Scan an installation's AddOns directory and reconcile with SQLite.
/// Strictly local disk I/O — NEVER performs network calls.
pub fn scan_and_reconcile_installation(
    db: &Database,
    installation: &WowInstallation,
) -> AppResult<Vec<InstalledAddon>> {
    let existing = db.list_addons(&installation.id)?;
    let existing_map: HashMap<String, InstalledAddon> = existing
        .iter()
        .map(|a| (a.primary_folder.to_ascii_lowercase(), a.clone()))
        .collect();

    let addons_dir = Path::new(&installation.addons_path);
    let groups = scan_addons_directory(addons_dir, installation.flavor, &existing)?;

    let now = Utc::now().to_rfc3339();
    let mut present_primaries = Vec::with_capacity(groups.len());

    for group in groups {
        present_primaries.push(group.primary_folder.clone());
        let key = group.primary_folder.to_ascii_lowercase();

        if let Some(mut prev) = existing_map.get(&key).cloned() {
            prev.owned_folders = group.owned_folders;
            prev.toc = Some(group.toc.clone());
            if prev.name.is_empty() {
                prev.name = group.toc.title.clone();
            }
            if prev.author.is_none() {
                prev.author = group.toc.author.clone();
            }
            if prev.summary.is_none() {
                prev.summary = group.toc.notes.clone();
            }
            if let Some(v) = group.toc.version.clone() {
                if prev.installed_version.is_none() {
                    prev.installed_version = Some(v);
                }
            }
            // If previously unmatched/local (and not explicitly marked local dev), pick up newly discovered TOC IDs
            if !prev.is_local_dev && prev.external_id.is_none() {
                let (inferred_provider, inferred_id, inferred_url) =
                    infer_provider_from_toc(&group.toc);
                if inferred_id.is_some() {
                    prev.provider = inferred_provider;
                    prev.external_id = inferred_id;
                    if prev.external_url.is_none() {
                        prev.external_url = inferred_url;
                    }
                }
            }
            prev.updated_at = now.clone();
            db.upsert_addon(&prev)?;
        } else {
            let (provider, external_id, external_url) = infer_provider_from_toc(&group.toc);
            let status = if external_id.is_some() {
                AddonStatus::Unknown
            } else {
                AddonStatus::Unmatched
            };
            let addon = InstalledAddon {
                id: Uuid::new_v4().to_string(),
                installation_id: installation.id.clone(),
                name: group.toc.title.clone(),
                primary_folder: group.primary_folder,
                owned_folders: group.owned_folders,
                author: group.toc.author.clone(),
                summary: group.toc.notes.clone(),
                installed_version: group.toc.version.clone(),
                latest_version: None,
                latest_download_url: None,
                latest_changelog: None,
                provider,
                external_id,
                external_url,
                release_channel: ReleaseChannel::Stable,
                is_ignored: false,
                is_local_dev: false,
                status,
                status_message: None,
                toc: Some(group.toc),
                has_note: false,
                updated_at: now.clone(),
                last_checked_at: None,
            };
            db.upsert_addon(&addon)?;
        }
    }

    db.delete_missing_addons(&installation.id, &present_primaries)?;
    db.list_addons(&installation.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_groups_multifolder_addons_and_skips_blizzard() {
        let dir = tempfile::tempdir().unwrap();
        let addons_dir = dir.path().join("_retail_").join("Interface").join("AddOns");
        fs::create_dir_all(addons_dir.join("ElvUI")).unwrap();
        fs::create_dir_all(addons_dir.join("ElvUI_Options")).unwrap();
        fs::create_dir_all(addons_dir.join("ElvUI_Libraries")).unwrap();
        fs::create_dir_all(addons_dir.join("Blizzard_CombatLog")).unwrap();
        fs::create_dir_all(addons_dir.join("MyCustomDevAddon")).unwrap();

        fs::write(
            addons_dir.join("ElvUI/ElvUI.toc"),
            "## Title: |cff1784d1ElvUI|r\n## Version: 13.80\n",
        )
        .unwrap();
        fs::write(
            addons_dir.join("ElvUI_Options/ElvUI_Options.toc"),
            "## Title: ElvUI Options\n",
        )
        .unwrap();
        fs::write(
            addons_dir.join("ElvUI_Libraries/ElvUI_Libraries.toc"),
            "## Title: ElvUI Libraries\n",
        )
        .unwrap();
        fs::write(
            addons_dir.join("Blizzard_CombatLog/Blizzard_CombatLog.toc"),
            "## Title: Blizzard Combat Log\n",
        )
        .unwrap();
        fs::write(
            addons_dir.join("MyCustomDevAddon/MyCustomDevAddon.toc"),
            "## Title: My Custom Dev Addon\n## Version: 0.1.0\n",
        )
        .unwrap();

        let db = Database::open_in_memory().unwrap();
        let inst = db
            .upsert_installation(
                "Retail".into(),
                dir.path().to_string_lossy().to_string(),
                addons_dir.to_string_lossy().to_string(),
                GameFlavor::Retail,
            )
            .unwrap();

        let scanned = scan_and_reconcile_installation(&db, &inst).unwrap();
        assert_eq!(scanned.len(), 2);

        let elv = scanned.iter().find(|a| a.primary_folder == "ElvUI").unwrap();
        assert_eq!(elv.provider, ProviderKind::TukUi);
        assert_eq!(elv.external_id.as_deref(), Some("elvui"));
        assert_eq!(elv.owned_folders.len(), 3);

        let custom = scanned
            .iter()
            .find(|a| a.primary_folder == "MyCustomDevAddon")
            .unwrap();
        assert_eq!(custom.status, AddonStatus::Unmatched);
    }

    #[test]
    fn test_inspect_wow_path_detects_flavors() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("_retail_/Interface/AddOns")).unwrap();
        fs::create_dir_all(dir.path().join("_classic_era_/Interface/AddOns")).unwrap();

        let detected = inspect_wow_path(dir.path());
        assert_eq!(detected.len(), 2);
        assert!(detected.iter().any(|d| d.flavor == GameFlavor::Retail));
        assert!(detected.iter().any(|d| d.flavor == GameFlavor::ClassicEra));
    }

    #[test]
    fn test_resolve_target_path_for_three_wow_versions() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("_retail_/Interface/AddOns")).unwrap();
        fs::create_dir_all(dir.path().join("_classic_/Interface/AddOns")).unwrap();
        fs::create_dir_all(dir.path().join("_classic_era_/Interface/AddOns")).unwrap();

        let (_, retail_addons) = resolve_target_path(DownloadTarget::WowRetail, dir.path());
        let (_, classic_addons) = resolve_target_path(DownloadTarget::WowClassic, dir.path());
        let (_, forever_addons) = resolve_target_path(DownloadTarget::WowForever, dir.path());

        assert!(Path::new(&retail_addons).ends_with("_retail_/Interface/AddOns"));
        assert!(Path::new(&classic_addons).ends_with("_classic_/Interface/AddOns"));
        assert!(Path::new(&forever_addons).ends_with("_classic_era_/Interface/AddOns"));

        // Direct custom download directory is used as-is
        let custom = dir.path().join("CustomForeverDownloads");
        fs::create_dir_all(&custom).unwrap();
        let (_, custom_addons) = resolve_target_path(DownloadTarget::WowForever, &custom);
        assert_eq!(custom_addons, custom.to_string_lossy());
    }
}
