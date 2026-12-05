import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";

import type {
  AddonFlagsPatch,
  AppSettings,
  AppUpdateInfo,
  AppUpdateInstallResult,
  AppUpdateProgress,
  BackupRecord,
  BackupScope,
  BatchUpdateResult,
  DownloadTarget,
  ExecuteMirrorRequest,
  GameFlavor,
  GoogleDriveStatus,
  InstalledAddon,
  MirrorExecutionResult,
  MirrorPlan,
  MirrorProgress,
  Note,
  ProviderKind,
  ReleaseChannel,
  RestoreResult,
  SaveNoteRequest,
  SearchResponse,
  UpdateCheckSummary,
  WowInstallation,
  WtfSummary,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const api = {
  listInstallations: (): Promise<WowInstallation[]> =>
    invoke("list_installations"),

  detectInstallations: (): Promise<WowInstallation[]> =>
    invoke("detect_installations"),

  addInstallation: (
    path: string,
    customLabel?: string,
    flavorOverride?: GameFlavor
  ): Promise<WowInstallation[]> =>
    invoke("add_installation", {
      path,
      customLabel: customLabel ?? null,
      flavorOverride: flavorOverride ?? null,
    }),

  removeInstallation: (installationId: string): Promise<void> =>
    invoke("remove_installation", { installationId }),

  setDownloadTargetPath: (
    target: DownloadTarget,
    path: string
  ): Promise<WowInstallation> =>
    invoke("set_download_target_path", { target, path }),

  setActiveTarget: (target: DownloadTarget): Promise<AppSettings> =>
    invoke("set_active_target", { target }),

  listAddons: (installationId: string): Promise<InstalledAddon[]> =>
    invoke("list_addons", { installationId }),

  scanInstallation: (installationId: string): Promise<InstalledAddon[]> =>
    invoke("scan_installation", { installationId }),

  updateAddonFlags: (
    addonId: string,
    patch: AddonFlagsPatch
  ): Promise<InstalledAddon> =>
    invoke("update_addon_flags", { addonId, patch }),

  uninstallAddon: (addonId: string): Promise<void> =>
    invoke("uninstall_addon", { addonId }),

  getAddonFolderPath: (addonId: string): Promise<string> =>
    invoke("get_addon_folder_path", { addonId }),

  // Strictly user-initiated network commands
  checkUpdates: (installationId: string): Promise<UpdateCheckSummary> =>
    invoke("check_updates", { installationId }),

  searchAddons: (
    query: string,
    flavor: GameFlavor,
    provider?: ProviderKind | null
  ): Promise<SearchResponse> =>
    invoke("search_addons", {
      query,
      flavor,
      provider: provider ?? null,
    }),

  installAddon: (
    installationId: string,
    provider: ProviderKind,
    externalId: string,
    releaseChannel?: ReleaseChannel
  ): Promise<InstalledAddon> =>
    invoke("install_addon", {
      installationId,
      provider,
      externalId,
      releaseChannel: releaseChannel ?? null,
    }),

  installFromUrl: (
    installationId: string,
    url: string
  ): Promise<InstalledAddon> =>
    invoke("install_from_url", { installationId, url }),

  updateAddon: (addonId: string): Promise<InstalledAddon> =>
    invoke("update_addon", { addonId }),

  updateAllAddons: (installationId: string): Promise<BatchUpdateResult> =>
    invoke("update_all_addons", { installationId }),

  // Notes & Settings (local SQLite)
  listNotes: (addonId?: string | null): Promise<Note[]> =>
    invoke("list_notes", { addonId: addonId ?? null }),

  saveNote: (request: SaveNoteRequest): Promise<Note> =>
    invoke("save_note", { request }),

  deleteNote: (noteId: string): Promise<void> =>
    invoke("delete_note", { noteId }),

  getSettings: (): Promise<AppSettings> => invoke("get_settings"),

  saveSettings: (settings: AppSettings): Promise<AppSettings> =>
    invoke("save_settings", { settings }),

  getDataDir: (): Promise<string> => invoke("get_data_dir"),

  // SavedVariables / WTF Backups & Google Drive Sync (user-initiated)
  getLocalBackupDir: (): Promise<string> => invoke("get_local_backup_dir"),

  inspectTargetWtf: (installationId: string): Promise<WtfSummary> =>
    invoke("inspect_target_wtf", { installationId }),

  listLocalBackups: (
    target?: DownloadTarget | null
  ): Promise<BackupRecord[]> =>
    invoke("list_local_backups", { target: target ?? null }),

  createLocalBackup: (
    installationId: string,
    scope: BackupScope,
    label: string
  ): Promise<BackupRecord> =>
    invoke("create_local_backup", { installationId, scope, label }),

  restoreLocalBackup: (
    installationId: string,
    backupId: string
  ): Promise<RestoreResult> =>
    invoke("restore_local_backup", { installationId, backupId }),

  deleteLocalBackup: (backupId: string): Promise<void> =>
    invoke("delete_local_backup", { backupId }),

  getGdriveStatus: (): Promise<GoogleDriveStatus> =>
    invoke("get_gdrive_status"),

  saveGdriveConfig: (
    clientId: string,
    clientSecret?: string | null
  ): Promise<GoogleDriveStatus> =>
    invoke("save_gdrive_config", {
      clientId,
      clientSecret: clientSecret ?? null,
    }),

  connectGoogleDrive: (): Promise<GoogleDriveStatus> =>
    invoke("connect_google_drive"),

  disconnectGoogleDrive: (): Promise<GoogleDriveStatus> =>
    invoke("disconnect_google_drive"),

  listGdriveBackups: (
    target?: DownloadTarget | null
  ): Promise<BackupRecord[]> =>
    invoke("list_gdrive_backups", { target: target ?? null }),

  uploadGdriveBackup: (
    installationId: string,
    scope: BackupScope,
    label: string
  ): Promise<BackupRecord> =>
    invoke("upload_gdrive_backup", { installationId, scope, label }),

  restoreGdriveBackup: (
    installationId: string,
    fileId: string
  ): Promise<RestoreResult> =>
    invoke("restore_gdrive_backup", { installationId, fileId }),

  deleteGdriveBackup: (fileId: string): Promise<void> =>
    invoke("delete_gdrive_backup", { fileId }),

  // Wrangler Self-Update via GitHub Releases (strictly user-initiated)
  getAppVersion: (): Promise<string> => invoke("get_app_version"),

  checkAppUpdate: (): Promise<AppUpdateInfo> => invoke("check_app_update"),

  installAppUpdate: (update: AppUpdateInfo): Promise<AppUpdateInstallResult> =>
    invoke("install_app_update", { update }),

  onAppUpdateProgress: async (
    handler: (progress: AppUpdateProgress) => void
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<AppUpdateProgress>("app-update-progress", (event) => {
      handler(event.payload);
    });
  },

  // Cross-Version Addon & Settings Mirroring (strictly user-initiated)
  planMirror: (
    sourceInstallationId: string,
    destInstallationId: string
  ): Promise<MirrorPlan> =>
    invoke("plan_mirror", { sourceInstallationId, destInstallationId }),

  executeMirror: (
    request: ExecuteMirrorRequest
  ): Promise<MirrorExecutionResult> => invoke("execute_mirror", { request }),

  onMirrorProgress: async (
    handler: (progress: MirrorProgress) => void
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<MirrorProgress>("mirror-progress", (event) => {
      handler(event.payload);
    });
  },

  // OS helpers
  pickFolder: async (title = "Select World of Warcraft Folder"): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title,
    });
    return typeof selected === "string" ? selected : null;
  },

  openFolderInExplorer: async (path: string): Promise<void> => {
    if (!isTauriRuntime()) return;
    await openPath(path);
  },

  openExternalUrl: async (url: string): Promise<void> => {
    if (!isTauriRuntime()) {
      window.open(url, "_blank", "noopener,noreferrer");
      return;
    }
    await openUrl(url);
  },
};
