use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::models::{GameFlavor, TocMetadata};

/// Strip WoW UI escape codes like `|cFF00FF00`, `|r`, `|Ticon:0|t`, and `|Aatlas|a`.
pub fn strip_wow_formatting(input: &str) -> String {
    static RE_COLOR: OnceLock<Regex> = OnceLock::new();
    static RE_TEXTURE: OnceLock<Regex> = OnceLock::new();
    static RE_ATLAS: OnceLock<Regex> = OnceLock::new();

    let re_color = RE_COLOR.get_or_init(|| Regex::new(r"(?i)\|c[0-9a-f]{8}|\|r").unwrap());
    let re_tex = RE_TEXTURE.get_or_init(|| Regex::new(r"\|T[^|]*\|t").unwrap());
    let re_atlas = RE_ATLAS.get_or_init(|| Regex::new(r"\|A[^|]*\|a").unwrap());

    let step1 = re_tex.replace_all(input, "");
    let step2 = re_atlas.replace_all(&step1, "");
    let step3 = re_color.replace_all(&step2, "");
    step3.trim().to_string()
}

/// Find the best `.toc` file inside `addon_dir` for the given `flavor`.
pub fn select_toc_file(addon_dir: &Path, flavor: GameFlavor) -> Option<PathBuf> {
    let folder_name = addon_dir.file_name()?.to_string_lossy().to_string();
    let entries: Vec<PathBuf> = fs::read_dir(addon_dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("toc"))
        })
        .collect();

    if entries.is_empty() {
        return None;
    }

    for suffix in flavor.toc_suffixes() {
        let expected = format!("{folder_name}{suffix}");
        if let Some(found) = entries.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(&expected))
        }) {
            return Some(found.clone());
        }
    }

    // Fallback: any `.toc` whose stem matches the folder name or the first `.toc` sorted alphabetically.
    let mut sorted = entries;
    sorted.sort();
    sorted
        .iter()
        .find(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(&folder_name))
        })
        .cloned()
        .or_else(|| sorted.into_iter().next())
}

pub fn parse_toc_file(path: &Path, folder_name: &str) -> Option<TocMetadata> {
    let bytes = fs::read(path).ok()?;
    let raw_content = String::from_utf8_lossy(&bytes);
    let toc_file = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("{folder_name}.toc"));
    Some(parse_toc_str(&raw_content, folder_name, &toc_file))
}

pub fn parse_toc_str(content: &str, folder_name: &str, toc_file: &str) -> TocMetadata {
    let mut meta = TocMetadata {
        folder_name: folder_name.to_string(),
        toc_file: toc_file.to_string(),
        title: folder_name.to_string(),
        raw_title: folder_name.to_string(),
        ..Default::default()
    };

    for raw_line in content.lines() {
        let line = raw_line.trim_start_matches('\u{feff}').trim();
        let Some(rest) = line.strip_prefix("##") else {
            continue;
        };
        let Some((raw_key, raw_val)) = rest.split_once(':') else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = raw_val.trim();
        if val.is_empty() {
            continue;
        }

        match key.as_str() {
            "title" => {
                meta.raw_title = val.to_string();
                let clean = strip_wow_formatting(val);
                if !clean.is_empty() {
                    meta.title = clean;
                }
            }
            "version" => {
                // Ignore unexpanded packager placeholders like @project-version@
                if !val.starts_with('@') || !val.ends_with('@') {
                    meta.version = Some(strip_wow_formatting(val));
                }
            }
            "author" => {
                meta.author = Some(strip_wow_formatting(val));
            }
            "notes" => {
                meta.notes = Some(strip_wow_formatting(val));
            }
            "interface" => {
                for v in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !meta.interface_versions.iter().any(|x| x == v) {
                        meta.interface_versions.push(v.to_string());
                    }
                }
            }
            "dependencies" | "requireddeps" | "dep" => {
                for dep in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !meta.dependencies.iter().any(|d| d.eq_ignore_ascii_case(dep)) {
                        meta.dependencies.push(dep.to_string());
                    }
                }
            }
            "optionaldeps" => {
                for dep in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !meta
                        .optional_deps
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(dep))
                    {
                        meta.optional_deps.push(dep.to_string());
                    }
                }
            }
            "x-part-of" => {
                meta.part_of = Some(val.to_string());
            }
            "x-wago-id" => {
                meta.wago_id = Some(val.to_string());
            }
            "x-wowi-id" => {
                meta.wowi_id = Some(val.to_string());
            }
            "x-tukui-projectid" => {
                meta.tukui_id = Some(val.to_string());
            }
            "x-github-repo" => {
                meta.github_repo = Some(val.to_string());
            }
            "x-curse-project-id" => {
                meta.curse_id = Some(val.to_string());
            }
            _ => {}
        }
    }

    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_wow_formatting() {
        assert_eq!(
            strip_wow_formatting("|cff1784d1ElvUI|r |TInterface\\Icons\\inv_misc:0|t"),
            "ElvUI"
        );
        assert_eq!(
            strip_wow_formatting("|cFFFFD100Deadly Boss Mods|r (Core)"),
            "Deadly Boss Mods (Core)"
        );
    }

    #[test]
    fn test_parse_toc_metadata() {
        let content = r#"
## Interface: 110007, 110100
## Title: |cff1784d1Details!|r Damage Meter
## Notes: Damage Meter for |cffff0000Raiding|r
## Author: Terciob
## Version: #Details.20250101.13200
## Dependencies: Ace3, LibStub
## OptionalDeps: SharedMedia
## X-Wago-ID: aN0b1c2D
## X-WoWI-ID: 23056
## X-Curse-Project-ID: 61284
## X-Part-Of: Details
"#;
        let meta = parse_toc_str(content, "Details_Streamer", "Details_Streamer.toc");
        assert_eq!(meta.title, "Details! Damage Meter");
        assert_eq!(meta.author.as_deref(), Some("Terciob"));
        assert_eq!(meta.version.as_deref(), Some("#Details.20250101.13200"));
        assert_eq!(meta.interface_versions, vec!["110007", "110100"]);
        assert_eq!(meta.dependencies, vec!["Ace3", "LibStub"]);
        assert_eq!(meta.optional_deps, vec!["SharedMedia"]);
        assert_eq!(meta.wago_id.as_deref(), Some("aN0b1c2D"));
        assert_eq!(meta.wowi_id.as_deref(), Some("23056"));
        assert_eq!(meta.part_of.as_deref(), Some("Details"));
    }

    #[test]
    fn test_select_toc_prefers_flavor_specific() {
        let dir = tempfile::tempdir().unwrap();
        let addon_dir = dir.path().join("MyAddon");
        fs::create_dir_all(&addon_dir).unwrap();
        fs::write(addon_dir.join("MyAddon.toc"), "## Title: Base").unwrap();
        fs::write(
            addon_dir.join("MyAddon_Mainline.toc"),
            "## Title: Mainline",
        )
        .unwrap();
        fs::write(addon_dir.join("MyAddon_Vanilla.toc"), "## Title: Vanilla").unwrap();

        let retail_toc = select_toc_file(&addon_dir, GameFlavor::Retail).unwrap();
        assert!(retail_toc.ends_with("MyAddon_Mainline.toc"));

        let era_toc = select_toc_file(&addon_dir, GameFlavor::ClassicEra).unwrap();
        assert!(era_toc.ends_with("MyAddon_Vanilla.toc"));
    }
}
