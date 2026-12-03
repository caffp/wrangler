import { useMemo, useState } from "react";
import {
  CheckCircle2,
  Download,
  FileText,
  FolderPlus,
  FolderSearch,
  HardDrive,
  Loader2,
  RefreshCw,
  Search,
  Shield,
} from "lucide-react";
import { TargetSelector } from "../components/TargetSelector";
import { api } from "../lib/api";
import { formatRelativeTime } from "../lib/markdown";
import {
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  PROVIDER_LABELS,
  STATUS_LABELS,
  type AddonStatus,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

type StatusFilter = "all" | "updates" | "local_dev" | "ignored" | "unmatched";

export function MyAddonsView() {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const addons = useAppStore((s) => s.addons);
  const selectedAddonId = useAppStore((s) => s.selectedAddonId);
  const scanning = useAppStore((s) => s.scanning);
  const checkingUpdates = useAppStore((s) => s.checkingUpdates);
  const lastCheckSummary = useAppStore((s) => s.lastCheckSummary);
  const updatingAddonIds = useAppStore((s) => s.updatingAddonIds);
  const updatingAll = useAppStore((s) => s.updatingAll);

  const detectInstallations = useAppStore((s) => s.detectInstallations);
  const setDownloadTargetFolder = useAppStore((s) => s.setDownloadTargetFolder);
  const scanActiveInstallation = useAppStore((s) => s.scanActiveInstallation);
  const checkUpdatesForActive = useAppStore((s) => s.checkUpdatesForActive);
  const updateSingleAddon = useAppStore((s) => s.updateSingleAddon);
  const updateAllAvailable = useAppStore((s) => s.updateAllAvailable);
  const setSelectedAddonId = useAppStore((s) => s.setSelectedAddonId);

  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<StatusFilter>("all");

  const targetMeta = DOWNLOAD_TARGET_META[activeTarget];
  const activeInstallation = findInstallationForTarget(installations, activeTarget);

  const updateCount = useMemo(
    () =>
      addons.filter(
        (a) => a.status === "update_available" && !a.isIgnored && !a.isLocalDev
      ).length,
    [addons]
  );

  const filteredAddons = useMemo(() => {
    const q = query.trim().toLowerCase();
    return addons.filter((a) => {
      if (filter === "updates" && a.status !== "update_available") return false;
      if (filter === "local_dev" && !a.isLocalDev) return false;
      if (filter === "ignored" && !a.isIgnored) return false;
      if (filter === "unmatched" && a.status !== "unmatched") return false;
      if (!q) return true;
      return (
        a.name.toLowerCase().includes(q) ||
        a.primaryFolder.toLowerCase().includes(q) ||
        (a.author ?? "").toLowerCase().includes(q) ||
        PROVIDER_LABELS[a.provider].toLowerCase().includes(q)
      );
    });
  }, [addons, filter, query]);

  async function handleBrowseForTarget() {
    const chosen = await api.pickFolder(
      `Select ${targetMeta.label} Folder (or World of Warcraft root)`
    );
    if (chosen) {
      await setDownloadTargetFolder(activeTarget, chosen);
    }
  }

  return (
    <>
      <header className="view-header">
        <div className="view-heading">
          <h1>My Addons</h1>
          <div className="view-subtitle">
            {activeInstallation ? (
              <>
                <strong>{targetMeta.label}</strong> • {addons.length} addon
                {addons.length === 1 ? "" : "s"} • Last update check:{" "}
                <strong>{formatRelativeTime(activeInstallation.lastCheckedAt)}</strong>
              </>
            ) : (
              <>
                <strong>{targetMeta.label}</strong> — Download folder not configured yet.
              </>
            )}
          </div>
        </div>

        <div className="header-actions">
          <TargetSelector id="my-addons-target-select" label="WoW Version" />

          <button
            id="btn-scan-disk"
            type="button"
            className="btn"
            disabled={!activeInstallation || scanning}
            onClick={scanActiveInstallation}
            title="Scan local Interface/AddOns folder without making network requests"
          >
            {scanning ? (
              <Loader2 size={14} className="spin" />
            ) : (
              <HardDrive size={14} />
            )}
            Scan Disk
          </button>

          <button
            id="btn-check-updates"
            type="button"
            className="btn btn-primary"
            disabled={!activeInstallation || checkingUpdates}
            onClick={checkUpdatesForActive}
            title="Manually check enabled sources for updates"
          >
            {checkingUpdates ? (
              <Loader2 size={14} className="spin" />
            ) : (
              <RefreshCw size={14} />
            )}
            {checkingUpdates ? "Checking..." : "Check for Updates"}
          </button>

          {updateCount > 0 && (
            <button
              id="btn-update-all"
              type="button"
              className="btn btn-primary"
              disabled={updatingAll}
              onClick={updateAllAvailable}
            >
              {updatingAll ? (
                <Loader2 size={14} className="spin" />
              ) : (
                <Download size={14} />
              )}
              Update All ({updateCount})
            </button>
          )}
        </div>
      </header>

      {activeInstallation && (
        <div className="toolbar">
          <div className="search-box">
            <Search size={14} />
            <input
              id="filter-installed-addons"
              className="input"
              placeholder={`Filter ${targetMeta.label} addons, folder, author, or source...`}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>

          <div className="chip-group" role="group" aria-label="Status filters">
            {(
              [
                ["all", `All (${addons.length})`],
                ["updates", `Updates (${updateCount})`],
                [
                  "local_dev",
                  `Local / Dev (${addons.filter((a) => a.isLocalDev).length})`,
                ],
                ["ignored", `Ignored (${addons.filter((a) => a.isIgnored).length})`],
                [
                  "unmatched",
                  `Unmatched (${addons.filter((a) => a.status === "unmatched").length})`,
                ],
              ] as Array<[StatusFilter, string]>
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={`chip ${filter === key ? "active" : ""}`}
                onClick={() => setFilter(key)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="view-scroll">
        {lastCheckSummary && lastCheckSummary.errors.length > 0 && (
          <div className="banner banner-warn">
            <span>
              Checked {lastCheckSummary.totalChecked} addon(s) with{" "}
              {lastCheckSummary.errors.length} provider warning(s):{" "}
              {lastCheckSummary.errors
                .slice(0, 2)
                .map((e) => `${e.addonName ?? PROVIDER_LABELS[e.provider]} (${e.message})`)
                .join(" • ")}
            </span>
          </div>
        )}

        {!activeInstallation ? (
          <div className="surface-card empty-state">
            <div className="empty-state-icon">
              <FolderSearch size={24} />
            </div>
            <h2>No download folder configured for {targetMeta.label}</h2>
            <p>
              Select your <strong>{targetMeta.label}</strong> AddOns folder (typically{" "}
              <code>{targetMeta.folderName}\Interface\AddOns</code>), pick your World of
              Warcraft root folder, or auto-detect standard Windows paths.
            </p>
            <div style={{ display: "flex", gap: 10, marginTop: 6, flexWrap: "wrap", justifyContent: "center" }}>
              <button
                type="button"
                className="btn btn-primary"
                onClick={handleBrowseForTarget}
              >
                <FolderPlus size={15} />
                Set {targetMeta.label} Folder...
              </button>
              <button
                type="button"
                className="btn"
                onClick={detectInstallations}
              >
                <FolderSearch size={15} />
                Auto-Detect All 3 Versions
              </button>
            </div>
          </div>
        ) : filteredAddons.length === 0 ? (
          <div className="surface-card empty-state">
            <div className="empty-state-icon">
              <CheckCircle2 size={24} />
            </div>
            <h2>
              {addons.length === 0
                ? `No addons found in ${targetMeta.label}`
                : "No addons match your current filter"}
            </h2>
            <p>
              {addons.length === 0
                ? `Click Scan Disk to index existing folders in ${activeInstallation.addonsPath}, or switch to Discover to install addons for ${targetMeta.label}.`
                : "Try clearing the search query or switching back to the All filter."}
            </p>
            {addons.length === 0 && (
              <button
                type="button"
                className="btn btn-primary"
                onClick={scanActiveInstallation}
              >
                <HardDrive size={14} />
                Scan Disk Now
              </button>
            )}
          </div>
        ) : (
          <div className="surface-card">
            <table className="addon-table">
              <thead>
                <tr>
                  <th>Addon</th>
                  <th>Installed</th>
                  <th>Latest</th>
                  <th>Source</th>
                  <th>Status</th>
                  <th style={{ textAlign: "right" }}>Action</th>
                </tr>
              </thead>
              <tbody>
                {filteredAddons.map((addon) => {
                  const isUpdating = Boolean(updatingAddonIds[addon.id]);
                  return (
                    <tr
                      key={addon.id}
                      className={selectedAddonId === addon.id ? "selected" : ""}
                      onClick={() => setSelectedAddonId(addon.id)}
                    >
                      <td>
                        <div className="addon-name-cell">
                          <div className="addon-name-row">
                            <span>{addon.name}</span>
                            {addon.isLocalDev && (
                              <span
                                title="Local / Dev protected"
                                style={{
                                  color: "var(--status-dev-fg)",
                                  display: "inline-flex",
                                }}
                              >
                                <Shield size={13} />
                              </span>
                            )}
                            {addon.hasNote && (
                              <span className="note-indicator" title="Has addon note">
                                <FileText size={13} />
                              </span>
                            )}
                          </div>
                          <div className="addon-meta-line">
                            <span className="mono">{addon.primaryFolder}</span>
                            {addon.ownedFolders.length > 1 && (
                              <span>+{addon.ownedFolders.length - 1} modules</span>
                            )}
                            {addon.author && <span>• {addon.author}</span>}
                          </div>
                        </div>
                      </td>
                      <td className="mono">{addon.installedVersion ?? "—"}</td>
                      <td className="mono">{addon.latestVersion ?? "—"}</td>
                      <td>
                        <span className="source-tag">
                          {PROVIDER_LABELS[addon.provider]}
                        </span>
                      </td>
                      <td>
                        <StatusBadge status={addon.status} />
                      </td>
                      <td
                        style={{ textAlign: "right" }}
                        onClick={(e) => e.stopPropagation()}
                      >
                        {addon.status === "update_available" &&
                        !addon.isIgnored &&
                        !addon.isLocalDev ? (
                          <button
                            type="button"
                            className="btn btn-primary btn-sm"
                            disabled={isUpdating || updatingAll}
                            onClick={() => updateSingleAddon(addon.id)}
                          >
                            {isUpdating ? (
                              <Loader2 size={13} className="spin" />
                            ) : (
                              <Download size={13} />
                            )}
                            {isUpdating ? "Updating" : "Update"}
                          </button>
                        ) : (
                          <button
                            type="button"
                            className="btn btn-ghost btn-sm"
                            onClick={() => setSelectedAddonId(addon.id)}
                          >
                            Details
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </>
  );
}

function StatusBadge({ status }: { status: AddonStatus }) {
  return (
    <span className={`status-pill status-${status}`}>
      {STATUS_LABELS[status]}
    </span>
  );
}
