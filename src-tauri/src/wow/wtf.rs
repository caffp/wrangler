use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{AppResult, WranglerError};
use crate::models::{
    BackupManifest, BackupRecord, BackupScope, DownloadTarget, RestoreResult, WtfSummary,
};

pub const MANIFEST_FILENAME: &str = "wrangler-manifest.json";

/// Derive the WoW `WTF` directory from an installation's `Interface/AddOns` path.
pub fn resolve_wtf_path(addons_path: &Path) -> PathBuf {
    // Standard layout: <root>/<flavor>/Interface/AddOns -> <root>/<flavor>/WTF
    if let Some(interface_dir) = addons_path.parent() {
        let iface_name = interface_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if iface_name.eq_ignore_ascii_case("interface") {
            if let Some(flavor_dir) = interface_dir.parent() {
                return flavor_dir.join("WTF");
            }
        }
    }
    addons_path.join("WTF")
}

fn is_backup_junk(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bak") || ext.eq_ignore_ascii_case("old"))
}

fn is_saved_variables_file(rel_path: &Path) -> bool {
    let has_sv_dir = rel_path.components().any(|c| {
        matches!(c, Component::Normal(s) if s.to_string_lossy().eq_ignore_ascii_case("savedvariables"))
    });
    let is_lua = rel_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lua"));
    has_sv_dir && is_lua && !is_backup_junk(rel_path)
}

fn should_include_file(rel_path: &Path, scope: BackupScope) -> bool {
    if is_backup_junk(rel_path) {
        return false;
    }
    match scope {
        BackupScope::SavedVariablesOnly => is_saved_variables_file(rel_path),
        BackupScope::FullWtf => rel_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("lua")
                    || ext.eq_ignore_ascii_case("wtf")
                    || ext.eq_ignore_ascii_case("txt")
            }),
    }
}

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, PathBuf)>) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_files(root, &path, out)?;
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push((rel.to_path_buf(), path));
            }
        }
    }
    Ok(())
}

/// Inspect a WoW installation's `WTF` folder locally (zero network calls).
pub fn inspect_wtf(addons_path: &Path) -> AppResult<WtfSummary> {
    let wtf_dir = resolve_wtf_path(addons_path);
    if !wtf_dir.exists() || !wtf_dir.is_dir() {
        return Ok(WtfSummary {
            exists: false,
            wtf_path: wtf_dir.to_string_lossy().to_string(),
            saved_variables_files: 0,
            total_files: 0,
            total_bytes: 0,
        });
    }

    let mut files = Vec::new();
    walk_files(&wtf_dir, &wtf_dir, &mut files)?;

    let mut sv_count = 0usize;
    let mut total_count = 0usize;
    let mut total_bytes = 0u64;

    for (rel, full) in files {
        if should_include_file(&rel, BackupScope::FullWtf) {
            total_count += 1;
            if let Ok(meta) = fs::metadata(&full) {
                total_bytes += meta.len();
            }
            if is_saved_variables_file(&rel) {
                sv_count += 1;
            }
        }
    }

    Ok(WtfSummary {
        exists: true,
        wtf_path: wtf_dir.to_string_lossy().to_string(),
        saved_variables_files: sv_count,
        total_files: total_count,
        total_bytes,
    })
}

/// Package a WoW `WTF` directory into an in-memory ZIP archive with a Wrangler manifest.
pub fn create_wtf_zip(
    wtf_dir: &Path,
    target: DownloadTarget,
    scope: BackupScope,
    label: &str,
) -> AppResult<(Vec<u8>, BackupManifest)> {
    if !wtf_dir.exists() || !wtf_dir.is_dir() {
        return Err(WranglerError::NotFound(format!(
            "WTF folder does not exist at {}",
            wtf_dir.display()
        )));
    }

    let mut all_files = Vec::new();
    walk_files(wtf_dir, wtf_dir, &mut all_files)?;
    all_files.sort_by(|a, b| a.0.cmp(&b.0));

    let selected: Vec<(PathBuf, PathBuf)> = all_files
        .into_iter()
        .filter(|(rel, _)| should_include_file(rel, scope))
        .collect();

    if selected.is_empty() {
        return Err(WranglerError::InvalidInput(format!(
            "No matching addon variable files found in {}",
            wtf_dir.display()
        )));
    }

    let created_at = Utc::now().to_rfc3339();
    let clean_label = if label.trim().is_empty() {
        format!("{} Backup", target.display_name())
    } else {
        label.trim().to_string()
    };

    let manifest = BackupManifest {
        target,
        flavor: target.flavor(),
        scope,
        label: clean_label,
        created_at,
        file_count: selected.len(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    };

    let mut buf = Vec::new();
    {
        let mut zip = ZipWriter::new(Cursor::new(&mut buf));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let manifest_json = serde_json::to_vec_pretty(&manifest)?;
        zip.start_file(MANIFEST_FILENAME, opts)?;
        zip.write_all(&manifest_json)?;

        for (rel, full_path) in &selected {
            let rel_slash = rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            let archive_entry = format!("WTF/{rel_slash}");
            zip.start_file(archive_entry, opts)?;
            let bytes = fs::read(full_path)?;
            zip.write_all(&bytes)?;
        }
        zip.finish()?;
    }

    Ok((buf, manifest))
}

fn sanitize_archive_path(raw: &str) -> AppResult<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();

    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s.contains(':') {
                    return Err(WranglerError::Security(format!(
                        "Unsafe drive prefix in backup archive entry: {raw}"
                    )));
                }
                clean.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WranglerError::Security(format!(
                    "Unsafe path traversal in backup archive entry: {raw}"
                )));
            }
        }
    }

    Ok(clean)
}

/// Build a safe deterministic filename for a backup ZIP.
pub fn build_backup_filename(target: DownloadTarget, label: &str, created_at: &str) -> String {
    let slug: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(32)
        .collect();
    let ts: String = created_at
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(14)
        .collect();
    let target_tag = match target {
        DownloadTarget::WowRetail => "wow-retail",
        DownloadTarget::WowClassic => "wow-classic",
        DownloadTarget::WowForever => "wow-forever",
    };
    if slug.is_empty() {
        format!("wrangler-{target_tag}-{ts}.zip")
    } else {
        format!("wrangler-{target_tag}-{ts}-{slug}.zip")
    }
}

/// Safely restore a Wrangler backup ZIP into `wtf_dir`.
/// Always creates a local pre-restore safety snapshot first if `wtf_dir` already has files.
pub fn restore_wtf_zip(
    zip_bytes: &[u8],
    wtf_dir: &Path,
    safety_dir: &Path,
    target: DownloadTarget,
) -> AppResult<RestoreResult> {
    // 1. Validate all archive entries before touching disk
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))?;
    let mut wtf_entries: Vec<(usize, PathBuf)> = Vec::new();

    for idx in 0..archive.len() {
        let entry = archive.by_index(idx)?;
        let clean = sanitize_archive_path(entry.name())?;
        if entry.is_dir() || clean.as_os_str().is_empty() {
            continue;
        }
        if clean.to_string_lossy() == MANIFEST_FILENAME {
            continue;
        }
        // Strip leading `WTF/` component if present
        let stripped = match clean.strip_prefix("WTF") {
            Ok(p) => p.to_path_buf(),
            Err(_) => match clean.strip_prefix("wtf") {
                Ok(p) => p.to_path_buf(),
                Err(_) => clean,
            },
        };
        if !stripped.as_os_str().is_empty() {
            wtf_entries.push((idx, stripped));
        }
    }

    if wtf_entries.is_empty() {
        return Err(WranglerError::InvalidInput(
            "Backup archive did not contain any restorable WTF files".into(),
        ));
    }

    // 2. Automatically take a local pre-restore safety snapshot if WTF already exists with files
    let safety_backup_path = if wtf_dir.exists() && wtf_dir.is_dir() {
        if let Ok((safety_zip, safety_manifest)) = create_wtf_zip(
            wtf_dir,
            target,
            BackupScope::FullWtf,
            "Pre-Restore Safety Snapshot",
        ) {
            fs::create_dir_all(safety_dir)?;
            let safety_name = build_backup_filename(
                target,
                "pre-restore-safety",
                &safety_manifest.created_at,
            );
            let safety_file = safety_dir.join(safety_name);
            fs::write(&safety_file, safety_zip)?;
            Some(safety_file.to_string_lossy().to_string())
        } else {
            None
        }
    } else {
        None
    };

    // 3. Extract files cleanly into wtf_dir
    fs::create_dir_all(wtf_dir)?;
    let mut restored_files = 0usize;

    for (idx, rel_path) in wtf_entries {
        let mut entry = archive.by_index(idx)?;
        let dst = wtf_dir.join(&rel_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&dst)?;
        io::copy(&mut entry, &mut out)?;
        restored_files += 1;
    }

    Ok(RestoreResult {
        restored_files,
        wtf_path: wtf_dir.to_string_lossy().to_string(),
        safety_backup_path,
    })
}

/// Read `wrangler-manifest.json` from a local backup ZIP if present.
pub fn read_zip_manifest(path: &Path) -> Option<BackupManifest> {
    let file = fs::File::open(path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    let mut entry = archive.by_name(MANIFEST_FILENAME).ok()?;
    let mut raw = String::new();
    entry.read_to_string(&mut raw).ok()?;
    serde_json::from_str(&raw).ok()
}

/// List local backup ZIPs in `backup_dir`, optionally filtered by `target`.
pub fn list_local_backups(
    backup_dir: &Path,
    target_filter: Option<DownloadTarget>,
) -> AppResult<Vec<BackupRecord>> {
    if !backup_dir.exists() {
        return Ok(Vec::new());
    }

    let mut records = Vec::new();
    for entry in fs::read_dir(backup_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_zip = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if !is_zip {
            continue;
        }
        let Some(manifest) = read_zip_manifest(&path) else {
            continue;
        };
        if let Some(tf) = target_filter {
            if manifest.target != tf {
                continue;
            }
        }
        let filename = entry.file_name().to_string_lossy().to_string();
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        records.push(BackupRecord {
            id: filename.clone(),
            filename,
            label: manifest.label,
            target: manifest.target,
            scope: manifest.scope,
            source: "local".to_string(),
            size_bytes,
            file_count: Some(manifest.file_count),
            created_at: manifest.created_at,
            local_path: Some(path.to_string_lossy().to_string()),
        });
    }

    records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(records)
}

pub fn save_local_backup_file(
    backup_dir: &Path,
    zip_bytes: &[u8],
    manifest: &BackupManifest,
) -> AppResult<BackupRecord> {
    fs::create_dir_all(backup_dir)?;
    let filename = build_backup_filename(manifest.target, &manifest.label, &manifest.created_at);
    let path = backup_dir.join(&filename);
    fs::write(&path, zip_bytes)?;

    Ok(BackupRecord {
        id: filename.clone(),
        filename,
        label: manifest.label.clone(),
        target: manifest.target,
        scope: manifest.scope,
        source: "local".to_string(),
        size_bytes: zip_bytes.len() as u64,
        file_count: Some(manifest.file_count),
        created_at: manifest.created_at.clone(),
        local_path: Some(path.to_string_lossy().to_string()),
    })
}

pub fn resolve_safe_local_backup(backup_dir: &Path, filename: &str) -> AppResult<PathBuf> {
    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
        || !filename.to_ascii_lowercase().ends_with(".zip")
    {
        return Err(WranglerError::Security(format!(
            "Invalid backup filename: {filename}"
        )));
    }
    Ok(backup_dir.join(filename))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wtf_backup_and_restore_with_safety_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let addons_dir = dir.path().join("_classic_era_/Interface/AddOns");
        let wtf_dir = dir.path().join("_classic_era_/WTF");
        let backups_dir = dir.path().join("backups");

        fs::create_dir_all(&addons_dir).unwrap();
        fs::create_dir_all(wtf_dir.join("Account/MYACCT/SavedVariables")).unwrap();
        fs::create_dir_all(wtf_dir.join("Account/MYACCT/Whitemane/Thrall/SavedVariables"))
            .unwrap();

        fs::write(
            wtf_dir.join("Account/MYACCT/SavedVariables/ElvUI.lua"),
            "ElvDB = { profile = 'raid-v1' }",
        )
        .unwrap();
        fs::write(
            wtf_dir.join("Account/MYACCT/SavedVariables/ElvUI.lua.bak"),
            "junk backup",
        )
        .unwrap();
        fs::write(wtf_dir.join("Config.wtf"), "SET gxMaximize \"1\"").unwrap();

        assert_eq!(resolve_wtf_path(&addons_dir), wtf_dir);
        let summary = inspect_wtf(&addons_dir).unwrap();
        assert!(summary.exists);
        assert_eq!(summary.saved_variables_files, 1);
        assert_eq!(summary.total_files, 2); // ElvUI.lua + Config.wtf (skips .bak)

        // Create SavedVariables-only backup for WoW Forever
        let (zip_bytes, manifest) = create_wtf_zip(
            &wtf_dir,
            DownloadTarget::WowForever,
            BackupScope::SavedVariablesOnly,
            "Before Patch",
        )
        .unwrap();
        assert_eq!(manifest.file_count, 1);
        assert_eq!(manifest.target, DownloadTarget::WowForever);

        let saved_record = save_local_backup_file(&backups_dir, &zip_bytes, &manifest).unwrap();
        assert_eq!(
            list_local_backups(&backups_dir, Some(DownloadTarget::WowForever))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            list_local_backups(&backups_dir, Some(DownloadTarget::WowRetail))
                .unwrap()
                .len(),
            0
        );

        // Mutate live SavedVariables
        fs::write(
            wtf_dir.join("Account/MYACCT/SavedVariables/ElvUI.lua"),
            "ElvDB = { profile = 'broken' }",
        )
        .unwrap();

        // Restore backup -> restores original file AND creates a pre-restore safety snapshot
        let restored = restore_wtf_zip(
            &zip_bytes,
            &wtf_dir,
            &backups_dir,
            DownloadTarget::WowForever,
        )
        .unwrap();
        assert_eq!(restored.restored_files, 1);
        assert!(restored.safety_backup_path.is_some());
        assert!(Path::new(restored.safety_backup_path.as_ref().unwrap()).exists());

        let restored_lua =
            fs::read_to_string(wtf_dir.join("Account/MYACCT/SavedVariables/ElvUI.lua")).unwrap();
        assert!(restored_lua.contains("raid-v1"));
        assert_eq!(saved_record.source, "local");
    }

    #[test]
    fn test_restore_rejects_zip_slip() {
        let dir = tempfile::tempdir().unwrap();
        let wtf_dir = dir.path().join("WTF");
        let backups_dir = dir.path().join("backups");

        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(Cursor::new(&mut buf));
            zip.start_file("../escape.lua", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"evil").unwrap();
            zip.finish().unwrap();
        }

        let err =
            restore_wtf_zip(&buf, &wtf_dir, &backups_dir, DownloadTarget::WowRetail).unwrap_err();
        assert!(matches!(err, WranglerError::Security(_)));
    }
}
