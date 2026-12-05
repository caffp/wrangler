import { useEffect, useMemo, useState } from "react";
import {
  ArrowLeftRight,
  ArrowRight,
  CheckCircle2,
  Download,
  FolderPlus,
  Loader2,
  Package,
  SearchCheck,
  ShieldCheck,
  SlidersHorizontal,
} from "lucide-react";
import { api } from "../lib/api";
import {
  DOWNLOAD_TARGETS,
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  PROVIDER_LABELS,
  type DownloadTarget,
  type MirrorAvailability,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

type MirrorFilter = "all" | MirrorAvailability;

function pickDefaultDest(source: DownloadTarget): DownloadTarget {
  if (source === "wow_retail") return "wow_forever";
  if (source === "wow_forever") return "wow_retail";
  return "wow_forever";
}

export function MirrorView() {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const mirrorPlan = useAppStore((s) => s.mirrorPlan);
  const planningMirror = useAppStore((s) => s.planningMirror);
  const executingMirror = useAppStore((s) => s.executingMirror);
  const mirrorProgress = useAppStore((s) => s.mirrorProgress);
  const lastMirrorResult = useAppStore((s) => s.lastMirrorResult);

  const setDownloadTargetFolder = useAppStore((s) => s.setDownloadTargetFolder);
  const setActiveTarget = useAppStore((s) => s.setActiveTarget);
  const setActiveView = useAppStore((s) => s.setActiveView);
  const runMirrorPlan = useAppStore((s) => s.runMirrorPlan);
  const runExecuteMirror = useAppStore((s) => s.runExecuteMirror);
  const clearMirrorPlan = useAppStore((s) => s.clearMirrorPlan);

  const [sourceTarget, setSourceTarget] = useState<DownloadTarget>(activeTarget);
  const [destTarget, setDestTarget] = useState<DownloadTarget>(() =>
    pickDefaultDest(activeTarget)
  );
  const [filter, setFilter] = useState<MirrorFilter>("all");
  const [selectedIds, setSelectedIds] = useState<Record<string, boolean>>({});
  const [copySettings, setCopySettings] = useState(true);

  const sourceMeta = DOWNLOAD_TARGET_META[sourceTarget];
  const destMeta = DOWNLOAD_TARGET_META[destTarget];
  const sourceInst = findInstallationForTarget(installations, sourceTarget);
  const destInst = findInstallationForTarget(installations, destTarget);

  // When a new mirror plan arrives, pre-select all Available remote addons
  useEffect(() => {
    if (!mirrorPlan) {
      setSelectedIds({});
      return;
    }
    const next: Record<string, boolean> = {};
    for (const item of mirrorPlan.items) {
      if (item.availability === "available") {
        next[item.sourceAddonId] = true;
      }
    }
    setSelectedIds(next);
    setFilter("all");
  }, [mirrorPlan?.checkedAt]);

  function handleChangeSource(next: DownloadTarget) {
    setSourceTarget(next);
    if (next === destTarget) {
      setDestTarget(pickDefaultDest(next));
    }
    clearMirrorPlan();
  }

  function handleChangeDest(next: DownloadTarget) {
    setDestTarget(next);
    if (next === sourceTarget) {
      setSourceTarget(pickDefaultDest(next));
    }
    clearMirrorPlan();
  }

  function handleSwap() {
    setSourceTarget(destTarget);
    setDestTarget(sourceTarget);
    clearMirrorPlan();
  }

  async function handleSetFolder(target: DownloadTarget) {
    const meta = DOWNLOAD_TARGET_META[target];
    const chosen = await api.pickFolder(
      `Select ${meta.label} Folder (or World of Warcraft root)`
    );
    if (chosen) {
      await setDownloadTargetFolder(target, chosen);
    }
  }

  const filteredItems = useMemo(() => {
    if (!mirrorPlan) return [];
    if (filter === "all") return mirrorPlan.items;
    return mirrorPlan.items.filter((i) => i.availability === filter);
  }, [mirrorPlan, filter]);

  const selectedItems = useMemo(() => {
    if (!mirrorPlan) return [];
    return mirrorPlan.items.filter(
      (i) => selectedIds[i.sourceAddonId] && i.availability !== "unavailable"
    );
  }, [mirrorPlan, selectedIds]);

  function toggleItem(id: string) {
    setSelectedIds((prev) => ({ ...prev, [id]: !prev[id] }));
  }

  function selectAllAvailable() {
    if (!mirrorPlan) return;
    const next: Record<string, boolean> = {};
    for (const item of mirrorPlan.items) {
      if (item.availability === "available") {
        next[item.sourceAddonId] = true;
      }
    }
    setSelectedIds(next);
  }

  function clearSelection() {
    setSelectedIds({});
  }

  const progressPercent =
    mirrorProgress && mirrorProgress.total > 0
      ? Math.min(100, Math.round((mirrorProgress.current / mirrorProgress.total) * 100))
      : 0;

  return (
    <>
      <header className="view-header">
        <div className="view-heading">
          <h1>Mirror Addons &amp; Settings</h1>
          <div className="view-subtitle">
            Compare addons between WoW versions, download flavor-compatible builds, and optionally
            copy SavedVariables settings
          </div>
        </div>
      </header>

      <div className="view-scroll">
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {/* Source -> Destination Selector Card */}
          <section className="settings-section">
            <div
              style={{
                display: "flex",
                alignItems: "flex-end",
                gap: 12,
                flexWrap: "wrap",
              }}
            >
              <div className="field-group" style={{ minWidth: 210, flex: 1 }}>
                <label className="field-label" htmlFor="mirror-source-select">
                  Copy From (Source Version)
                </label>
                <select
                  id="mirror-source-select"
                  className="select"
                  value={sourceTarget}
                  disabled={planningMirror || executingMirror}
                  onChange={(e) => handleChangeSource(e.target.value as DownloadTarget)}
                >
                  {DOWNLOAD_TARGETS.map((t) => {
                    const inst = findInstallationForTarget(installations, t);
                    return (
                      <option key={t} value={t}>
                        {DOWNLOAD_TARGET_META[t].label}
                        {inst ? "" : " (Folder not set)"}
                      </option>
                    );
                  })}
                </select>
              </div>

              <button
                type="button"
                className="btn"
                title="Swap source and destination"
                aria-label="Swap source and destination"
                disabled={planningMirror || executingMirror}
                onClick={handleSwap}
              >
                <ArrowLeftRight size={15} />
              </button>

              <div className="field-group" style={{ minWidth: 210, flex: 1 }}>
                <label className="field-label" htmlFor="mirror-dest-select">
                  Mirror Into (Destination Version)
                </label>
                <select
                  id="mirror-dest-select"
                  className="select"
                  value={destTarget}
                  disabled={planningMirror || executingMirror}
                  onChange={(e) => handleChangeDest(e.target.value as DownloadTarget)}
                >
                  {DOWNLOAD_TARGETS.map((t) => {
                    const inst = findInstallationForTarget(installations, t);
                    return (
                      <option key={t} value={t}>
                        {DOWNLOAD_TARGET_META[t].label}
                        {inst ? "" : " (Folder not set)"}
                      </option>
                    );
                  })}
                </select>
              </div>

              <button
                id="btn-check-mirror-compatibility"
                type="button"
                className="btn btn-primary"
                disabled={
                  planningMirror ||
                  executingMirror ||
                  !sourceInst ||
                  !destInst ||
                  sourceTarget === destTarget
                }
                onClick={() => void runMirrorPlan(sourceTarget, destTarget)}
              >
                {planningMirror ? (
                  <Loader2 size={14} className="spin" />
                ) : (
                  <SearchCheck size={14} />
                )}
                {planningMirror
                  ? `Checking ${destMeta.label} Compatibility...`
                  : "Check Compatibility"}
              </button>
            </div>

            {(!sourceInst || !destInst) && (
              <div className="banner banner-warn" style={{ marginBottom: 0 }}>
                <span>
                  Both <strong>{sourceMeta.label}</strong> and <strong>{destMeta.label}</strong>{" "}
                  need configured folders before checking compatibility.
                </span>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  {!sourceInst && (
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => void handleSetFolder(sourceTarget)}
                    >
                      <FolderPlus size={13} />
                      Set {sourceMeta.label}
                    </button>
                  )}
                  {!destInst && (
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => void handleSetFolder(destTarget)}
                    >
                      <FolderPlus size={13} />
                      Set {destMeta.label}
                    </button>
                  )}
                </div>
              </div>
            )}
          </section>

          {/* Post-Mirror Result Summary */}
          {lastMirrorResult && mirrorPlan && (
            <div className="banner">
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <CheckCircle2 size={16} style={{ color: "var(--status-ok-fg)" }} />
                <span>
                  Mirrored{" "}
                  <strong>
                    {lastMirrorResult.installedCount + lastMirrorResult.copiedLocalCount} addon(s)
                  </strong>{" "}
                  into <strong>{DOWNLOAD_TARGET_META[mirrorPlan.destTarget].label}</strong>
                  {lastMirrorResult.copiedSettingsFiles > 0 && (
                    <>
                      {" "}
                      • Copied{" "}
                      <strong>{lastMirrorResult.copiedSettingsFiles} SavedVariables file(s)</strong>
                    </>
                  )}
                  {lastMirrorResult.safetyBackupPath && (
                    <> • Safety backup saved</>
                  )}
                  {lastMirrorResult.errors.length > 0 && (
                    <> • {lastMirrorResult.errors.length} error(s)</>
                  )}
                </span>
              </div>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={async () => {
                  await setActiveTarget(mirrorPlan.destTarget);
                  setActiveView("addons");
                }}
              >
                <Package size={13} />
                Open {DOWNLOAD_TARGET_META[mirrorPlan.destTarget].label} Addons
              </button>
            </div>
          )}

          {/* Mirror Plan Checklist */}
          {!mirrorPlan ? (
            <div className="surface-card empty-state">
              <div className="empty-state-icon">
                <ArrowLeftRight size={24} />
              </div>
              <h2>
                Mirror {sourceMeta.label} <ArrowRight size={15} style={{ verticalAlign: "middle" }} />{" "}
                {destMeta.label}
              </h2>
              <p>
                Click <strong>Check Compatibility</strong> to inspect every addon installed in{" "}
                <strong>{sourceMeta.label}</strong>, find matching{" "}
                <strong>{destMeta.label}</strong> builds across your enabled sources, and choose
                which addons and SavedVariables to bring over.
              </p>
            </div>
          ) : (
            <>
              {/* Action & Settings Bar */}
              <section className="settings-section">
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 12,
                    flexWrap: "wrap",
                  }}
                >
                  <div className="chip-group" role="group" aria-label="Mirror availability filters">
                    {(
                      [
                        ["all", `All (${mirrorPlan.totalSourceAddons})`],
                        ["available", `Available (${mirrorPlan.availableCount})`],
                        ["local_copyable", `Local Copy (${mirrorPlan.localCopyableCount})`],
                        [
                          "already_installed",
                          `Already Installed (${mirrorPlan.alreadyInstalledCount})`,
                        ],
                        ["unavailable", `Unavailable (${mirrorPlan.unavailableCount})`],
                      ] as Array<[MirrorFilter, string]>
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

                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={selectAllAvailable}
                      disabled={executingMirror}
                    >
                      Select Available ({mirrorPlan.availableCount})
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={clearSelection}
                      disabled={executingMirror}
                    >
                      Clear
                    </button>
                  </div>
                </div>

                <label className="toggle-row" style={{ cursor: "pointer" }}>
                  <div>
                    <div
                      style={{
                        fontWeight: 600,
                        fontSize: 13,
                        display: "flex",
                        alignItems: "center",
                        gap: 7,
                      }}
                    >
                      <SlidersHorizontal size={14} style={{ color: "var(--accent)" }} />
                      Also copy matching addon settings (SavedVariables) from{" "}
                      {DOWNLOAD_TARGET_META[mirrorPlan.sourceTarget].label} to{" "}
                      {DOWNLOAD_TARGET_META[mirrorPlan.destTarget].label}
                    </div>
                    <div
                      style={{
                        fontSize: 11.5,
                        color: "var(--text-muted)",
                        display: "flex",
                        alignItems: "center",
                        gap: 5,
                        marginTop: 2,
                      }}
                    >
                      <ShieldCheck size={12} style={{ color: "var(--status-ok-fg)" }} />
                      Found settings for {mirrorPlan.addonsWithSettingsCount} addon(s). Wrangler
                      automatically saves a local pre-mirror safety snapshot of destination WTF first.
                    </div>
                  </div>
                  <input
                    id="mirror-copy-settings-checkbox"
                    type="checkbox"
                    checked={copySettings}
                    disabled={executingMirror}
                    onChange={(e) => setCopySettings(e.target.checked)}
                  />
                </label>

                {mirrorProgress && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        fontSize: 12,
                        color: "var(--text-secondary)",
                      }}
                    >
                      <span>
                        {mirrorProgress.stage === "copying_settings"
                          ? "Copying SavedVariables & creating safety snapshot..."
                          : `${mirrorProgress.stage === "extracting" ? "Extracting" : mirrorProgress.stage === "copying" ? "Copying" : "Downloading"} ${mirrorProgress.addonName}...`}
                      </span>
                      <span className="mono">
                        {mirrorProgress.current}/{mirrorProgress.total} ({progressPercent}%)
                      </span>
                    </div>
                    <div className="progress-track">
                      <div className="progress-fill" style={{ width: `${progressPercent}%` }} />
                    </div>
                  </div>
                )}

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
                  <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    {selectedItems.length} addon(s) selected to mirror into{" "}
                    <strong>{DOWNLOAD_TARGET_META[mirrorPlan.destTarget].label}</strong>
                  </span>
                  <button
                    id="btn-execute-mirror"
                    type="button"
                    className="btn btn-primary"
                    disabled={executingMirror || selectedItems.length === 0}
                    onClick={() => void runExecuteMirror(selectedItems, copySettings)}
                  >
                    {executingMirror ? (
                      <Loader2 size={14} className="spin" />
                    ) : (
                      <Download size={14} />
                    )}
                    {executingMirror
                      ? "Mirroring..."
                      : `Mirror Selected (${selectedItems.length})`}
                  </button>
                </div>
              </section>

              {/* Addons Comparison Table */}
              <div className="surface-card">
                <table className="addon-table">
                  <thead>
                    <tr>
                      <th style={{ width: 38 }} />
                      <th>Source Addon</th>
                      <th>{DOWNLOAD_TARGET_META[mirrorPlan.destTarget].label} Build</th>
                      <th>Settings</th>
                      <th>Status</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredItems.map((item) => {
                      const canSelect = item.availability !== "unavailable";
                      const checked = Boolean(selectedIds[item.sourceAddonId]);
                      return (
                        <tr
                          key={item.sourceAddonId}
                          onClick={() => {
                            if (canSelect && !executingMirror) {
                              toggleItem(item.sourceAddonId);
                            }
                          }}
                          style={canSelect ? undefined : { opacity: 0.72, cursor: "default" }}
                        >
                          <td onClick={(e) => e.stopPropagation()}>
                            <input
                              type="checkbox"
                              aria-label={`Select ${item.name}`}
                              checked={checked}
                              disabled={!canSelect || executingMirror}
                              onChange={() => toggleItem(item.sourceAddonId)}
                            />
                          </td>
                          <td>
                            <div className="addon-name-cell">
                              <div className="addon-name-row">
                                <span>{item.name}</span>
                              </div>
                              <div className="addon-meta-line">
                                <span className="mono">{item.primaryFolder}</span>
                                {item.sourceVersion && (
                                  <span className="mono">• {item.sourceVersion}</span>
                                )}
                                <span>• {PROVIDER_LABELS[item.sourceProvider]}</span>
                              </div>
                            </div>
                          </td>
                          <td>
                            {item.availability === "available" ? (
                              <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                                <span className="source-tag">
                                  {PROVIDER_LABELS[item.resolvedProvider ?? item.sourceProvider]}
                                </span>
                                <span className="mono">{item.resolvedVersion ?? "latest"}</span>
                              </div>
                            ) : item.availability === "already_installed" ? (
                              <span className="mono" style={{ color: "var(--text-muted)" }}>
                                Installed ({item.destInstalledVersion ?? "present"})
                              </span>
                            ) : item.availability === "local_copyable" ? (
                              <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                                Direct folder copy
                              </span>
                            ) : (
                              <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                                {item.reason ?? "No compatible build found"}
                              </span>
                            )}
                          </td>
                          <td>
                            {item.hasSavedVariables ? (
                              <span
                                className="source-tag"
                                title={item.savedVariablesFiles.join(", ")}
                              >
                                {item.savedVariablesFiles.length} .lua
                              </span>
                            ) : (
                              <span style={{ fontSize: 12, color: "var(--text-muted)" }}>—</span>
                            )}
                          </td>
                          <td>
                            <MirrorStatusPill availability={item.availability} />
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </div>
      </div>
    </>
  );
}

function MirrorStatusPill({ availability }: { availability: MirrorAvailability }) {
  switch (availability) {
    case "available":
      return <span className="status-pill status-up_to_date">Available</span>;
    case "already_installed":
      return <span className="status-pill status-ignored">Already Installed</span>;
    case "local_copyable":
      return <span className="status-pill status-local_dev">Local Folder</span>;
    case "unavailable":
      return <span className="status-pill status-error">Unavailable</span>;
  }
}
