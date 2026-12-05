import { create } from "zustand";
import { api, isTauriRuntime } from "../lib/api";
import {
  DOWNLOAD_TARGETS,
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  type AddonFlagsPatch,
  type AppSettings,
  type AppUpdateInfo,
  type AppUpdateProgress,
  type BackupRecord,
  type BackupScope,
  type DownloadTarget,
  type GameFlavor,
  type GoogleDriveStatus,
  type InstalledAddon,
  type MirrorExecutionResult,
  type MirrorPlan,
  type MirrorPlanItem,
  type MirrorProgress,
  type Note,
  type ProviderError,
  type ProviderKind,
  type SaveNoteRequest,
  type SearchResult,
  type UpdateCheckSummary,
  type WowInstallation,
  type WtfSummary,
} from "../lib/types";

export type NavView = "addons" | "discover" | "mirror" | "backups" | "notes" | "settings";

export interface Toast {
  id: string;
  message: string;
  kind: "info" | "success" | "error";
}

const ACTIVE_TARGET_STORAGE_KEY = "wrangler.activeTarget";

export function readStoredTarget(): DownloadTarget {
  if (typeof window === "undefined") return "wow_retail";
  try {
    const raw = window.localStorage.getItem(ACTIVE_TARGET_STORAGE_KEY);
    if (raw && (DOWNLOAD_TARGETS as string[]).includes(raw)) {
      return raw as DownloadTarget;
    }
  } catch {
    // Ignore storage access errors in restricted environments
  }
  return "wow_retail";
}

function writeStoredTarget(target: DownloadTarget) {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(ACTIVE_TARGET_STORAGE_KEY, target);
  } catch {
    // Ignore storage access errors
  }
}

const DEFAULT_GDRIVE_STATUS: GoogleDriveStatus = {
  connected: false,
  hasClientId: false,
  clientId: null,
  hasClientSecret: false,
  email: null,
  folderName: "Wrangler Backups",
};

interface AppStore {
  activeView: NavView;
  bootstrapped: boolean;
  dataDir: string;
  localBackupDir: string;

  activeTarget: DownloadTarget;
  installations: WowInstallation[];
  activeInstallationId: string | null;
  addons: InstalledAddon[];
  selectedAddonId: string | null;

  scanning: boolean;
  checkingUpdates: boolean;
  lastCheckSummary: UpdateCheckSummary | null;
  updatingAddonIds: Record<string, boolean>;
  updatingAll: boolean;

  // Discover state
  searchQuery: string;
  searchProvider: ProviderKind | null;
  searchResults: SearchResult[];
  searchErrors: ProviderError[];
  searching: boolean;
  hasSearched: boolean;
  installingKeys: Record<string, boolean>;

  // Backups & Google Drive Sync state (strictly user-initiated)
  wtfSummary: WtfSummary | null;
  localBackups: BackupRecord[];
  gdriveStatus: GoogleDriveStatus;
  gdriveBackups: BackupRecord[];
  gdriveFetchedOnce: boolean;
  loadingLocalBackups: boolean;
  creatingBackup: boolean;
  syncingDrive: boolean;
  connectingDrive: boolean;
  restoringBackupId: string | null;

  // Notes state
  notes: Note[];
  selectedNoteId: string | null;

  // Wrangler App Self-Update (strictly user-initiated)
  appVersion: string;
  appUpdateInfo: AppUpdateInfo | null;
  checkingAppUpdate: boolean;
  installingAppUpdate: boolean;
  appUpdateProgress: AppUpdateProgress | null;

  // Cross-Version Mirroring (strictly user-initiated)
  mirrorPlan: MirrorPlan | null;
  planningMirror: boolean;
  executingMirror: boolean;
  mirrorProgress: MirrorProgress | null;
  lastMirrorResult: MirrorExecutionResult | null;

  // Settings
  settings: AppSettings;
  toasts: Toast[];

  setActiveView: (view: NavView) => void;
  setSelectedAddonId: (id: string | null) => void;
  setSelectedNoteId: (id: string | null) => void;
  setSearchQuery: (q: string) => void;
  setSearchProvider: (p: ProviderKind | null) => void;
  pushToast: (message: string, kind?: Toast["kind"]) => void;
  dismissToast: (id: string) => void;

  // Persistent 3-target selector (WoW Retail / WoW Classic / WoW Forever)
  setActiveTarget: (target: DownloadTarget) => Promise<void>;
  setDownloadTargetFolder: (target: DownloadTarget, path: string) => Promise<void>;

  // Local-only startup & disk actions (NEVER triggers network calls)
  bootstrap: () => Promise<void>;
  selectInstallation: (installationId: string) => Promise<void>;
  detectInstallations: () => Promise<void>;
  addInstallationByPath: (
    path: string,
    label?: string,
    flavor?: GameFlavor
  ) => Promise<void>;
  removeInstallation: (installationId: string) => Promise<void>;
  scanActiveInstallation: () => Promise<void>;
  updateAddonFlags: (addonId: string, patch: AddonFlagsPatch) => Promise<void>;
  uninstallAddon: (addonId: string) => Promise<void>;

  // Explicitly user-initiated addon network actions
  checkUpdatesForActive: () => Promise<void>;
  updateSingleAddon: (addonId: string) => Promise<void>;
  updateAllAvailable: () => Promise<void>;
  runSearch: (query?: string, provider?: ProviderKind | null) => Promise<void>;
  installFromSearch: (result: SearchResult) => Promise<void>;
  installFromUrl: (url: string) => Promise<void>;

  // Backups & Google Drive Sync (user-initiated)
  refreshLocalBackups: () => Promise<void>;
  createLocalBackup: (scope: BackupScope, label: string) => Promise<void>;
  restoreLocalBackup: (backupId: string) => Promise<void>;
  deleteLocalBackup: (backupId: string) => Promise<void>;
  setCustomLocalBackupDir: (path: string | null) => Promise<void>;
  saveGdriveConfig: (clientId: string, clientSecret?: string | null) => Promise<void>;
  connectGoogleDrive: () => Promise<void>;
  disconnectGoogleDrive: () => Promise<void>;
  refreshGdriveBackups: () => Promise<void>;
  uploadGdriveBackup: (scope: BackupScope, label: string) => Promise<void>;
  restoreGdriveBackup: (fileId: string) => Promise<void>;
  deleteGdriveBackup: (fileId: string) => Promise<void>;

  // Wrangler App Self-Update (strictly user-initiated)
  checkForAppUpdate: () => Promise<void>;
  installAppUpdate: () => Promise<void>;

  // Cross-Version Mirroring (strictly user-initiated)
  runMirrorPlan: (
    sourceTarget: DownloadTarget,
    destTarget: DownloadTarget
  ) => Promise<void>;
  runExecuteMirror: (
    items: MirrorPlanItem[],
    copySettings: boolean
  ) => Promise<void>;
  clearMirrorPlan: () => void;

  // Notes & Settings
  refreshNotes: () => Promise<void>;
  saveNote: (req: SaveNoteRequest) => Promise<Note | null>;
  deleteNote: (noteId: string) => Promise<void>;
  saveSettings: (next: AppSettings) => Promise<void>;
}

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  enabledProviders: [
    "wow_up_hub",
    "wow_interface",
    "tuk_ui",
    "git_hub",
    "wago",
  ],
  githubToken: null,
  wagoToken: null,
  defaultReleaseChannel: "stable",
  activeTarget: "wow_retail",
  localBackupDir: null,
};

function applyThemeToDocument(theme: AppSettings["theme"]) {
  if (typeof document === "undefined") return;
  let resolved: "dark" | "light" = "dark";
  if (theme === "light") {
    resolved = "light";
  } else if (theme === "system" && typeof window !== "undefined") {
    resolved = window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  }
  document.documentElement.dataset.theme = resolved;
}

export const useAppStore = create<AppStore>((set, get) => ({
  activeView: "addons",
  bootstrapped: false,
  dataDir: "",
  localBackupDir: "",

  activeTarget: readStoredTarget(),
  installations: [],
  activeInstallationId: null,
  addons: [],
  selectedAddonId: null,

  scanning: false,
  checkingUpdates: false,
  lastCheckSummary: null,
  updatingAddonIds: {},
  updatingAll: false,

  searchQuery: "",
  searchProvider: null,
  searchResults: [],
  searchErrors: [],
  searching: false,
  hasSearched: false,
  installingKeys: {},

  wtfSummary: null,
  localBackups: [],
  gdriveStatus: DEFAULT_GDRIVE_STATUS,
  gdriveBackups: [],
  gdriveFetchedOnce: false,
  loadingLocalBackups: false,
  creatingBackup: false,
  syncingDrive: false,
  connectingDrive: false,
  restoringBackupId: null,

  notes: [],
  selectedNoteId: null,

  appVersion: "0.1.0",
  appUpdateInfo: null,
  checkingAppUpdate: false,
  installingAppUpdate: false,
  appUpdateProgress: null,

  mirrorPlan: null,
  planningMirror: false,
  executingMirror: false,
  mirrorProgress: null,
  lastMirrorResult: null,

  settings: DEFAULT_SETTINGS,
  toasts: [],

  setActiveView: (activeView) => set({ activeView }),
  setSelectedAddonId: (selectedAddonId) => set({ selectedAddonId }),
  setSelectedNoteId: (selectedNoteId) => set({ selectedNoteId }),
  setSearchQuery: (searchQuery) => set({ searchQuery }),
  setSearchProvider: (searchProvider) => set({ searchProvider }),

  pushToast: (message, kind = "info") => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { id, message, kind }] }));
    setTimeout(() => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    }, 4500);
  },

  dismissToast: (id) =>
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  setActiveTarget: async (target) => {
    writeStoredTarget(target);
    const matching = findInstallationForTarget(get().installations, target);
    const prevTarget = get().activeTarget;

    set((s) => ({
      activeTarget: target,
      activeInstallationId: matching?.id ?? null,
      selectedAddonId: null,
      lastCheckSummary: null,
      wtfSummary: null,
      settings: { ...s.settings, activeTarget: target },
      ...(prevTarget !== target
        ? {
            searchResults: [],
            searchErrors: [],
            hasSearched: false,
            gdriveBackups: [],
            gdriveFetchedOnce: false,
          }
        : {}),
      ...(matching ? {} : { addons: [] }),
    }));

    if (!isTauriRuntime()) return;

    try {
      await api.setActiveTarget(target);
      if (matching) {
        const addons = await api.listAddons(matching.id);
        set({ addons });
      } else {
        set({ addons: [] });
      }
      if (get().activeView === "backups") {
        await get().refreshLocalBackups();
      }
    } catch (err) {
      get().pushToast(`Could not switch WoW version: ${String(err)}`, "error");
    }
  },

  setDownloadTargetFolder: async (target, path) => {
    if (!isTauriRuntime()) return;
    try {
      const updatedInst = await api.setDownloadTargetPath(target, path);
      const installations = await api.listInstallations();
      const isCurrentTarget = get().activeTarget === target;
      const addons = isCurrentTarget
        ? await api.listAddons(updatedInst.id)
        : get().addons;

      set({
        installations,
        ...(isCurrentTarget
          ? { activeInstallationId: updatedInst.id, addons }
          : {}),
      });
      if (isCurrentTarget && get().activeView === "backups") {
        await get().refreshLocalBackups();
      }
      get().pushToast(
        `Configured ${DOWNLOAD_TARGET_META[target].label} download folder and scanned disk`,
        "success"
      );
    } catch (err) {
      get().pushToast(
        `Could not configure ${DOWNLOAD_TARGET_META[target].label}: ${String(err)}`,
        "error"
      );
    }
  },

  bootstrap: async () => {
    if (!isTauriRuntime()) {
      applyThemeToDocument("dark");
      const stored = readStoredTarget();
      const matching = findInstallationForTarget(get().installations, stored);
      set((s) => ({
        activeTarget: stored,
        activeInstallationId: matching?.id ?? s.activeInstallationId,
        settings: { ...s.settings, activeTarget: stored },
        bootstrapped: true,
      }));
      return;
    }

    try {
      // Strictly local SQLite + local disk read. ZERO network requests on startup.
      const [
        settings,
        installations,
        notes,
        dataDir,
        localBackupDir,
        gdriveStatus,
        appVersion,
      ] = await Promise.all([
        api.getSettings(),
        api.listInstallations(),
        api.listNotes(),
        api.getDataDir(),
        api.getLocalBackupDir(),
        api.getGdriveStatus(),
        api.getAppVersion(),
      ]);

      applyThemeToDocument(settings.theme);

      let finalInstallations = installations;
      if (finalInstallations.length === 0) {
        finalInstallations = await api.detectInstallations();
      }

      const persistedTarget: DownloadTarget =
        settings.activeTarget &&
        (DOWNLOAD_TARGETS as string[]).includes(settings.activeTarget)
          ? settings.activeTarget
          : readStoredTarget();
      writeStoredTarget(persistedTarget);

      const activeInst = findInstallationForTarget(
        finalInstallations,
        persistedTarget
      );
      let addons: InstalledAddon[] = [];
      if (activeInst) {
        addons = await api.listAddons(activeInst.id);
      }

      set({
        settings: { ...settings, activeTarget: persistedTarget },
        activeTarget: persistedTarget,
        installations: finalInstallations,
        activeInstallationId: activeInst?.id ?? null,
        addons,
        notes,
        selectedNoteId: notes[0]?.id ?? null,
        dataDir,
        localBackupDir,
        gdriveStatus,
        appVersion,
        bootstrapped: true,
      });
    } catch (err) {
      get().pushToast(`Startup error: ${String(err)}`, "error");
      set({ bootstrapped: true });
    }
  },

  selectInstallation: async (installationId) => {
    set({
      activeInstallationId: installationId,
      selectedAddonId: null,
      lastCheckSummary: null,
    });
    if (!isTauriRuntime()) return;
    try {
      const addons = await api.listAddons(installationId);
      set({ addons });
    } catch (err) {
      get().pushToast(`Failed to load addons: ${String(err)}`, "error");
    }
  },

  detectInstallations: async () => {
    if (!isTauriRuntime()) return;
    try {
      const installations = await api.detectInstallations();
      const activeTarget = get().activeTarget;
      const matching = findInstallationForTarget(installations, activeTarget);
      set({
        installations,
        activeInstallationId: matching?.id ?? null,
      });
      if (matching) {
        const addons = await api.scanInstallation(matching.id);
        set({ addons });
      } else {
        set({ addons: [] });
      }
      get().pushToast(
        installations.length > 0
          ? `Detected ${installations.length} WoW installation(s)`
          : "No standard WoW folders found — set each version's folder manually",
        "info"
      );
    } catch (err) {
      get().pushToast(`Detection failed: ${String(err)}`, "error");
    }
  },

  addInstallationByPath: async (path, label, flavor) => {
    if (!isTauriRuntime()) return;
    try {
      const added = await api.addInstallation(path, label, flavor);
      const installations = await api.listInstallations();
      const matching = findInstallationForTarget(
        installations,
        get().activeTarget
      );
      const addons = matching ? await api.listAddons(matching.id) : [];
      set({
        installations,
        activeInstallationId: matching?.id ?? null,
        addons,
      });
      get().pushToast(
        `Added ${added.length} WoW installation(s) and scanned disk`,
        "success"
      );
    } catch (err) {
      get().pushToast(`Could not add folder: ${String(err)}`, "error");
    }
  },

  removeInstallation: async (installationId) => {
    if (!isTauriRuntime()) return;
    try {
      await api.removeInstallation(installationId);
      const installations = await api.listInstallations();
      const matching = findInstallationForTarget(
        installations,
        get().activeTarget
      );
      const addons = matching ? await api.listAddons(matching.id) : [];
      set({
        installations,
        activeInstallationId: matching?.id ?? null,
        addons,
        selectedAddonId: null,
      });
      get().pushToast("Cleared download target folder from Wrangler", "info");
    } catch (err) {
      get().pushToast(`Failed to remove installation: ${String(err)}`, "error");
    }
  },

  scanActiveInstallation: async () => {
    const activeInst = findInstallationForTarget(
      get().installations,
      get().activeTarget
    );
    if (!activeInst || !isTauriRuntime()) return;
    set({ scanning: true });
    try {
      const addons = await api.scanInstallation(activeInst.id);
      set({ addons, scanning: false });
      get().pushToast(
        `Scanned ${DOWNLOAD_TARGET_META[get().activeTarget].label}: ${addons.length} addon(s) found (no network calls)`,
        "success"
      );
    } catch (err) {
      set({ scanning: false });
      get().pushToast(`Scan failed: ${String(err)}`, "error");
    }
  },

  updateAddonFlags: async (addonId, patch) => {
    if (!isTauriRuntime()) return;
    try {
      const updated = await api.updateAddonFlags(addonId, patch);
      set((s) => ({
        addons: s.addons.map((a) => (a.id === addonId ? updated : a)),
      }));
    } catch (err) {
      get().pushToast(
        `Could not update addon settings: ${String(err)}`,
        "error"
      );
    }
  },

  uninstallAddon: async (addonId) => {
    if (!isTauriRuntime()) return;
    try {
      await api.uninstallAddon(addonId);
      set((s) => ({
        addons: s.addons.filter((a) => a.id !== addonId),
        selectedAddonId:
          s.selectedAddonId === addonId ? null : s.selectedAddonId,
      }));
      get().pushToast("Addon removed (SavedVariables in WTF untouched)", "info");
    } catch (err) {
      get().pushToast(`Uninstall blocked: ${String(err)}`, "error");
    }
  },

  checkUpdatesForActive: async () => {
    const activeInst = findInstallationForTarget(
      get().installations,
      get().activeTarget
    );
    if (!activeInst || !isTauriRuntime()) return;
    set({ checkingUpdates: true });
    try {
      const summary = await api.checkUpdates(activeInst.id);
      const installations = await api.listInstallations();
      set({
        addons: summary.addons,
        installations,
        lastCheckSummary: summary,
        checkingUpdates: false,
      });
      const targetLabel = DOWNLOAD_TARGET_META[get().activeTarget].label;
      const msg =
        summary.updatesAvailable > 0
          ? `${targetLabel}: ${summary.updatesAvailable} update(s) ready across ${summary.totalChecked} checked addon(s)`
          : `${targetLabel}: All ${summary.totalChecked} tracked addon(s) are up to date`;
      get().pushToast(msg, summary.updatesAvailable > 0 ? "info" : "success");
    } catch (err) {
      set({ checkingUpdates: false });
      get().pushToast(`Update check failed: ${String(err)}`, "error");
    }
  },

  updateSingleAddon: async (addonId) => {
    if (!isTauriRuntime()) return;
    set((s) => ({
      updatingAddonIds: { ...s.updatingAddonIds, [addonId]: true },
    }));
    try {
      const updated = await api.updateAddon(addonId);
      set((s) => {
        const nextMap = { ...s.updatingAddonIds };
        delete nextMap[addonId];
        return {
          addons: s.addons.map((a) => (a.id === addonId ? updated : a)),
          updatingAddonIds: nextMap,
        };
      });
      get().pushToast(
        `Updated ${updated.name} to ${updated.installedVersion ?? "latest"}`,
        "success"
      );
    } catch (err) {
      set((s) => {
        const nextMap = { ...s.updatingAddonIds };
        delete nextMap[addonId];
        return { updatingAddonIds: nextMap };
      });
      get().pushToast(`Update failed: ${String(err)}`, "error");
    }
  },

  updateAllAvailable: async () => {
    const activeInst = findInstallationForTarget(
      get().installations,
      get().activeTarget
    );
    if (!activeInst || !isTauriRuntime()) return;
    set({ updatingAll: true });
    try {
      const result = await api.updateAllAddons(activeInst.id);
      const addons = await api.listAddons(activeInst.id);
      set({ addons, updatingAll: false });
      if (result.errors.length > 0) {
        get().pushToast(
          `Updated ${result.updated.length} addon(s) with ${result.errors.length} error(s)`,
          "error"
        );
      } else {
        get().pushToast(
          `Updated ${result.updated.length} addon(s) cleanly`,
          "success"
        );
      }
    } catch (err) {
      set({ updatingAll: false });
      get().pushToast(`Batch update failed: ${String(err)}`, "error");
    }
  },

  runSearch: async (queryArg, providerArg) => {
    if (!isTauriRuntime()) return;
    const query = queryArg ?? get().searchQuery;
    const provider =
      providerArg !== undefined ? providerArg : get().searchProvider;
    const flavor: GameFlavor = DOWNLOAD_TARGET_META[get().activeTarget].flavor;

    set({
      searching: true,
      hasSearched: true,
      searchQuery: query,
      searchProvider: provider,
    });
    try {
      const res = await api.searchAddons(query, flavor, provider);
      set({
        searchResults: res.results,
        searchErrors: res.errors,
        searching: false,
      });
    } catch (err) {
      set({ searching: false });
      get().pushToast(`Search failed: ${String(err)}`, "error");
    }
  },

  installFromSearch: async (result) => {
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    if (!activeInst) {
      get().pushToast(
        `Set a download folder for ${DOWNLOAD_TARGET_META[target].label} before installing addons.`,
        "error"
      );
      return;
    }
    if (!isTauriRuntime()) return;
    const key = `${result.provider}:${result.externalId}`;
    set((s) => ({ installingKeys: { ...s.installingKeys, [key]: true } }));
    try {
      const installed = await api.installAddon(
        activeInst.id,
        result.provider,
        result.externalId
      );
      const addons = await api.listAddons(activeInst.id);
      set((s) => {
        const next = { ...s.installingKeys };
        delete next[key];
        return { addons, installingKeys: next };
      });
      get().pushToast(
        `Installed ${installed.name} into ${DOWNLOAD_TARGET_META[target].label}`,
        "success"
      );
    } catch (err) {
      set((s) => {
        const next = { ...s.installingKeys };
        delete next[key];
        return { installingKeys: next };
      });
      get().pushToast(`Install failed: ${String(err)}`, "error");
    }
  },

  installFromUrl: async (url) => {
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    if (!activeInst) {
      throw new Error(
        `Set a download folder for ${DOWNLOAD_TARGET_META[target].label} first.`
      );
    }
    if (!isTauriRuntime()) return;
    const installed = await api.installFromUrl(activeInst.id, url);
    const addons = await api.listAddons(activeInst.id);
    set({ addons });
    get().pushToast(
      `Installed ${installed.name} into ${DOWNLOAD_TARGET_META[target].label}`,
      "success"
    );
  },

  // ── Backups & Google Drive Sync ────────────────────────────────────────────

  refreshLocalBackups: async () => {
    if (!isTauriRuntime()) return;
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    set({ loadingLocalBackups: true });
    try {
      const [localBackups, localBackupDir, wtfSummary] = await Promise.all([
        api.listLocalBackups(target),
        api.getLocalBackupDir(),
        activeInst ? api.inspectTargetWtf(activeInst.id) : Promise.resolve(null),
      ]);
      set({
        localBackups,
        localBackupDir,
        wtfSummary,
        loadingLocalBackups: false,
      });
    } catch (err) {
      set({ loadingLocalBackups: false });
      get().pushToast(`Could not inspect local backups: ${String(err)}`, "error");
    }
  },

  createLocalBackup: async (scope, label) => {
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    if (!activeInst || !isTauriRuntime()) return;
    set({ creatingBackup: true });
    try {
      const created = await api.createLocalBackup(activeInst.id, scope, label);
      const localBackups = await api.listLocalBackups(target);
      set({ localBackups, creatingBackup: false });
      get().pushToast(
        `Saved local backup "${created.label}" (${created.fileCount ?? 0} files)`,
        "success"
      );
    } catch (err) {
      set({ creatingBackup: false });
      get().pushToast(`Backup failed: ${String(err)}`, "error");
    }
  },

  restoreLocalBackup: async (backupId) => {
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    if (!activeInst || !isTauriRuntime()) return;
    set({ restoringBackupId: backupId });
    try {
      const result = await api.restoreLocalBackup(activeInst.id, backupId);
      const localBackups = await api.listLocalBackups(target);
      set({ localBackups, restoringBackupId: null });
      get().pushToast(
        `Restored ${result.restoredFiles} file(s) to ${DOWNLOAD_TARGET_META[target].label} (safety snapshot saved)`,
        "success"
      );
    } catch (err) {
      set({ restoringBackupId: null });
      get().pushToast(`Restore failed: ${String(err)}`, "error");
    }
  },

  deleteLocalBackup: async (backupId) => {
    if (!isTauriRuntime()) return;
    try {
      await api.deleteLocalBackup(backupId);
      const localBackups = await api.listLocalBackups(get().activeTarget);
      set({ localBackups });
      get().pushToast("Deleted local backup", "info");
    } catch (err) {
      get().pushToast(`Delete failed: ${String(err)}`, "error");
    }
  },

  setCustomLocalBackupDir: async (path) => {
    const nextSettings: AppSettings = {
      ...get().settings,
      localBackupDir: path,
    };
    await get().saveSettings(nextSettings);
    if (isTauriRuntime()) {
      await get().refreshLocalBackups();
    }
  },

  saveGdriveConfig: async (clientId, clientSecret) => {
    if (!isTauriRuntime()) return;
    try {
      const gdriveStatus = await api.saveGdriveConfig(clientId, clientSecret);
      set({ gdriveStatus });
      get().pushToast("Saved Google Drive OAuth credentials locally", "success");
    } catch (err) {
      get().pushToast(`Could not save credentials: ${String(err)}`, "error");
    }
  },

  connectGoogleDrive: async () => {
    if (!isTauriRuntime()) return;
    set({ connectingDrive: true });
    try {
      const gdriveStatus = await api.connectGoogleDrive();
      set({ gdriveStatus, connectingDrive: false });
      get().pushToast(
        `Connected Google Drive${gdriveStatus.email ? ` (${gdriveStatus.email})` : ""}`,
        "success"
      );
    } catch (err) {
      set({ connectingDrive: false });
      get().pushToast(`Google Drive sign-in failed: ${String(err)}`, "error");
    }
  },

  disconnectGoogleDrive: async () => {
    if (!isTauriRuntime()) return;
    try {
      const gdriveStatus = await api.disconnectGoogleDrive();
      set({
        gdriveStatus,
        gdriveBackups: [],
        gdriveFetchedOnce: false,
      });
      get().pushToast("Disconnected Google Drive and cleared local tokens", "info");
    } catch (err) {
      get().pushToast(`Disconnect failed: ${String(err)}`, "error");
    }
  },

  refreshGdriveBackups: async () => {
    if (!isTauriRuntime()) return;
    set({ syncingDrive: true });
    try {
      const gdriveBackups = await api.listGdriveBackups(get().activeTarget);
      set({
        gdriveBackups,
        gdriveFetchedOnce: true,
        syncingDrive: false,
      });
    } catch (err) {
      set({ syncingDrive: false });
      get().pushToast(`Could not list Google Drive backups: ${String(err)}`, "error");
    }
  },

  uploadGdriveBackup: async (scope, label) => {
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    if (!activeInst || !isTauriRuntime()) return;
    set({ syncingDrive: true });
    try {
      const uploaded = await api.uploadGdriveBackup(activeInst.id, scope, label);
      const gdriveBackups = await api.listGdriveBackups(target);
      set({
        gdriveBackups,
        gdriveFetchedOnce: true,
        syncingDrive: false,
      });
      get().pushToast(
        `Uploaded "${uploaded.label}" to Google Drive (${DOWNLOAD_TARGET_META[target].label})`,
        "success"
      );
    } catch (err) {
      set({ syncingDrive: false });
      get().pushToast(`Google Drive upload failed: ${String(err)}`, "error");
    }
  },

  restoreGdriveBackup: async (fileId) => {
    const target = get().activeTarget;
    const activeInst = findInstallationForTarget(get().installations, target);
    if (!activeInst || !isTauriRuntime()) return;
    set({ restoringBackupId: fileId });
    try {
      const result = await api.restoreGdriveBackup(activeInst.id, fileId);
      const localBackups = await api.listLocalBackups(target);
      set({ localBackups, restoringBackupId: null });
      get().pushToast(
        `Restored ${result.restoredFiles} file(s) from Google Drive (local safety snapshot saved)`,
        "success"
      );
    } catch (err) {
      set({ restoringBackupId: null });
      get().pushToast(`Cloud restore failed: ${String(err)}`, "error");
    }
  },

  deleteGdriveBackup: async (fileId) => {
    if (!isTauriRuntime()) return;
    set({ syncingDrive: true });
    try {
      await api.deleteGdriveBackup(fileId);
      const gdriveBackups = await api.listGdriveBackups(get().activeTarget);
      set({ gdriveBackups, syncingDrive: false });
      get().pushToast("Deleted backup from Google Drive", "info");
    } catch (err) {
      set({ syncingDrive: false });
      get().pushToast(`Cloud delete failed: ${String(err)}`, "error");
    }
  },

  // ── Notes & Settings ───────────────────────────────────────────────────────

  refreshNotes: async () => {
    if (!isTauriRuntime()) return;
    const notes = await api.listNotes();
    set({ notes });
  },

  saveNote: async (req) => {
    if (!isTauriRuntime()) return null;
    try {
      const saved = await api.saveNote(req);
      const notes = await api.listNotes();
      const activeInst = findInstallationForTarget(
        get().installations,
        get().activeTarget
      );
      const addons = activeInst
        ? await api.listAddons(activeInst.id)
        : get().addons;
      set({ notes, addons, selectedNoteId: saved.id });
      get().pushToast("Note saved", "success");
      return saved;
    } catch (err) {
      get().pushToast(`Could not save note: ${String(err)}`, "error");
      return null;
    }
  },

  deleteNote: async (noteId) => {
    if (!isTauriRuntime()) return;
    try {
      await api.deleteNote(noteId);
      const notes = await api.listNotes();
      const activeInst = findInstallationForTarget(
        get().installations,
        get().activeTarget
      );
      const addons = activeInst
        ? await api.listAddons(activeInst.id)
        : get().addons;
      set((s) => ({
        notes,
        addons,
        selectedNoteId:
          s.selectedNoteId === noteId ? (notes[0]?.id ?? null) : s.selectedNoteId,
      }));
      get().pushToast("Note deleted", "info");
    } catch (err) {
      get().pushToast(`Could not delete note: ${String(err)}`, "error");
    }
  },

  checkForAppUpdate: async () => {
    if (!isTauriRuntime()) return;
    set({ checkingAppUpdate: true });
    try {
      const info = await api.checkAppUpdate();
      set({
        appUpdateInfo: info,
        appVersion: info.currentVersion,
        checkingAppUpdate: false,
      });
      if (info.updateAvailable) {
        get().pushToast(
          `Wrangler v${info.latestVersion} is available on GitHub`,
          "info"
        );
      } else {
        get().pushToast(
          `Wrangler v${info.currentVersion} is up to date`,
          "success"
        );
      }
    } catch (err) {
      set({ checkingAppUpdate: false });
      get().pushToast(`Could not check for Wrangler updates: ${String(err)}`, "error");
    }
  },

  installAppUpdate: async () => {
    const update = get().appUpdateInfo;
    if (!update || !update.updateAvailable || !isTauriRuntime()) return;
    set({
      installingAppUpdate: true,
      appUpdateProgress: {
        stage: "downloading",
        downloadedBytes: 0,
        totalBytes: update.assetSizeBytes,
        message: `Starting download of Wrangler v${update.latestVersion}...`,
      },
    });

    let unlisten: (() => void) | null = null;
    try {
      unlisten = await api.onAppUpdateProgress((progress) => {
        set({ appUpdateProgress: progress });
      });
      const result = await api.installAppUpdate(update);
      set({
        installingAppUpdate: false,
        appUpdateProgress: {
          stage: "completed",
          downloadedBytes: update.assetSizeBytes ?? 0,
          totalBytes: update.assetSizeBytes,
          message: result.launchedInstaller
            ? `Installer launched${result.checksumVerified ? " (SHA-256 verified)" : ""} — closing Wrangler to finish update...`
            : `Downloaded installer to ${result.installerPath}`,
        },
      });
      get().pushToast(
        result.launchedInstaller
          ? `Launching Wrangler v${result.version} installer...`
          : `Downloaded Wrangler v${result.version} installer`,
        "success"
      );
    } catch (err) {
      set({ installingAppUpdate: false, appUpdateProgress: null });
      get().pushToast(`App update failed: ${String(err)}`, "error");
    } finally {
      if (unlisten) unlisten();
    }
  },

  runMirrorPlan: async (sourceTarget, destTarget) => {
    if (sourceTarget === destTarget) {
      get().pushToast("Choose two different WoW versions to mirror between.", "error");
      return;
    }
    const sourceInst = findInstallationForTarget(get().installations, sourceTarget);
    const destInst = findInstallationForTarget(get().installations, destTarget);
    if (!sourceInst || !destInst) {
      get().pushToast(
        `Configure both ${DOWNLOAD_TARGET_META[sourceTarget].label} and ${DOWNLOAD_TARGET_META[destTarget].label} folders first.`,
        "error"
      );
      return;
    }
    if (!isTauriRuntime()) return;

    set({ planningMirror: true, lastMirrorResult: null });
    try {
      const plan = await api.planMirror(sourceInst.id, destInst.id);
      set({ mirrorPlan: plan, planningMirror: false });
      get().pushToast(
        `${plan.availableCount} addon(s) from ${DOWNLOAD_TARGET_META[sourceTarget].label} are available for ${DOWNLOAD_TARGET_META[destTarget].label}`,
        "info"
      );
    } catch (err) {
      set({ planningMirror: false });
      get().pushToast(`Compatibility check failed: ${String(err)}`, "error");
    }
  },

  runExecuteMirror: async (items, copySettings) => {
    const plan = get().mirrorPlan;
    if (!plan || items.length === 0 || !isTauriRuntime()) return;

    set({
      executingMirror: true,
      mirrorProgress: {
        current: 0,
        total: items.length,
        addonName: items[0].name,
        stage: "starting",
      },
      lastMirrorResult: null,
    });

    let unlisten: (() => void) | null = null;
    try {
      unlisten = await api.onMirrorProgress((progress) => {
        set({ mirrorProgress: progress });
      });

      const result = await api.executeMirror({
        sourceInstallationId: plan.sourceInstallationId,
        destInstallationId: plan.destInstallationId,
        items,
        copySettings,
      });

      // Refresh destination plan & active addons list if destination is active
      const activeInst = findInstallationForTarget(
        get().installations,
        get().activeTarget
      );
      const addons = activeInst
        ? await api.listAddons(activeInst.id)
        : get().addons;

      set({
        executingMirror: false,
        mirrorProgress: null,
        lastMirrorResult: result,
        addons,
      });

      const totalMirrored = result.installedCount + result.copiedLocalCount;
      const settingsMsg =
        result.copiedSettingsFiles > 0
          ? ` and copied ${result.copiedSettingsFiles} SavedVariables file(s)`
          : "";
      get().pushToast(
        `Mirrored ${totalMirrored} addon(s) to ${DOWNLOAD_TARGET_META[plan.destTarget].label}${settingsMsg}`,
        result.errors.length > 0 ? "error" : "success"
      );
    } catch (err) {
      set({ executingMirror: false, mirrorProgress: null });
      get().pushToast(`Mirror failed: ${String(err)}`, "error");
    } finally {
      if (unlisten) unlisten();
    }
  },

  clearMirrorPlan: () =>
    set({ mirrorPlan: null, mirrorProgress: null, lastMirrorResult: null }),

  saveSettings: async (next) => {
    applyThemeToDocument(next.theme);
    writeStoredTarget(next.activeTarget);
    set({ settings: next, activeTarget: next.activeTarget });
    if (!isTauriRuntime()) return;
    try {
      const saved = await api.saveSettings(next);
      set({ settings: saved, activeTarget: saved.activeTarget });
      get().pushToast("Settings saved", "success");
    } catch (err) {
      get().pushToast(`Could not save settings: ${String(err)}`, "error");
    }
  },
}));
