export type DownloadTarget = "wow_retail" | "wow_classic" | "wow_forever";

export type GameFlavor =
  | "retail"
  | "classic"
  | "classic_era"
  | "classic_titan"
  | "ptr"
  | "xptr"
  | "beta"
  | "classic_ptr";

export type ProviderKind =
  | "wow_up_hub"
  | "wow_interface"
  | "tuk_ui"
  | "git_hub"
  | "wago"
  | "direct_url"
  | "local";

export type ReleaseChannel = "stable" | "beta" | "alpha";

export type AddonStatus =
  | "up_to_date"
  | "update_available"
  | "ignored"
  | "local_dev"
  | "unmatched"
  | "unknown"
  | "error";

export interface WowInstallation {
  id: string;
  label: string;
  rootPath: string;
  addonsPath: string;
  flavor: GameFlavor;
  lastCheckedAt: string | null;
  createdAt: string;
}

export interface TocMetadata {
  folderName: string;
  tocFile: string;
  title: string;
  rawTitle: string;
  version: string | null;
  author: string | null;
  notes: string | null;
  interfaceVersions: string[];
  dependencies: string[];
  optionalDeps: string[];
  partOf: string | null;
  wagoId: string | null;
  wowiId: string | null;
  tukuiId: string | null;
  githubRepo: string | null;
  curseId: string | null;
}

export interface InstalledAddon {
  id: string;
  installationId: string;
  name: string;
  primaryFolder: string;
  ownedFolders: string[];
  author: string | null;
  summary: string | null;
  installedVersion: string | null;
  latestVersion: string | null;
  latestDownloadUrl: string | null;
  latestChangelog: string | null;
  provider: ProviderKind;
  externalId: string | null;
  externalUrl: string | null;
  releaseChannel: ReleaseChannel;
  isIgnored: boolean;
  isLocalDev: boolean;
  status: AddonStatus;
  statusMessage: string | null;
  toc: TocMetadata | null;
  hasNote: boolean;
  updatedAt: string;
  lastCheckedAt: string | null;
}

export interface SearchResult {
  provider: ProviderKind;
  externalId: string;
  name: string;
  summary: string;
  author: string;
  downloadCount: number | null;
  thumbnailUrl: string | null;
  externalUrl: string | null;
  latestVersion: string | null;
  downloadUrl: string | null;
  changelog: string | null;
  gameFlavors: string[];
  updatedAt: string | null;
}

export interface ProviderError {
  provider: ProviderKind;
  addonName: string | null;
  message: string;
}

export interface SearchResponse {
  results: SearchResult[];
  errors: ProviderError[];
}

export interface UpdateCheckSummary {
  installationId: string;
  checkedAt: string;
  totalChecked: number;
  updatesAvailable: number;
  upToDate: number;
  skippedLocal: number;
  skippedIgnored: number;
  unmatched: number;
  errors: ProviderError[];
  addons: InstalledAddon[];
}

export interface BatchUpdateResult {
  updated: InstalledAddon[];
  errors: ProviderError[];
}

export interface Note {
  id: string;
  title: string;
  content: string;
  tags: string[];
  addonId: string | null;
  addonName: string | null;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface SaveNoteRequest {
  id: string | null;
  title: string;
  content: string;
  tags: string[];
  addonId: string | null;
  addonName: string | null;
  pinned: boolean;
}

export interface AppSettings {
  theme: "dark" | "light" | "system";
  enabledProviders: ProviderKind[];
  githubToken: string | null;
  wagoToken: string | null;
  defaultReleaseChannel: ReleaseChannel;
  activeTarget: DownloadTarget;
  localBackupDir: string | null;
}

export type BackupScope = "saved_variables_only" | "full_wtf";

export interface WtfSummary {
  exists: boolean;
  wtfPath: string;
  savedVariablesFiles: number;
  totalFiles: number;
  totalBytes: number;
}

export interface BackupRecord {
  id: string;
  filename: string;
  label: string;
  target: DownloadTarget;
  scope: BackupScope;
  source: "local" | "google_drive";
  sizeBytes: number;
  fileCount: number | null;
  createdAt: string;
  localPath: string | null;
}

export interface RestoreResult {
  restoredFiles: number;
  wtfPath: string;
  safetyBackupPath: string | null;
}

export interface GoogleDriveStatus {
  connected: boolean;
  hasClientId: boolean;
  clientId: string | null;
  hasClientSecret: boolean;
  email: string | null;
  folderName: string;
}

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseName: string;
  releaseNotes: string;
  releaseUrl: string;
  publishedAt: string | null;
  assetName: string | null;
  assetDownloadUrl: string | null;
  assetSizeBytes: number | null;
  checksumUrl: string | null;
  checkedAt: string;
}

export interface AppUpdateProgress {
  stage: string;
  downloadedBytes: number;
  totalBytes: number | null;
  message: string;
}

export interface AppUpdateInstallResult {
  version: string;
  installerPath: string;
  sha256: string;
  checksumVerified: boolean;
  launchedInstaller: boolean;
}

export type MirrorAvailability =
  | "available"
  | "already_installed"
  | "local_copyable"
  | "unavailable";

export interface MirrorPlanItem {
  sourceAddonId: string;
  name: string;
  primaryFolder: string;
  ownedFolders: string[];
  sourceProvider: ProviderKind;
  sourceVersion: string | null;
  availability: MirrorAvailability;
  reason: string | null;
  destInstalledVersion: string | null;
  resolvedProvider: ProviderKind | null;
  resolvedExternalId: string | null;
  resolvedVersion: string | null;
  resolvedDownloadUrl: string | null;
  resolvedExternalUrl: string | null;
  resolvedChangelog: string | null;
  releaseChannel: ReleaseChannel;
  isLocalDev: boolean;
  hasSavedVariables: boolean;
  savedVariablesFiles: string[];
}

export interface MirrorPlan {
  sourceTarget: DownloadTarget;
  destTarget: DownloadTarget;
  sourceInstallationId: string;
  destInstallationId: string;
  checkedAt: string;
  totalSourceAddons: number;
  availableCount: number;
  alreadyInstalledCount: number;
  localCopyableCount: number;
  unavailableCount: number;
  addonsWithSettingsCount: number;
  items: MirrorPlanItem[];
}

export interface ExecuteMirrorRequest {
  sourceInstallationId: string;
  destInstallationId: string;
  items: MirrorPlanItem[];
  copySettings: boolean;
}

export interface MirrorProgress {
  current: number;
  total: number;
  addonName: string;
  stage: string;
}

export interface MirrorExecutionResult {
  installedCount: number;
  copiedLocalCount: number;
  copiedSettingsFiles: number;
  safetyBackupPath: string | null;
  errors: ProviderError[];
}

export interface AddonFlagsPatch {
  isIgnored?: boolean;
  isLocalDev?: boolean;
  releaseChannel?: ReleaseChannel;
  provider?: ProviderKind;
  externalId?: string;
  externalUrl?: string;
}

export const DOWNLOAD_TARGETS: DownloadTarget[] = [
  "wow_retail",
  "wow_classic",
  "wow_forever",
];

export const DOWNLOAD_TARGET_META: Record<
  DownloadTarget,
  {
    label: string;
    flavor: GameFlavor;
    folderName: string;
    description: string;
  }
> = {
  wow_retail: {
    label: "WoW Retail",
    flavor: "retail",
    folderName: "_retail_",
    description: "Modern World of Warcraft (_retail_\\Interface\\AddOns)",
  },
  wow_classic: {
    label: "WoW Classic",
    flavor: "classic",
    folderName: "_classic_",
    description: "Classic Progression (_classic_\\Interface\\AddOns)",
  },
  wow_forever: {
    label: "WoW Forever",
    flavor: "classic_era",
    folderName: "_classic_era_",
    description: "Classic Era / Forever (_classic_era_\\Interface\\AddOns)",
  },
};

export function flavorToDownloadTarget(flavor: GameFlavor): DownloadTarget {
  switch (flavor) {
    case "classic":
    case "classic_ptr":
      return "wow_classic";
    case "classic_era":
    case "classic_titan":
      return "wow_forever";
    default:
      return "wow_retail";
  }
}

export function findInstallationForTarget(
  installations: WowInstallation[],
  target: DownloadTarget
): WowInstallation | null {
  const exactFlavor = DOWNLOAD_TARGET_META[target].flavor;
  return (
    installations.find((inst) => inst.flavor === exactFlavor) ??
    installations.find((inst) => flavorToDownloadTarget(inst.flavor) === target) ??
    null
  );
}

export const PROVIDER_LABELS: Record<ProviderKind, string> = {
  wow_up_hub: "WowUp Hub",
  wow_interface: "WoWInterface",
  tuk_ui: "TukUI / ElvUI",
  git_hub: "GitHub",
  wago: "Wago Addons",
  direct_url: "Direct URL",
  local: "Local / Dev",
};

export const FLAVOR_LABELS: Record<GameFlavor, string> = {
  retail: "WoW Retail",
  classic: "WoW Classic",
  classic_era: "WoW Forever",
  classic_titan: "WoW Forever (Anniversary)",
  ptr: "Retail PTR",
  xptr: "Retail XPTR",
  beta: "Retail Beta",
  classic_ptr: "Classic PTR",
};

export const STATUS_LABELS: Record<AddonStatus, string> = {
  up_to_date: "Up to Date",
  update_available: "Update Ready",
  ignored: "Ignored",
  local_dev: "Local / Dev",
  unmatched: "Unmatched",
  unknown: "Not Checked",
  error: "Check Error",
};
