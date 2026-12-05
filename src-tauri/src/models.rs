use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DownloadTarget {
    #[default]
    WowRetail,
    WowClassic,
    WowForever,
}

impl DownloadTarget {
    pub fn all() -> &'static [DownloadTarget] {
        &[
            DownloadTarget::WowRetail,
            DownloadTarget::WowClassic,
            DownloadTarget::WowForever,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            DownloadTarget::WowRetail => "WoW Retail",
            DownloadTarget::WowClassic => "WoW Classic",
            DownloadTarget::WowForever => "WoW Forever",
        }
    }

    pub fn flavor(&self) -> GameFlavor {
        match self {
            DownloadTarget::WowRetail => GameFlavor::Retail,
            DownloadTarget::WowClassic => GameFlavor::Classic,
            DownloadTarget::WowForever => GameFlavor::ClassicEra,
        }
    }

    pub fn folder_name(&self) -> &'static str {
        self.flavor().folder_name()
    }

    pub fn from_flavor(flavor: GameFlavor) -> Self {
        match flavor {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => {
                DownloadTarget::WowRetail
            }
            GameFlavor::Classic | GameFlavor::ClassicPtr => DownloadTarget::WowClassic,
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => DownloadTarget::WowForever,
        }
    }

    pub fn matches_flavor(&self, flavor: GameFlavor) -> bool {
        Self::from_flavor(flavor) == *self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameFlavor {
    Retail,
    Classic,
    ClassicEra,
    ClassicTitan,
    Ptr,
    XPtr,
    Beta,
    ClassicPtr,
}

impl GameFlavor {
    pub fn folder_name(&self) -> &'static str {
        match self {
            GameFlavor::Retail => "_retail_",
            GameFlavor::Classic => "_classic_",
            GameFlavor::ClassicEra => "_classic_era_",
            GameFlavor::ClassicTitan => "_classic_titan_",
            GameFlavor::Ptr => "_ptr_",
            GameFlavor::XPtr => "_xptr_",
            GameFlavor::Beta => "_beta_",
            GameFlavor::ClassicPtr => "_classic_ptr_",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            GameFlavor::Retail => "WoW Retail",
            GameFlavor::Classic => "WoW Classic",
            GameFlavor::ClassicEra => "WoW Forever",
            GameFlavor::ClassicTitan => "WoW Forever (Anniversary)",
            GameFlavor::Ptr => "Retail PTR",
            GameFlavor::XPtr => "Retail XPTR",
            GameFlavor::Beta => "Retail Beta",
            GameFlavor::ClassicPtr => "Classic PTR",
        }
    }

    pub fn from_folder_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "_retail_" => Some(GameFlavor::Retail),
            "_classic_" => Some(GameFlavor::Classic),
            "_classic_era_" => Some(GameFlavor::ClassicEra),
            "_classic_titan_" => Some(GameFlavor::ClassicTitan),
            "_ptr_" => Some(GameFlavor::Ptr),
            "_xptr_" => Some(GameFlavor::XPtr),
            "_beta_" => Some(GameFlavor::Beta),
            "_classic_ptr_" => Some(GameFlavor::ClassicPtr),
            _ => None,
        }
    }

    pub fn all() -> &'static [GameFlavor] {
        &[
            GameFlavor::Retail,
            GameFlavor::Classic,
            GameFlavor::ClassicEra,
            GameFlavor::ClassicTitan,
            GameFlavor::Ptr,
            GameFlavor::XPtr,
            GameFlavor::Beta,
            GameFlavor::ClassicPtr,
        ]
    }

    /// Preferred `.toc` filename suffixes ordered from highest to lowest specificity.
    pub fn toc_suffixes(&self) -> &'static [&'static str] {
        match self {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => {
                &["_Mainline.toc", "-Mainline.toc", ".toc"]
            }
            GameFlavor::Classic | GameFlavor::ClassicPtr => &[
                "_Mists.toc",
                "-Mists.toc",
                "_Cata.toc",
                "-Cata.toc",
                "_Wrath.toc",
                "_WOTLKC.toc",
                "_Classic.toc",
                "-Classic.toc",
                ".toc",
            ],
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => &[
                "_Vanilla.toc",
                "-Vanilla.toc",
                "_Classic.toc",
                "-Classic.toc",
                ".toc",
            ],
        }
    }

    /// Normalized provider flavor key used by Hub / Wago / GitHub release filters.
    pub fn provider_tag(&self) -> &'static str {
        match self {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => "retail",
            GameFlavor::Classic | GameFlavor::ClassicPtr => "classic",
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => "classic_era",
        }
    }

    pub fn as_db_str(&self) -> &'static str {
        match self {
            GameFlavor::Retail => "retail",
            GameFlavor::Classic => "classic",
            GameFlavor::ClassicEra => "classic_era",
            GameFlavor::ClassicTitan => "classic_titan",
            GameFlavor::Ptr => "ptr",
            GameFlavor::XPtr => "xptr",
            GameFlavor::Beta => "beta",
            GameFlavor::ClassicPtr => "classic_ptr",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "retail" => GameFlavor::Retail,
            "classic" => GameFlavor::Classic,
            "classic_era" => GameFlavor::ClassicEra,
            "classic_titan" => GameFlavor::ClassicTitan,
            "ptr" => GameFlavor::Ptr,
            "xptr" => GameFlavor::XPtr,
            "beta" => GameFlavor::Beta,
            "classic_ptr" => GameFlavor::ClassicPtr,
            _ => GameFlavor::Retail,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    WowUpHub,
    WowInterface,
    TukUi,
    GitHub,
    Wago,
    DirectUrl,
    Local,
}

impl ProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::WowUpHub => "wow_up_hub",
            ProviderKind::WowInterface => "wow_interface",
            ProviderKind::TukUi => "tuk_ui",
            ProviderKind::GitHub => "git_hub",
            ProviderKind::Wago => "wago",
            ProviderKind::DirectUrl => "direct_url",
            ProviderKind::Local => "local",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ProviderKind::WowUpHub => "WowUp Hub",
            ProviderKind::WowInterface => "WoWInterface",
            ProviderKind::TukUi => "TukUI / ElvUI",
            ProviderKind::GitHub => "GitHub",
            ProviderKind::Wago => "Wago Addons",
            ProviderKind::DirectUrl => "Direct URL",
            ProviderKind::Local => "Local / Dev",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "wow_up_hub" => ProviderKind::WowUpHub,
            "wow_interface" => ProviderKind::WowInterface,
            "tuk_ui" => ProviderKind::TukUi,
            "git_hub" => ProviderKind::GitHub,
            "wago" => ProviderKind::Wago,
            "direct_url" => ProviderKind::DirectUrl,
            _ => ProviderKind::Local,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseChannel {
    #[default]
    Stable,
    Beta,
    Alpha,
}

impl ReleaseChannel {
    pub fn as_str(&self) -> &'static str {
        match self {
            ReleaseChannel::Stable => "stable",
            ReleaseChannel::Beta => "beta",
            ReleaseChannel::Alpha => "alpha",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "beta" => ReleaseChannel::Beta,
            "alpha" => ReleaseChannel::Alpha,
            _ => ReleaseChannel::Stable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AddonStatus {
    UpToDate,
    UpdateAvailable,
    Ignored,
    LocalDev,
    Unmatched,
    #[default]
    Unknown,
    Error,
}

impl AddonStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            AddonStatus::UpToDate => "up_to_date",
            AddonStatus::UpdateAvailable => "update_available",
            AddonStatus::Ignored => "ignored",
            AddonStatus::LocalDev => "local_dev",
            AddonStatus::Unmatched => "unmatched",
            AddonStatus::Unknown => "unknown",
            AddonStatus::Error => "error",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "up_to_date" => AddonStatus::UpToDate,
            "update_available" => AddonStatus::UpdateAvailable,
            "ignored" => AddonStatus::Ignored,
            "local_dev" => AddonStatus::LocalDev,
            "unmatched" => AddonStatus::Unmatched,
            "error" => AddonStatus::Error,
            _ => AddonStatus::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WowInstallation {
    pub id: String,
    pub label: String,
    pub root_path: String,
    pub addons_path: String,
    pub flavor: GameFlavor,
    pub last_checked_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TocMetadata {
    pub folder_name: String,
    pub toc_file: String,
    pub title: String,
    pub raw_title: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub notes: Option<String>,
    pub interface_versions: Vec<String>,
    pub dependencies: Vec<String>,
    pub optional_deps: Vec<String>,
    pub part_of: Option<String>,
    pub wago_id: Option<String>,
    pub wowi_id: Option<String>,
    pub tukui_id: Option<String>,
    pub github_repo: Option<String>,
    pub curse_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAddon {
    pub id: String,
    pub installation_id: String,
    pub name: String,
    pub primary_folder: String,
    pub owned_folders: Vec<String>,
    pub author: Option<String>,
    pub summary: Option<String>,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub latest_download_url: Option<String>,
    pub latest_changelog: Option<String>,
    pub provider: ProviderKind,
    pub external_id: Option<String>,
    pub external_url: Option<String>,
    pub release_channel: ReleaseChannel,
    pub is_ignored: bool,
    pub is_local_dev: bool,
    pub status: AddonStatus,
    pub status_message: Option<String>,
    pub toc: Option<TocMetadata>,
    pub has_note: bool,
    pub updated_at: String,
    pub last_checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub provider: ProviderKind,
    pub external_id: String,
    pub name: String,
    pub summary: String,
    pub author: String,
    pub download_count: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub external_url: Option<String>,
    pub latest_version: Option<String>,
    pub download_url: Option<String>,
    pub changelog: Option<String>,
    pub game_flavors: Vec<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderError {
    pub provider: ProviderKind,
    pub addon_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckSummary {
    pub installation_id: String,
    pub checked_at: String,
    pub total_checked: usize,
    pub updates_available: usize,
    pub up_to_date: usize,
    pub skipped_local: usize,
    pub skipped_ignored: usize,
    pub unmatched: usize,
    pub errors: Vec<ProviderError>,
    pub addons: Vec<InstalledAddon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub addon_id: Option<String>,
    pub addon_name: Option<String>,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub enabled_providers: Vec<ProviderKind>,
    pub github_token: Option<String>,
    pub wago_token: Option<String>,
    pub default_release_channel: ReleaseChannel,
    #[serde(default)]
    pub active_target: DownloadTarget,
    #[serde(default)]
    pub local_backup_dir: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            enabled_providers: vec![
                ProviderKind::WowUpHub,
                ProviderKind::WowInterface,
                ProviderKind::TukUi,
                ProviderKind::GitHub,
                ProviderKind::Wago,
            ],
            github_token: None,
            wago_token: None,
            default_release_channel: ReleaseChannel::Stable,
            active_target: DownloadTarget::WowRetail,
            local_backup_dir: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackupScope {
    #[default]
    SavedVariablesOnly,
    FullWtf,
}

impl BackupScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            BackupScope::SavedVariablesOnly => "saved_variables_only",
            BackupScope::FullWtf => "full_wtf",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "full_wtf" => BackupScope::FullWtf,
            _ => BackupScope::SavedVariablesOnly,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WtfSummary {
    pub exists: bool,
    pub wtf_path: String,
    pub saved_variables_files: usize,
    pub total_files: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub target: DownloadTarget,
    pub flavor: GameFlavor,
    pub scope: BackupScope,
    pub label: String,
    pub created_at: String,
    pub file_count: usize,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: String,
    pub filename: String,
    pub label: String,
    pub target: DownloadTarget,
    pub scope: BackupScope,
    pub source: String, // "local" | "google_drive"
    pub size_bytes: u64,
    pub file_count: Option<usize>,
    pub created_at: String,
    pub local_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub restored_files: usize,
    pub wtf_path: String,
    pub safety_backup_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleDriveCredentials {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub expires_at: Option<String>,
    pub connected_email: Option<String>,
    pub backup_folder_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleDriveStatus {
    pub connected: bool,
    pub has_client_id: bool,
    pub client_id: Option<String>,
    pub has_client_secret: bool,
    pub email: Option<String>,
    pub folder_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonFlagsPatch {
    pub is_ignored: Option<bool>,
    pub is_local_dev: Option<bool>,
    pub release_channel: Option<ReleaseChannel>,
    pub provider: Option<ProviderKind>,
    pub external_id: Option<String>,
    pub external_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveNoteRequest {
    pub id: Option<String>,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub addon_id: Option<String>,
    pub addon_name: Option<String>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub checksum_url: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInstallResult {
    pub version: String,
    pub installer_path: String,
    pub sha256: String,
    pub checksum_verified: bool,
    pub launched_installer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirrorAvailability {
    Available,
    AlreadyInstalled,
    LocalCopyable,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorPlanItem {
    pub source_addon_id: String,
    pub name: String,
    pub primary_folder: String,
    pub owned_folders: Vec<String>,
    pub source_provider: ProviderKind,
    pub source_version: Option<String>,
    pub availability: MirrorAvailability,
    pub reason: Option<String>,
    pub dest_installed_version: Option<String>,
    pub resolved_provider: Option<ProviderKind>,
    pub resolved_external_id: Option<String>,
    pub resolved_version: Option<String>,
    pub resolved_download_url: Option<String>,
    pub resolved_external_url: Option<String>,
    pub resolved_changelog: Option<String>,
    pub release_channel: ReleaseChannel,
    pub is_local_dev: bool,
    pub has_saved_variables: bool,
    pub saved_variables_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorPlan {
    pub source_target: DownloadTarget,
    pub dest_target: DownloadTarget,
    pub source_installation_id: String,
    pub dest_installation_id: String,
    pub checked_at: String,
    pub total_source_addons: usize,
    pub available_count: usize,
    pub already_installed_count: usize,
    pub local_copyable_count: usize,
    pub unavailable_count: usize,
    pub addons_with_settings_count: usize,
    pub items: Vec<MirrorPlanItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteMirrorRequest {
    pub source_installation_id: String,
    pub dest_installation_id: String,
    pub items: Vec<MirrorPlanItem>,
    pub copy_settings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorProgress {
    pub current: usize,
    pub total: usize,
    pub addon_name: String,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorExecutionResult {
    pub installed_count: usize,
    pub copied_local_count: usize,
    pub copied_settings_files: usize,
    pub safety_backup_path: Option<String>,
    pub errors: Vec<ProviderError>,
}
