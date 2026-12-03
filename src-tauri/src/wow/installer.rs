use std::fs;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};

use zip::ZipArchive;

use crate::error::{AppResult, WranglerError};
use crate::models::{GameFlavor, TocMetadata};
use crate::wow::toc::{parse_toc_file, select_toc_file};

#[derive(Debug, Clone)]
pub struct ExtractedAddon {
    pub primary_folder: String,
    pub owned_folders: Vec<String>,
    pub primary_toc: TocMetadata,
}

/// Ensure a relative path inside a ZIP archive cannot escape the extraction directory (zip-slip protection).
fn sanitize_zip_path(raw: &str) -> AppResult<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();

    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s.contains(':') {
                    return Err(WranglerError::Security(format!(
                        "Unsafe drive prefix in ZIP entry: {raw}"
                    )));
                }
                clean.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WranglerError::Security(format!(
                    "Unsafe path traversal in ZIP entry: {raw}"
                )));
            }
        }
    }

    Ok(clean)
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

/// Find the directories containing `.toc` files inside the staged extraction directory.
fn discover_addon_folders(stage_root: &Path, flavor: GameFlavor) -> Vec<(String, PathBuf, TocMetadata)> {
    let mut direct = Vec::new();

    if let Ok(entries) = fs::read_dir(stage_root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "__MACOSX" {
                continue;
            }
            if let Some(toc_path) = select_toc_file(&p, flavor) {
                if let Some(meta) = parse_toc_file(&toc_path, &name) {
                    direct.push((name, p, meta));
                }
            }
        }
    }

    if !direct.is_empty() {
        direct.sort_by(|a, b| a.0.cmp(&b.0));
        return direct;
    }

    // Handle archives wrapped in a single parent directory (common on GitHub zip releases)
    let subdirs: Vec<PathBuf> = fs::read_dir(stage_root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !n.starts_with('.') && n != "__MACOSX")
        })
        .collect();

    if subdirs.len() == 1 {
        let nested = &subdirs[0];
        let mut nested_found = Vec::new();
        if let Ok(entries) = fs::read_dir(nested) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name == "__MACOSX" {
                    continue;
                }
                if let Some(toc_path) = select_toc_file(&p, flavor) {
                    if let Some(meta) = parse_toc_file(&toc_path, &name) {
                        nested_found.push((name, p, meta));
                    }
                }
            }
        }
        if !nested_found.is_empty() {
            nested_found.sort_by(|a, b| a.0.cmp(&b.0));
            return nested_found;
        }
    }

    Vec::new()
}

/// Choose the primary addon folder from a multi-folder package.
fn select_primary_folder(
    found: &[(String, PathBuf, TocMetadata)],
) -> (String, TocMetadata) {
    // Prefer a folder without `X-Part-Of` and shortest name (e.g., `ElvUI` over `ElvUI_Options`)
    let mut candidates: Vec<&(String, PathBuf, TocMetadata)> = found
        .iter()
        .filter(|(_, _, toc)| toc.part_of.is_none())
        .collect();
    if candidates.is_empty() {
        candidates = found.iter().collect();
    }
    candidates.sort_by(|a, b| {
        let a_core = a.0.to_ascii_lowercase().ends_with("-core");
        let b_core = b.0.to_ascii_lowercase().ends_with("-core");
        b_core
            .cmp(&a_core)
            .then_with(|| a.0.len().cmp(&b.0.len()))
            .then_with(|| a.0.cmp(&b.0))
    });
    let chosen = candidates[0];
    (chosen.0.clone(), chosen.2.clone())
}

/// Safely extract a downloaded addon ZIP into `addons_dir`, replacing only `previous_folders`
/// and the newly extracted folders. Never touches `WTF` or unrelated addons.
pub fn extract_addon_zip(
    zip_bytes: &[u8],
    addons_dir: &Path,
    flavor: GameFlavor,
    previous_folders: &[String],
) -> AppResult<ExtractedAddon> {
    fs::create_dir_all(addons_dir)?;

    let stage_dir = tempfile::tempdir()?;
    let cursor = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(cursor)?;

    for idx in 0..archive.len() {
        let mut file = archive.by_index(idx)?;
        let clean_rel = sanitize_zip_path(file.name())?;
        if clean_rel.as_os_str().is_empty() {
            continue;
        }
        let target = stage_dir.path().join(&clean_rel);
        if file.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&target)?;
            io::copy(&mut file, &mut out)?;
        }
    }

    let discovered = discover_addon_folders(stage_dir.path(), flavor);
    if discovered.is_empty() {
        return Err(WranglerError::InvalidInput(
            "ZIP archive did not contain any valid WoW addon folders with .toc files".into(),
        ));
    }

    // Remove previously owned folders first (only direct children of addons_dir)
    uninstall_addon_folders(addons_dir, previous_folders)?;

    let mut owned_folders = Vec::with_capacity(discovered.len());
    for (folder_name, src_path, _) in &discovered {
        validate_direct_folder_name(folder_name)?;
        let dst_path = addons_dir.join(folder_name);
        if dst_path.exists() {
            fs::remove_dir_all(&dst_path)?;
        }
        // Try fast rename first, fallback to recursive copy across filesystems
        if fs::rename(src_path, &dst_path).is_err() {
            copy_dir_recursive(src_path, &dst_path)?;
        }
        owned_folders.push(folder_name.clone());
    }

    let (primary_folder, primary_toc) = select_primary_folder(&discovered);
    Ok(ExtractedAddon {
        primary_folder,
        owned_folders,
        primary_toc,
    })
}

fn validate_direct_folder_name(name: &str) -> AppResult<()> {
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

/// Safely remove only validated direct child addon folders inside `addons_dir`.
pub fn uninstall_addon_folders(addons_dir: &Path, folders: &[String]) -> AppResult<()> {
    for folder in folders {
        validate_direct_folder_name(folder)?;
        let target = addons_dir.join(folder);
        if target.exists() && target.is_dir() {
            fs::remove_dir_all(&target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default();
            for (name, content) in entries {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(content.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        buf
    }

    #[test]
    fn test_extract_multifolder_addon_and_replace_old() {
        let dir = tempfile::tempdir().unwrap();
        let addons_dir = dir.path().join("AddOns");
        fs::create_dir_all(addons_dir.join("OldModule")).unwrap();
        fs::create_dir_all(addons_dir.join("UnrelatedAddon")).unwrap();

        let bytes = make_zip(&[
            ("CoolAddon/CoolAddon.toc", "## Title: Cool Addon\n## Version: 2.0.0\n"),
            ("CoolAddon/Main.lua", "print('hello')"),
            (
                "CoolAddon_Config/CoolAddon_Config.toc",
                "## Title: Cool Addon Config\n## X-Part-Of: CoolAddon\n",
            ),
        ]);

        let extracted = extract_addon_zip(
            &bytes,
            &addons_dir,
            GameFlavor::Retail,
            &["OldModule".to_string()],
        )
        .unwrap();

        assert_eq!(extracted.primary_folder, "CoolAddon");
        assert_eq!(extracted.owned_folders, vec!["CoolAddon", "CoolAddon_Config"]);
        assert_eq!(extracted.primary_toc.version.as_deref(), Some("2.0.0"));
        assert!(!addons_dir.join("OldModule").exists());
        assert!(addons_dir.join("UnrelatedAddon").exists());
        assert!(addons_dir.join("CoolAddon/Main.lua").exists());
    }

    #[test]
    fn test_rejects_zip_slip_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let addons_dir = dir.path().join("AddOns");
        let bytes = make_zip(&[("../evil.txt", "pwned")]);
        let err = extract_addon_zip(&bytes, &addons_dir, GameFlavor::Retail, &[]).unwrap_err();
        assert!(matches!(err, WranglerError::Security(_)));
    }

    #[test]
    fn test_handles_wrapped_github_archive() {
        let dir = tempfile::tempdir().unwrap();
        let addons_dir = dir.path().join("AddOns");
        let bytes = make_zip(&[
            ("repo-v1.0/MyPkg/MyPkg.toc", "## Title: MyPkg\n## Version: 1.0\n"),
            ("repo-v1.0/MyPkg/Core.lua", "-- lua"),
        ]);
        let extracted = extract_addon_zip(&bytes, &addons_dir, GameFlavor::Retail, &[]).unwrap();
        assert_eq!(extracted.primary_folder, "MyPkg");
        assert!(addons_dir.join("MyPkg/Core.lua").exists());
    }
}
