use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::error::{AppResult, WranglerError};
use crate::models::{
    AddonFlagsPatch, AddonStatus, AppSettings, DownloadTarget, GameFlavor, GoogleDriveCredentials,
    InstalledAddon, Note, ProviderKind, ReleaseChannel, SaveNoteRequest, TocMetadata,
    WowInstallation,
};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init()?;
        Ok(db)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;

            CREATE TABLE IF NOT EXISTS installations (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                root_path TEXT NOT NULL,
                addons_path TEXT NOT NULL UNIQUE,
                flavor TEXT NOT NULL,
                last_checked_at TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS addons (
                id TEXT PRIMARY KEY,
                installation_id TEXT NOT NULL,
                name TEXT NOT NULL,
                primary_folder TEXT NOT NULL,
                owned_folders_json TEXT NOT NULL,
                author TEXT,
                summary TEXT,
                installed_version TEXT,
                latest_version TEXT,
                latest_download_url TEXT,
                latest_changelog TEXT,
                provider TEXT NOT NULL,
                external_id TEXT,
                external_url TEXT,
                release_channel TEXT NOT NULL DEFAULT 'stable',
                is_ignored INTEGER NOT NULL DEFAULT 0,
                is_local_dev INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'unknown',
                status_message TEXT,
                toc_json TEXT,
                updated_at TEXT NOT NULL,
                last_checked_at TEXT,
                UNIQUE(installation_id, primary_folder),
                FOREIGN KEY(installation_id) REFERENCES installations(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                tags_json TEXT NOT NULL DEFAULT '[]',
                addon_id TEXT,
                addon_name TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(addon_id) REFERENCES addons(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_addons_installation ON addons(installation_id);
            CREATE INDEX IF NOT EXISTS idx_notes_addon ON notes(addon_id);
            "#,
        )?;
        Ok(())
    }

    // ── Installations ──────────────────────────────────────────────────────────

    pub fn list_installations(&self) -> AppResult<Vec<WowInstallation>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, label, root_path, addons_path, flavor, last_checked_at, created_at
             FROM installations
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WowInstallation {
                id: row.get(0)?,
                label: row.get(1)?,
                root_path: row.get(2)?,
                addons_path: row.get(3)?,
                flavor: GameFlavor::from_db_str(&row.get::<_, String>(4)?),
                last_checked_at: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn get_installation(&self, id: &str) -> AppResult<WowInstallation> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT id, label, root_path, addons_path, flavor, last_checked_at, created_at
             FROM installations WHERE id = ?1",
            params![id],
            |row| {
                Ok(WowInstallation {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    root_path: row.get(2)?,
                    addons_path: row.get(3)?,
                    flavor: GameFlavor::from_db_str(&row.get::<_, String>(4)?),
                    last_checked_at: row.get(5)?,
                    created_at: row.get(6)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| WranglerError::NotFound(format!("Installation {id}")))
    }

    pub fn upsert_installation(
        &self,
        label: String,
        root_path: String,
        addons_path: String,
        flavor: GameFlavor,
    ) -> AppResult<WowInstallation> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        if let Some(existing_id) = conn
            .query_row(
                "SELECT id FROM installations WHERE addons_path = ?1",
                params![&addons_path],
                |row| row.get::<_, String>(0),
            )
            .optional()?
        {
            conn.execute(
                "UPDATE installations SET label = ?1, root_path = ?2, flavor = ?3 WHERE id = ?4",
                params![&label, &root_path, flavor.as_db_str(), &existing_id],
            )?;
            drop(conn);
            return self.get_installation(&existing_id);
        }

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO installations (id, label, root_path, addons_path, flavor, last_checked_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)",
            params![&id, &label, &root_path, &addons_path, flavor.as_db_str(), &now],
        )?;
        Ok(WowInstallation {
            id,
            label,
            root_path,
            addons_path,
            flavor,
            last_checked_at: None,
            created_at: now,
        })
    }

    /// Assign or update the download folder for one of the 3 canonical WoW targets
    /// (WoW Retail, WoW Classic, WoW Forever), preserving the target's existing row ID if present.
    pub fn upsert_target_installation(
        &self,
        target: DownloadTarget,
        root_path: String,
        addons_path: String,
    ) -> AppResult<WowInstallation> {
        let flavor = target.flavor();
        let label = target.display_name().to_string();

        let existing = self.list_installations()?;
        let same_target = existing
            .iter()
            .find(|i| target.matches_flavor(i.flavor))
            .cloned();
        let same_path = existing
            .iter()
            .find(|i| i.addons_path.eq_ignore_ascii_case(&addons_path))
            .cloned();

        let conn = self.conn.lock().expect("db mutex poisoned");

        // If another target currently occupies the exact same addons_path, remove that conflict first.
        if let (Some(ref target_row), Some(ref path_row)) = (&same_target, &same_path) {
            if target_row.id != path_row.id {
                conn.execute(
                    "DELETE FROM installations WHERE id = ?1",
                    params![&path_row.id],
                )?;
            }
        }

        if let Some(target_row) = same_target {
            conn.execute(
                "UPDATE installations
                 SET label = ?1, root_path = ?2, addons_path = ?3, flavor = ?4
                 WHERE id = ?5",
                params![
                    &label,
                    &root_path,
                    &addons_path,
                    flavor.as_db_str(),
                    &target_row.id
                ],
            )?;
            drop(conn);
            return self.get_installation(&target_row.id);
        }

        drop(conn);
        self.upsert_installation(label, root_path, addons_path, flavor)
    }

    pub fn touch_installation_checked(&self, id: &str, checked_at: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE installations SET last_checked_at = ?1 WHERE id = ?2",
            params![checked_at, id],
        )?;
        Ok(())
    }

    pub fn remove_installation(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM installations WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Addons ─────────────────────────────────────────────────────────────────

    fn map_addon_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<InstalledAddon> {
        let owned_json: String = row.get(4)?;
        let owned_folders: Vec<String> = serde_json::from_str(&owned_json).unwrap_or_default();
        let toc_json: Option<String> = row.get(19)?;
        let toc: Option<TocMetadata> = toc_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok());
        let note_count: i64 = row.get(22)?;

        Ok(InstalledAddon {
            id: row.get(0)?,
            installation_id: row.get(1)?,
            name: row.get(2)?,
            primary_folder: row.get(3)?,
            owned_folders,
            author: row.get(5)?,
            summary: row.get(6)?,
            installed_version: row.get(7)?,
            latest_version: row.get(8)?,
            latest_download_url: row.get(9)?,
            latest_changelog: row.get(10)?,
            provider: ProviderKind::from_db_str(&row.get::<_, String>(11)?),
            external_id: row.get(12)?,
            external_url: row.get(13)?,
            release_channel: ReleaseChannel::from_db_str(&row.get::<_, String>(14)?),
            is_ignored: row.get::<_, i64>(15)? != 0,
            is_local_dev: row.get::<_, i64>(16)? != 0,
            status: AddonStatus::from_db_str(&row.get::<_, String>(17)?),
            status_message: row.get(18)?,
            toc,
            updated_at: row.get(20)?,
            last_checked_at: row.get(21)?,
            has_note: note_count > 0,
        })
    }

    pub fn list_addons(&self, installation_id: &str) -> AppResult<Vec<InstalledAddon>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT a.id, a.installation_id, a.name, a.primary_folder, a.owned_folders_json,
                    a.author, a.summary, a.installed_version, a.latest_version, a.latest_download_url,
                    a.latest_changelog, a.provider, a.external_id, a.external_url, a.release_channel,
                    a.is_ignored, a.is_local_dev, a.status, a.status_message, a.toc_json,
                    a.updated_at, a.last_checked_at,
                    (SELECT COUNT(*) FROM notes n WHERE n.addon_id = a.id) AS note_count
             FROM addons a
             WHERE a.installation_id = ?1
             ORDER BY LOWER(a.name) ASC",
        )?;
        let rows = stmt.query_map(params![installation_id], Self::map_addon_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_addon(&self, addon_id: &str) -> AppResult<InstalledAddon> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT a.id, a.installation_id, a.name, a.primary_folder, a.owned_folders_json,
                    a.author, a.summary, a.installed_version, a.latest_version, a.latest_download_url,
                    a.latest_changelog, a.provider, a.external_id, a.external_url, a.release_channel,
                    a.is_ignored, a.is_local_dev, a.status, a.status_message, a.toc_json,
                    a.updated_at, a.last_checked_at,
                    (SELECT COUNT(*) FROM notes n WHERE n.addon_id = a.id) AS note_count
             FROM addons a
             WHERE a.id = ?1",
            params![addon_id],
            Self::map_addon_row,
        )
        .optional()?
        .ok_or_else(|| WranglerError::NotFound(format!("Addon {addon_id}")))
    }

    pub fn upsert_addon(&self, addon: &InstalledAddon) -> AppResult<InstalledAddon> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let owned_json = serde_json::to_string(&addon.owned_folders)?;
        let toc_json = addon
            .toc
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;

        conn.execute(
            "INSERT INTO addons (
                id, installation_id, name, primary_folder, owned_folders_json,
                author, summary, installed_version, latest_version, latest_download_url,
                latest_changelog, provider, external_id, external_url, release_channel,
                is_ignored, is_local_dev, status, status_message, toc_json,
                updated_at, last_checked_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19, ?20,
                ?21, ?22
            )
            ON CONFLICT(installation_id, primary_folder) DO UPDATE SET
                name = excluded.name,
                owned_folders_json = excluded.owned_folders_json,
                author = excluded.author,
                summary = excluded.summary,
                installed_version = excluded.installed_version,
                latest_version = excluded.latest_version,
                latest_download_url = excluded.latest_download_url,
                latest_changelog = excluded.latest_changelog,
                provider = excluded.provider,
                external_id = excluded.external_id,
                external_url = excluded.external_url,
                release_channel = excluded.release_channel,
                is_ignored = excluded.is_ignored,
                is_local_dev = excluded.is_local_dev,
                status = excluded.status,
                status_message = excluded.status_message,
                toc_json = excluded.toc_json,
                updated_at = excluded.updated_at,
                last_checked_at = excluded.last_checked_at",
            params![
                &addon.id,
                &addon.installation_id,
                &addon.name,
                &addon.primary_folder,
                &owned_json,
                &addon.author,
                &addon.summary,
                &addon.installed_version,
                &addon.latest_version,
                &addon.latest_download_url,
                &addon.latest_changelog,
                addon.provider.as_str(),
                &addon.external_id,
                &addon.external_url,
                addon.release_channel.as_str(),
                i64::from(addon.is_ignored),
                i64::from(addon.is_local_dev),
                addon.status.as_str(),
                &addon.status_message,
                &toc_json,
                &addon.updated_at,
                &addon.last_checked_at,
            ],
        )?;

        let id: String = conn.query_row(
            "SELECT id FROM addons WHERE installation_id = ?1 AND primary_folder = ?2",
            params![&addon.installation_id, &addon.primary_folder],
            |row| row.get(0),
        )?;
        drop(conn);
        self.get_addon(&id)
    }

    pub fn update_addon_flags(
        &self,
        addon_id: &str,
        patch: AddonFlagsPatch,
    ) -> AppResult<InstalledAddon> {
        let mut addon = self.get_addon(addon_id)?;
        if let Some(v) = patch.is_ignored {
            addon.is_ignored = v;
        }
        if let Some(v) = patch.is_local_dev {
            addon.is_local_dev = v;
            if v {
                addon.status = AddonStatus::LocalDev;
                addon.status_message = Some("Marked as Local / Dev (protected)".to_string());
            }
        }
        if let Some(ch) = patch.release_channel {
            addon.release_channel = ch;
        }
        if let Some(prov) = patch.provider {
            addon.provider = prov;
        }
        if let Some(ext_id) = patch.external_id {
            addon.external_id = if ext_id.trim().is_empty() {
                None
            } else {
                Some(ext_id.trim().to_string())
            };
        }
        if let Some(ext_url) = patch.external_url {
            addon.external_url = if ext_url.trim().is_empty() {
                None
            } else {
                Some(ext_url.trim().to_string())
            };
        }

        if addon.is_local_dev {
            addon.status = AddonStatus::LocalDev;
        } else if addon.is_ignored {
            addon.status = AddonStatus::Ignored;
        } else if addon.status == AddonStatus::LocalDev || addon.status == AddonStatus::Ignored {
            addon.status = AddonStatus::Unknown;
            addon.status_message = None;
        }

        addon.updated_at = Utc::now().to_rfc3339();
        self.upsert_addon(&addon)
    }

    pub fn delete_addon(&self, addon_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM addons WHERE id = ?1", params![addon_id])?;
        Ok(())
    }

    pub fn delete_missing_addons(
        &self,
        installation_id: &str,
        present_primary_folders: &[String],
    ) -> AppResult<()> {
        let existing = self.list_addons(installation_id)?;
        for addon in existing {
            if !present_primary_folders
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&addon.primary_folder))
            {
                self.delete_addon(&addon.id)?;
            }
        }
        Ok(())
    }

    // ── Notes ──────────────────────────────────────────────────────────────────

    pub fn list_notes(&self, addon_id: Option<&str>) -> AppResult<Vec<Note>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut out = Vec::new();
        if let Some(aid) = addon_id {
            let mut stmt = conn.prepare(
                "SELECT id, title, content, tags_json, addon_id, addon_name, pinned, created_at, updated_at
                 FROM notes WHERE addon_id = ?1
                 ORDER BY pinned DESC, updated_at DESC",
            )?;
            let rows = stmt.query_map(params![aid], Self::map_note_row)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, title, content, tags_json, addon_id, addon_name, pinned, created_at, updated_at
                 FROM notes
                 ORDER BY pinned DESC, updated_at DESC",
            )?;
            let rows = stmt.query_map([], Self::map_note_row)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    fn map_note_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
        let tags_json: String = row.get(3)?;
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        Ok(Note {
            id: row.get(0)?,
            title: row.get(1)?,
            content: row.get(2)?,
            tags,
            addon_id: row.get(4)?,
            addon_name: row.get(5)?,
            pinned: row.get::<_, i64>(6)? != 0,
            created_at: row.get(7)?,
            updated_at: row.get(8)?,
        })
    }

    pub fn save_note(&self, req: SaveNoteRequest) -> AppResult<Note> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = Utc::now().to_rfc3339();
        let tags_json = serde_json::to_string(&req.tags)?;
        let title = if req.title.trim().is_empty() {
            "Untitled Note".to_string()
        } else {
            req.title.trim().to_string()
        };

        if let Some(id) = req.id {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT created_at FROM notes WHERE id = ?1",
                    params![&id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(created_at) = existing {
                conn.execute(
                    "UPDATE notes
                     SET title = ?1, content = ?2, tags_json = ?3, addon_id = ?4,
                         addon_name = ?5, pinned = ?6, updated_at = ?7
                     WHERE id = ?8",
                    params![
                        &title,
                        &req.content,
                        &tags_json,
                        &req.addon_id,
                        &req.addon_name,
                        i64::from(req.pinned),
                        &now,
                        &id
                    ],
                )?;
                return Ok(Note {
                    id,
                    title,
                    content: req.content,
                    tags: req.tags,
                    addon_id: req.addon_id,
                    addon_name: req.addon_name,
                    pinned: req.pinned,
                    created_at,
                    updated_at: now,
                });
            }
        }

        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO notes (id, title, content, tags_json, addon_id, addon_name, pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                &id,
                &title,
                &req.content,
                &tags_json,
                &req.addon_id,
                &req.addon_name,
                i64::from(req.pinned),
                &now,
                &now,
            ],
        )?;
        Ok(Note {
            id,
            title,
            content: req.content,
            tags: req.tags,
            addon_id: req.addon_id,
            addon_name: req.addon_name,
            pinned: req.pinned,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn delete_note(&self, note_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM notes WHERE id = ?1", params![note_id])?;
        Ok(())
    }

    // ── Settings ───────────────────────────────────────────────────────────────

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let val: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match val {
            Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<AppSettings> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![&json],
        )?;
        Ok(settings.clone())
    }

    pub fn set_active_target(&self, target: DownloadTarget) -> AppResult<AppSettings> {
        let mut settings = self.get_settings()?;
        settings.active_target = target;
        self.save_settings(&settings)
    }

    pub fn get_gdrive_credentials(&self) -> AppResult<GoogleDriveCredentials> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let val: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'gdrive_credentials'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match val {
            Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
            None => Ok(GoogleDriveCredentials::default()),
        }
    }

    pub fn save_gdrive_credentials(
        &self,
        creds: &GoogleDriveCredentials,
    ) -> AppResult<GoogleDriveCredentials> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let json = serde_json::to_string(creds)?;
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES ('gdrive_credentials', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![&json],
        )?;
        Ok(creds.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_installations_addons_notes_and_settings_crud() {
        let db = Database::open_in_memory().unwrap();

        let inst = db
            .upsert_installation(
                "Retail".into(),
                "C:\\Program Files (x86)\\World of Warcraft".into(),
                "C:\\Program Files (x86)\\World of Warcraft\\_retail_\\Interface\\AddOns".into(),
                GameFlavor::Retail,
            )
            .unwrap();
        assert_eq!(db.list_installations().unwrap().len(), 1);

        let now = Utc::now().to_rfc3339();
        let addon = InstalledAddon {
            id: Uuid::new_v4().to_string(),
            installation_id: inst.id.clone(),
            name: "ElvUI".into(),
            primary_folder: "ElvUI".into(),
            owned_folders: vec!["ElvUI".into(), "ElvUI_Options".into()],
            author: Some("Tukui".into()),
            summary: Some("UI replacement".into()),
            installed_version: Some("13.80".into()),
            latest_version: Some("13.81".into()),
            latest_download_url: Some("https://api.tukui.org/v1/download/elvui".into()),
            latest_changelog: None,
            provider: ProviderKind::TukUi,
            external_id: Some("elvui".into()),
            external_url: Some("https://tukui.org/elvui".into()),
            release_channel: ReleaseChannel::Stable,
            is_ignored: false,
            is_local_dev: false,
            status: AddonStatus::UpdateAvailable,
            status_message: None,
            toc: None,
            has_note: false,
            updated_at: now,
            last_checked_at: None,
        };
        let saved = db.upsert_addon(&addon).unwrap();
        assert_eq!(saved.owned_folders.len(), 2);

        let note = db
            .save_note(SaveNoteRequest {
                id: None,
                title: "ElvUI layout backup".into(),
                content: "# Profile notes\nExport string before raid.".into(),
                tags: vec!["ui".into(), "raid".into()],
                addon_id: Some(saved.id.clone()),
                addon_name: Some("ElvUI".into()),
                pinned: true,
            })
            .unwrap();
        assert_eq!(note.title, "ElvUI layout backup");

        let refreshed = db.get_addon(&saved.id).unwrap();
        assert!(refreshed.has_note);

        // Uninstalling addon keeps the note (ON DELETE SET NULL) so notes are never lost
        db.delete_addon(&saved.id).unwrap();
        let remaining_notes = db.list_notes(None).unwrap();
        assert_eq!(remaining_notes.len(), 1);
        assert!(remaining_notes[0].addon_id.is_none());

        let mut settings = db.get_settings().unwrap();
        settings.theme = "light".into();
        db.save_settings(&settings).unwrap();
        assert_eq!(db.get_settings().unwrap().theme, "light");
    }

    #[test]
    fn test_three_download_targets_and_active_target_persistence() {
        let db = Database::open_in_memory().unwrap();

        let retail = db
            .upsert_target_installation(
                DownloadTarget::WowRetail,
                "C:\\WoW".into(),
                "C:\\WoW\\_retail_\\Interface\\AddOns".into(),
            )
            .unwrap();
        let classic = db
            .upsert_target_installation(
                DownloadTarget::WowClassic,
                "C:\\WoW".into(),
                "C:\\WoW\\_classic_\\Interface\\AddOns".into(),
            )
            .unwrap();
        let forever = db
            .upsert_target_installation(
                DownloadTarget::WowForever,
                "C:\\WoW".into(),
                "C:\\WoW\\_classic_era_\\Interface\\AddOns".into(),
            )
            .unwrap();

        assert_eq!(retail.label, "WoW Retail");
        assert_eq!(classic.label, "WoW Classic");
        assert_eq!(forever.label, "WoW Forever");
        assert_eq!(db.list_installations().unwrap().len(), 3);

        // Updating WoW Forever's path updates in place while preserving its ID
        let updated_forever = db
            .upsert_target_installation(
                DownloadTarget::WowForever,
                "D:\\WoW".into(),
                "D:\\WoW\\_classic_era_\\Interface\\AddOns".into(),
            )
            .unwrap();
        assert_eq!(updated_forever.id, forever.id);
        assert_eq!(
            updated_forever.addons_path,
            "D:\\WoW\\_classic_era_\\Interface\\AddOns"
        );
        assert_eq!(db.list_installations().unwrap().len(), 3);

        // Persisting active target works across reads
        assert_eq!(db.get_settings().unwrap().active_target, DownloadTarget::WowRetail);
        db.set_active_target(DownloadTarget::WowForever).unwrap();
        assert_eq!(db.get_settings().unwrap().active_target, DownloadTarget::WowForever);
        db.set_active_target(DownloadTarget::WowClassic).unwrap();
        assert_eq!(db.get_settings().unwrap().active_target, DownloadTarget::WowClassic);
    }
}
