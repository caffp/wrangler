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
import { api } from "../lib/api";
import { formatRelativeTime } from "../lib/markdown";
import {
  FLAVOR_LABELS,
  PROVIDER_LABELS,
  STATUS_LABELS,
  type AddonStatus,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

type StatusFilter = "all" | "updates" | "local_dev" | "ignored" | "unmatched";

export function MyAddonsView() {
  const installations = useAppStore((s) => s.installations);
  const activeInstallationId = useAppStore((s) => s.activeInstallationId);
  const addons = useAppStore((s) => s.addons);
  const selectedAddonId = useAppStore((s) => s.selectedAddonId);
  const scanning = useAppStore((s) => s.scanning);
  const checkingUpdates = useAppStore((s) => s.checkingUpdates);
  const lastCheckSummary = useAppStore((s) => s.lastCheckSummary);
  const updatingAddonIds = useAppStore((s) => s.updatingAddonIds);
  const updatingAll = useAppStore((s) => s.updatingAll);

  const selectInstallation = useAppStore((s) => s.selectInstallation);
  const detectInstallations = useAppStore((s) => s.detectInstallations);
  const addInstallationByPath = useAppStore((s) => s.addInstallationByPath);
  const scanActiveInstallation = useAppStore((s) => s.scanActiveInstallation);
  const checkUpdatesForActive = useAppStore((s) => s.checkUpdatesForActive);
  const updateSingleAddon = useAppStore((s) => s.updateSingleAddon);
  const updateAllAvailable = useAppStore((s) => s.updateAllAvailable);
  const setSelectedAddonId = useAppStore((s) => s.setSelectedAddonId);

  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<StatusFilter>("all");

  const activeInstallation = installations.find(
    (i) => i.id === activeInstallationId
  );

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

  async function handleBrowseFolder() {
    const chosen = await api.pickFolder("Select World of Warcraft or AddOns Folder");
    if (chosen) {
      await addInstallationByPath(chosen);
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
                {FLAVOR_LABELS[activeInstallation.flavor]} • {addons.length} addon
                {addons.length === 1 ? "" : "s"} • Last update check:{" "}
                <strong>{formatRelativeTime(activeInstallation.lastCheckedAt)}</strong>
              </>
            ) : (
              "Point Wrangler at your World of Warcraft folder to begin."
            )}
          </div>
        </div>

        <div className="header-actions">
          {installations.length > 0 && (
            <select
              id="installation-switcher"
              className="select"
              aria-label="Active WoW installation"
              value={activeInstallationId ?? ""}
              onChange={(e) => selectInstallation(e.target.value)}
            >
              {installations.map((inst) => (
                <option key={inst.id} value={inst.id}>
                  {inst.label} ({FLAVOR_LABELS[inst.flavor]})
                </option>
              ))}
            </select>
          )}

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
              placeholder="Filter installed addons, folder, author, or source..."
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
            <h2>No World of Warcraft installation added yet</h2>
            <p>
              Auto-detect standard Windows install locations or browse directly to your
              World of Warcraft folder (or any <code>_retail_</code> / <code>_classic_</code>{" "}
              subfolder).
            </p>
            <div style={{ display: "flex", gap: 10, marginTop: 6 }}>
              <button
                type="button"
                className="btn btn-primary"
                onClick={detectInstallations}
              >
                <FolderSearch size={15} />
                Auto-Detect WoW
              </button>
              <button type="button" className="btn" onClick={handleBrowseFolder}>
                <FolderPlus size={15} />
                Browse Folder...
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
                ? "No addons found in this installation"
                : "No addons match your current filter"}
            </h2>
            <p>
              {addons.length === 0
                ? "Click Scan Disk to index existing folders in Interface\\AddOns, or switch to Discover to install addons."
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
