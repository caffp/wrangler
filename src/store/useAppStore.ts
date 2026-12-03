import { create } from "zustand";
import { api, isTauriRuntime } from "../lib/api";
import type {
  AddonFlagsPatch,
  AppSettings,
  GameFlavor,
  InstalledAddon,
  Note,
  ProviderError,
  ProviderKind,
  SaveNoteRequest,
  SearchResult,
  UpdateCheckSummary,
  WowInstallation,
} from "../lib/types";

export type NavView = "addons" | "discover" | "notes" | "settings";

export interface Toast {
  id: string;
  message: string;
  kind: "info" | "success" | "error";
}

interface AppStore {
  activeView: NavView;
  bootstrapped: boolean;
  dataDir: string;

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

  // Notes state
  notes: Note[];
  selectedNoteId: string | null;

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

  // Local-only startup & disk actions (NEVER triggers network update checks)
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

  // Explicitly user-initiated network actions
  checkUpdatesForActive: () => Promise<void>;
  updateSingleAddon: (addonId: string) => Promise<void>;
  updateAllAvailable: () => Promise<void>;
  runSearch: (query?: string, provider?: ProviderKind | null) => Promise<void>;
  installFromSearch: (result: SearchResult) => Promise<void>;
  installFromUrl: (url: string) => Promise<void>;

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

  notes: [],
  selectedNoteId: null,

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

  bootstrap: async () => {
    if (!isTauriRuntime()) {
      applyThemeToDocument("dark");
      set({ bootstrapped: true });
      return;
    }

    try {
      // Strictly local SQLite + local disk read. ZERO network requests on startup.
      const [settings, installations, notes, dataDir] = await Promise.all([
        api.getSettings(),
        api.listInstallations(),
        api.listNotes(),
        api.getDataDir(),
      ]);

      applyThemeToDocument(settings.theme);

      let finalInstallations = installations;
      if (finalInstallations.length === 0) {
        finalInstallations = await api.detectInstallations();
      }

      const activeId = finalInstallations[0]?.id ?? null;
      let addons: InstalledAddon[] = [];
      if (activeId) {
        addons = await api.listAddons(activeId);
      }

      set({
        settings,
        installations: finalInstallations,
        activeInstallationId: activeId,
        addons,
        notes,
        selectedNoteId: notes[0]?.id ?? null,
        dataDir,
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
      const activeId =
        get().activeInstallationId ?? installations[0]?.id ?? null;
      set({ installations, activeInstallationId: activeId });
      if (activeId) {
        const addons = await api.scanInstallation(activeId);
        set({ addons });
      }
      get().pushToast(
        installations.length > 0
          ? `Found ${installations.length} WoW installation(s)`
          : "No standard WoW folders found — use Add Folder to select manually",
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
      const nextActive = added[0]?.id ?? get().activeInstallationId;
      const addons = nextActive ? await api.listAddons(nextActive) : [];
      set({
        installations,
        activeInstallationId: nextActive,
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
      const nextActive =
        get().activeInstallationId === installationId
          ? (installations[0]?.id ?? null)
          : get().activeInstallationId;
      const addons = nextActive ? await api.listAddons(nextActive) : [];
      set({
        installations,
        activeInstallationId: nextActive,
        addons,
        selectedAddonId: null,
      });
      get().pushToast("Removed installation from Wrangler", "info");
    } catch (err) {
      get().pushToast(`Failed to remove installation: ${String(err)}`, "error");
    }
  },

  scanActiveInstallation: async () => {
    const activeId = get().activeInstallationId;
    if (!activeId || !isTauriRuntime()) return;
    set({ scanning: true });
    try {
      const addons = await api.scanInstallation(activeId);
      set({ addons, scanning: false });
      get().pushToast(
        `Scanned disk: ${addons.length} addon(s) found (no network calls)`,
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
      get().pushToast(`Could not update addon settings: ${String(err)}`, "error");
    }
  },

  uninstallAddon: async (addonId) => {
    if (!isTauriRuntime()) return;
    try {
      await api.uninstallAddon(addonId);
      set((s) => ({
        addons: s.addons.filter((a) => a.id !== addonId),
        selectedAddonId: s.selectedAddonId === addonId ? null : s.selectedAddonId,
      }));
      get().pushToast("Addon removed (SavedVariables in WTF untouched)", "info");
    } catch (err) {
      get().pushToast(`Uninstall blocked: ${String(err)}`, "error");
    }
  },

  checkUpdatesForActive: async () => {
    const activeId = get().activeInstallationId;
    if (!activeId || !isTauriRuntime()) return;
    set({ checkingUpdates: true });
    try {
      const summary = await api.checkUpdates(activeId);
      const installations = await api.listInstallations();
      set({
        addons: summary.addons,
        installations,
        lastCheckSummary: summary,
        checkingUpdates: false,
      });
      const msg =
        summary.updatesAvailable > 0
          ? `${summary.updatesAvailable} update(s) ready across ${summary.totalChecked} checked addon(s)`
          : `All ${summary.totalChecked} tracked addon(s) are up to date`;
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
    const activeId = get().activeInstallationId;
    if (!activeId || !isTauriRuntime()) return;
    set({ updatingAll: true });
    try {
      const result = await api.updateAllAddons(activeId);
      const addons = await api.listAddons(activeId);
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
    const provider = providerArg !== undefined ? providerArg : get().searchProvider;
    const activeInst = get().installations.find(
      (i) => i.id === get().activeInstallationId
    );
    const flavor: GameFlavor = activeInst?.flavor ?? "retail";

    set({ searching: true, hasSearched: true, searchQuery: query, searchProvider: provider });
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
    const activeId = get().activeInstallationId;
    if (!activeId) {
      get().pushToast("Add a WoW installation first before installing addons.", "error");
      return;
    }
    if (!isTauriRuntime()) return;
    const key = `${result.provider}:${result.externalId}`;
    set((s) => ({ installingKeys: { ...s.installingKeys, [key]: true } }));
    try {
      const installed = await api.installAddon(
        activeId,
        result.provider,
        result.externalId
      );
      const addons = await api.listAddons(activeId);
      set((s) => {
        const next = { ...s.installingKeys };
        delete next[key];
        return { addons, installingKeys: next };
      });
      get().pushToast(`Installed ${installed.name}`, "success");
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
    const activeId = get().activeInstallationId;
    if (!activeId) {
      get().pushToast("Add a WoW installation first before installing addons.", "error");
      return;
    }
    if (!isTauriRuntime()) return;
    const installed = await api.installFromUrl(activeId, url);
    const addons = await api.listAddons(activeId);
    set({ addons });
    get().pushToast(`Installed ${installed.name} from URL`, "success");
  },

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
      const activeId = get().activeInstallationId;
      const addons = activeId ? await api.listAddons(activeId) : get().addons;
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
      const activeId = get().activeInstallationId;
      const addons = activeId ? await api.listAddons(activeId) : get().addons;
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

  saveSettings: async (next) => {
    applyThemeToDocument(next.theme);
    set({ settings: next });
    if (!isTauriRuntime()) return;
    try {
      const saved = await api.saveSettings(next);
      set({ settings: saved });
      get().pushToast("Settings saved", "success");
    } catch (err) {
      get().pushToast(`Could not save settings: ${String(err)}`, "error");
    }
  },
}));
