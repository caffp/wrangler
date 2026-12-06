import { useEffect, useState } from "react";
import {
  CheckCircle2,
  Download,
  ExternalLink,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  KeyRound,
  Loader2,
  RefreshCw,
  Save,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { TargetSelector } from "../components/TargetSelector";
import { api } from "../lib/api";
import { formatBytes, formatRelativeTime, renderMarkdown } from "../lib/markdown";
import {
  DOWNLOAD_TARGETS,
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  PROVIDER_LABELS,
  type AppSettings,
  type DownloadTarget,
  type ProviderKind,
  type ReleaseChannel,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

const CONFIGURABLE_PROVIDERS: Array<{ id: ProviderKind; desc: string }> = [
  {
    id: "wow_up_hub",
    desc: "Keyless community catalog indexing GitHub & GitLab WoW addons.",
  },
  {
    id: "wow_interface",
    desc: "Keyless WoWInterface (MMOUI) catalog & X-WoWI-ID matching.",
  },
  {
    id: "tuk_ui",
    desc: "Keyless TukUI, ElvUI, and community plugins.",
  },
  {
    id: "git_hub",
    desc: "Direct GitHub Releases with flavor-aware ZIP matching.",
  },
  {
    id: "wago",
    desc: "Wago Addons catalog & X-Wago-ID matching (requires personal Wago token).",
  },
];

export function SettingsView() {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const settings = useAppStore((s) => s.settings);
  const dataDir = useAppStore((s) => s.dataDir);
  const appVersion = useAppStore((s) => s.appVersion);
  const appUpdateInfo = useAppStore((s) => s.appUpdateInfo);
  const checkingAppUpdate = useAppStore((s) => s.checkingAppUpdate);
  const installingAppUpdate = useAppStore((s) => s.installingAppUpdate);
  const appUpdateProgress = useAppStore((s) => s.appUpdateProgress);

  const detectInstallations = useAppStore((s) => s.detectInstallations);
  const setActiveTarget = useAppStore((s) => s.setActiveTarget);
  const setDownloadTargetFolder = useAppStore((s) => s.setDownloadTargetFolder);
  const removeInstallation = useAppStore((s) => s.removeInstallation);
  const saveSettings = useAppStore((s) => s.saveSettings);
  const checkForAppUpdate = useAppStore((s) => s.checkForAppUpdate);
  const installAppUpdate = useAppStore((s) => s.installAppUpdate);

  const [draft, setDraft] = useState<AppSettings>(settings);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  function toggleProvider(id: ProviderKind) {
    setDraft((prev) => {
      const exists = prev.enabledProviders.includes(id);
      return {
        ...prev,
        enabledProviders: exists
          ? prev.enabledProviders.filter((p) => p !== id)
          : [...prev.enabledProviders, id],
      };
    });
  }

  async function handleConfigureTarget(target: DownloadTarget) {
    const meta = DOWNLOAD_TARGET_META[target];
    const chosen = await api.pickFolder(
      `Select ${meta.label} Folder (or World of Warcraft root)`
    );
    if (chosen) {
      await setDownloadTargetFolder(target, chosen);
    }
  }

  async function handleSaveSettings(e: React.FormEvent) {
    e.preventDefault();
    await saveSettings({
      ...draft,
      activeTarget,
      githubToken: draft.githubToken?.trim() || null,
      wagoToken: draft.wagoToken?.trim() || null,
    });
  }

  const progressPercent =
    appUpdateProgress &&
    appUpdateProgress.totalBytes &&
    appUpdateProgress.totalBytes > 0
      ? Math.min(
          100,
          Math.round(
            (appUpdateProgress.downloadedBytes / appUpdateProgress.totalBytes) * 100
          )
        )
      : null;

  return (
    <>
      <header className="view-header">
        <div className="view-heading">
          <h1>Settings</h1>
          <div className="view-subtitle">
            Manage WoW download targets, Wrangler updates, addon sources, optional API tokens, and appearance
          </div>
        </div>
        <div className="header-actions">
          <TargetSelector id="settings-target-select" label="Active Target" />
        </div>
      </header>

      <div className="view-scroll">
        <div className="settings-grid">
          {/* Privacy & Manual Policy Banner */}
          <section className="settings-section">
            <div style={{ display: "flex", alignItems: "center", gap: 9 }}>
              <ShieldCheck size={18} style={{ color: "var(--status-ok-fg)" }} />
              <h2>Zero Ads • Strictly User-Initiated Updates</h2>
            </div>
            <p>
              Wrangler never polls for updates on startup, never runs background timers, never
              loads third-party ad SDKs, and never phones home. Network requests occur strictly
              when you click <strong>Check for Updates</strong>, <strong>Search</strong>,{" "}
              <strong>Install</strong>, or <strong>Update</strong>.
            </p>
          </section>

          {/* Self-Contained Wrangler App Updates (GitHub Releases) */}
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
              <div>
                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                  <h2>Wrangler App Updates</h2>
                  <span className="source-tag mono">v{appVersion}</span>
                  {appUpdateInfo && !appUpdateInfo.updateAvailable && (
                    <span className="status-pill status-up_to_date">
                      <CheckCircle2 size={11} />
                      Up to Date
                    </span>
                  )}
                  {appUpdateInfo?.updateAvailable && (
                    <span className="status-pill status-update_available">
                      v{appUpdateInfo.latestVersion} Ready
                    </span>
                  )}
                </div>
                <p style={{ marginTop: 3 }}>
                  Checks GitHub Releases (<code>caffp/wrangler</code>) only when you click below,
                  verifies SHA-256 checksums, and upgrades Wrangler in place without leaving the app.
                </p>
              </div>

              <button
                id="btn-check-app-update"
                type="button"
                className="btn btn-primary btn-sm"
                disabled={checkingAppUpdate || installingAppUpdate}
                onClick={() => void checkForAppUpdate()}
              >
                {checkingAppUpdate ? (
                  <Loader2 size={13} className="spin" />
                ) : (
                  <RefreshCw size={13} />
                )}
                {checkingAppUpdate ? "Checking GitHub..." : "Check for Wrangler Updates"}
              </button>
            </div>

            {appUpdateInfo && (
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  Last checked: <strong>{formatRelativeTime(appUpdateInfo.checkedAt)}</strong>
                  {appUpdateInfo.publishedAt && (
                    <> • Latest release published {formatRelativeTime(appUpdateInfo.publishedAt)}</>
                  )}
                </div>

                {appUpdateInfo.updateAvailable && (
                  <div
                    className="toggle-row"
                    style={{
                      flexDirection: "column",
                      alignItems: "stretch",
                      gap: 12,
                      borderColor: "var(--accent)",
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 12,
                        flexWrap: "wrap",
                      }}
                    >
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 13.5 }}>
                          {appUpdateInfo.releaseName} (v{appUpdateInfo.currentVersion} → v
                          {appUpdateInfo.latestVersion})
                        </div>
                        <div className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2 }}>
                          {appUpdateInfo.assetName
                            ? `${appUpdateInfo.assetName}${
                                appUpdateInfo.assetSizeBytes
                                  ? ` • ${formatBytes(appUpdateInfo.assetSizeBytes)}`
                                  : ""
                              }${appUpdateInfo.checksumUrl ? " • SHA-256 verified" : ""}`
                            : "No Windows installer asset attached to this release"}
                        </div>
                      </div>

                      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => api.openExternalUrl(appUpdateInfo.releaseUrl)}
                        >
                          <ExternalLink size={13} />
                          View on GitHub
                        </button>
                        <button
                          id="btn-install-app-update"
                          type="button"
                          className="btn btn-primary btn-sm"
                          disabled={
                            installingAppUpdate || !appUpdateInfo.assetDownloadUrl
                          }
                          onClick={() => void installAppUpdate()}
                        >
                          {installingAppUpdate ? (
                            <Loader2 size={13} className="spin" />
                          ) : (
                            <Download size={13} />
                          )}
                          {installingAppUpdate
                            ? "Installing Update..."
                            : `Download & Install v${appUpdateInfo.latestVersion}`}
                        </button>
                      </div>
                    </div>

                    {appUpdateProgress && (
                      <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                        <div
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            fontSize: 12,
                            color: "var(--text-secondary)",
                          }}
                        >
                          <span>{appUpdateProgress.message}</span>
                          <span className="mono">
                            {progressPercent !== null
                              ? `${progressPercent}% (${formatBytes(appUpdateProgress.downloadedBytes)})`
                              : formatBytes(appUpdateProgress.downloadedBytes)}
                          </span>
                        </div>
                        <div className="progress-track">
                          <div
                            className="progress-fill"
                            style={{ width: `${progressPercent ?? 100}%` }}
                          />
                        </div>
                      </div>
                    )}

                    {appUpdateInfo.releaseNotes && (
                      <div
                        className="markdown-preview selectable"
                        style={{
                          background: "var(--bg-surface)",
                          border: "1px solid var(--border-subtle)",
                          borderRadius: "var(--radius-md)",
                          maxHeight: 200,
                        }}
                        dangerouslySetInnerHTML={{
                          __html: renderMarkdown(appUpdateInfo.releaseNotes),
                        }}
                      />
                    )}
                  </div>
                )}

                {!appUpdateInfo.updateAvailable && appUpdateInfo.releaseNotes && (
                  <div className="field-group">
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span className="field-label">
                        Release Notes (v{appUpdateInfo.latestVersion})
                      </span>
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => api.openExternalUrl(appUpdateInfo.releaseUrl)}
                      >
                        <ExternalLink size={12} />
                        View on GitHub
                      </button>
                    </div>
                    <div
                      className="markdown-preview selectable"
                      style={{
                        background: "var(--bg-surface-elevated)",
                        border: "1px solid var(--border-subtle)",
                        borderRadius: "var(--radius-md)",
                        maxHeight: 200,
                      }}
                      dangerouslySetInnerHTML={{
                        __html: renderMarkdown(appUpdateInfo.releaseNotes),
                      }}
                    />
                  </div>
                )}
              </div>
            )}
          </section>

          {/* 3 Canonical WoW Download Targets */}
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
              <div>
                <h2>Download Targets (WoW Retail, WoW Classic, WoW Forever)</h2>
                <p>
                  Configure a dedicated addon download folder for each version of World of
                  Warcraft. Your active selection persists across My Addons, Discover, Backups, and Notes.
                </p>
              </div>
              <button type="button" className="btn btn-sm" onClick={detectInstallations}>
                <FolderSearch size={14} />
                Auto-Detect All
              </button>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              {DOWNLOAD_TARGETS.map((target) => {
                const meta = DOWNLOAD_TARGET_META[target];
                const inst = findInstallationForTarget(installations, target);
                const isActive = activeTarget === target;
                return (
                  <div
                    key={target}
                    className="toggle-row"
                    style={
                      isActive
                        ? { borderColor: "var(--accent)", background: "var(--accent-soft)" }
                        : undefined
                    }
                  >
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                        <span style={{ fontWeight: 600, fontSize: 13 }}>{meta.label}</span>
                        <span className="source-tag mono">{meta.folderName}</span>
                        {isActive && (
                          <span className="status-pill status-up_to_date">
                            <CheckCircle2 size={11} />
                            Active Target
                          </span>
                        )}
                      </div>
                      <div
                        className="mono"
                        style={{
                          fontSize: 11.5,
                          color: inst ? "var(--text-secondary)" : "var(--text-muted)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          marginTop: 3,
                        }}
                      >
                        {inst ? inst.addonsPath : `Not configured — ${meta.description}`}
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6, flexShrink: 0, alignItems: "center" }}>
                      {!isActive && (
                        <button
                          type="button"
                          className="btn btn-ghost btn-sm"
                          onClick={() => void setActiveTarget(target)}
                        >
                          Use
                        </button>
                      )}
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => void handleConfigureTarget(target)}
                      >
                        <FolderPlus size={13} />
                        {inst ? "Change Folder" : "Set Folder"}
                      </button>
                      {inst && (
                        <>
                          <button
                            type="button"
                            className="icon-btn"
                            title={`Open ${meta.label} AddOns folder`}
                            onClick={() => api.openFolderInExplorer(inst.addonsPath)}
                          >
                            <FolderOpen size={15} />
                          </button>
                          <button
                            type="button"
                            className="icon-btn"
                            title={`Clear ${meta.label} folder from Wrangler (does not delete game files)`}
                            onClick={() => removeInstallation(inst.id)}
                          >
                            <Trash2 size={15} />
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </section>

          {/* Addon Sources & Optional Tokens */}
          <form onSubmit={handleSaveSettings} style={{ display: "flex", flexDirection: "column", gap: 18 }}>
            <section className="settings-section">
              <div>
                <h2>Addon Sources</h2>
                <p>Select which sources Wrangler queries during Search and Check for Updates.</p>
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                {CONFIGURABLE_PROVIDERS.map((p) => (
                  <label key={p.id} className="toggle-row" style={{ cursor: "pointer" }}>
                    <div>
                      <div style={{ fontWeight: 600, fontSize: 13 }}>
                        {PROVIDER_LABELS[p.id]}
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                        {p.desc}
                      </div>
                    </div>
                    <input
                      type="checkbox"
                      checked={draft.enabledProviders.includes(p.id)}
                      onChange={() => toggleProvider(p.id)}
                    />
                  </label>
                ))}
              </div>
            </section>

            <section className="settings-section">
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <KeyRound size={16} />
                <h2>Optional API Tokens (Stored Locally Only)</h2>
              </div>
              <p>
                Tokens stay in your local SQLite database and are sent only to their respective
                provider when you run a search or update check.
              </p>

              <div className="field-group">
                <label className="field-label" htmlFor="github-token-input">
                  GitHub Personal Access Token (optional — raises rate limit 60 → 5,000 req/hr)
                </label>
                <input
                  id="github-token-input"
                  className="input mono"
                  type="password"
                  placeholder="ghp_..."
                  value={draft.githubToken ?? ""}
                  onChange={(e) => setDraft({ ...draft, githubToken: e.target.value })}
                />
              </div>

              <div className="field-group">
                <label className="field-label" htmlFor="wago-token-input">
                  Wago Addons API Token (optional — required for Wago Addons search &amp; updates)
                </label>
                <input
                  id="wago-token-input"
                  className="input mono"
                  type="password"
                  placeholder="Paste Wago API token..."
                  value={draft.wagoToken ?? ""}
                  onChange={(e) => setDraft({ ...draft, wagoToken: e.target.value })}
                />
              </div>
            </section>

            <section className="settings-section">
              <h2>Appearance &amp; Defaults</h2>

              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 14 }}>
                <div className="field-group">
                  <label className="field-label" htmlFor="theme-select">
                    Theme
                  </label>
                  <select
                    id="theme-select"
                    className="select"
                    value={draft.theme}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        theme: e.target.value as AppSettings["theme"],
                      })
                    }
                  >
                    <option value="dark">Windows 11 Dark</option>
                    <option value="light">Windows 11 Light</option>
                    <option value="system">Follow System</option>
                  </select>
                </div>

                <div className="field-group">
                  <label className="field-label" htmlFor="default-channel-select">
                    Default Release Channel
                  </label>
                  <select
                    id="default-channel-select"
                    className="select"
                    value={draft.defaultReleaseChannel}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        defaultReleaseChannel: e.target.value as ReleaseChannel,
                      })
                    }
                  >
                    <option value="stable">Stable</option>
                    <option value="beta">Beta</option>
                    <option value="alpha">Alpha</option>
                  </select>
                </div>
              </div>

              {dataDir && (
                <div className="toggle-row">
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 600, fontSize: 12.5 }}>Local Database Folder</div>
                    <div className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                      {dataDir}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => api.openFolderInExplorer(dataDir)}
                  >
                    <FolderOpen size={13} />
                    Open
                  </button>
                </div>
              )}

              <div>
                <button id="btn-save-settings" type="submit" className="btn btn-primary">
                  <Save size={14} />
                  Save Settings
                </button>
              </div>
            </section>
          </form>
        </div>
      </div>
    </>
  );
}
