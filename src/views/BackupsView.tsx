import { useEffect, useState } from "react";
import {
  CheckCircle2,
  Cloud,
  CloudOff,
  CloudUpload,
  FolderOpen,
  FolderPlus,
  HardDrive,
  Loader2,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { TargetSelector } from "../components/TargetSelector";
import { api } from "../lib/api";
import { formatBytes, formatRelativeTime } from "../lib/markdown";
import {
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  type BackupRecord,
  type BackupScope,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

export function BackupsView() {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const wtfSummary = useAppStore((s) => s.wtfSummary);
  const localBackupDir = useAppStore((s) => s.localBackupDir);
  const localBackups = useAppStore((s) => s.localBackups);
  const gdriveStatus = useAppStore((s) => s.gdriveStatus);
  const gdriveBackups = useAppStore((s) => s.gdriveBackups);
  const gdriveFetchedOnce = useAppStore((s) => s.gdriveFetchedOnce);
  const loadingLocalBackups = useAppStore((s) => s.loadingLocalBackups);
  const creatingBackup = useAppStore((s) => s.creatingBackup);
  const syncingDrive = useAppStore((s) => s.syncingDrive);
  const connectingDrive = useAppStore((s) => s.connectingDrive);
  const restoringBackupId = useAppStore((s) => s.restoringBackupId);

  const setDownloadTargetFolder = useAppStore((s) => s.setDownloadTargetFolder);
  const refreshLocalBackups = useAppStore((s) => s.refreshLocalBackups);
  const createLocalBackup = useAppStore((s) => s.createLocalBackup);
  const restoreLocalBackup = useAppStore((s) => s.restoreLocalBackup);
  const deleteLocalBackup = useAppStore((s) => s.deleteLocalBackup);
  const setCustomLocalBackupDir = useAppStore((s) => s.setCustomLocalBackupDir);
  const saveGdriveConfig = useAppStore((s) => s.saveGdriveConfig);
  const connectGoogleDrive = useAppStore((s) => s.connectGoogleDrive);
  const disconnectGoogleDrive = useAppStore((s) => s.disconnectGoogleDrive);
  const refreshGdriveBackups = useAppStore((s) => s.refreshGdriveBackups);
  const uploadGdriveBackup = useAppStore((s) => s.uploadGdriveBackup);
  const restoreGdriveBackup = useAppStore((s) => s.restoreGdriveBackup);
  const deleteGdriveBackup = useAppStore((s) => s.deleteGdriveBackup);

  const [scope, setScope] = useState<BackupScope>("saved_variables_only");
  const [label, setLabel] = useState("");
  const [clientId, setClientId] = useState(gdriveStatus.clientId ?? "");
  const [clientSecret, setClientSecret] = useState("");
  const [confirmRestoreKey, setConfirmRestoreKey] = useState<string | null>(null);

  const targetMeta = DOWNLOAD_TARGET_META[activeTarget];
  const activeInst = findInstallationForTarget(installations, activeTarget);

  useEffect(() => {
    setClientId(gdriveStatus.clientId ?? "");
  }, [gdriveStatus.clientId]);

  // Local disk inspection only — NEVER touches Google Drive automatically.
  useEffect(() => {
    void refreshLocalBackups();
  }, [activeTarget, activeInst?.id]);

  async function handleSetWowFolder() {
    const chosen = await api.pickFolder(
      `Select ${targetMeta.label} Folder (or World of Warcraft root)`
    );
    if (chosen) {
      await setDownloadTargetFolder(activeTarget, chosen);
    }
  }

  async function handleChooseBackupDir() {
    const chosen = await api.pickFolder(
      "Choose Local or Google Drive for Desktop Backup Folder"
    );
    if (chosen) {
      await setCustomLocalBackupDir(chosen);
    }
  }

  async function handleSaveOAuth(e: React.FormEvent) {
    e.preventDefault();
    await saveGdriveConfig(clientId, clientSecret.trim() ? clientSecret : undefined);
    setClientSecret("");
  }

  const backupLabel = label.trim() || `${targetMeta.label} Variables`;

  return (
    <>
      <header className="view-header">
        <div className="view-heading">
          <h1>Addon Variable Backups</h1>
          <div className="view-subtitle">
            Back up &amp; restore <strong>{targetMeta.label}</strong> SavedVariables (<code>WTF</code>)
            via direct Google Drive OAuth or local synced folders — free, ad-free, zero telemetry
          </div>
        </div>
        <div className="header-actions">
          <TargetSelector id="backups-target-select" label="WoW Version" />
        </div>
      </header>

      <div className="view-scroll">
        <div className="settings-grid">
          {/* Create Backup Card */}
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
                <h2>Create Snapshot — {targetMeta.label}</h2>
                <p>
                  Snapshots package your addon configuration variables into a portable ZIP. Restoring
                  always takes a local pre-restore safety backup first.
                </p>
              </div>
              {activeInst && (
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={loadingLocalBackups}
                  onClick={() => void refreshLocalBackups()}
                >
                  {loadingLocalBackups ? (
                    <Loader2 size={13} className="spin" />
                  ) : (
                    <RefreshCw size={13} />
                  )}
                  Refresh WTF Info
                </button>
              )}
            </div>

            {!activeInst ? (
              <div className="banner banner-warn" style={{ marginBottom: 0 }}>
                <span>
                  Set your <strong>{targetMeta.label}</strong> folder first so Wrangler can locate
                  its <code>WTF</code> directory.
                </span>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={handleSetWowFolder}
                >
                  <FolderPlus size={13} />
                  Set {targetMeta.label} Folder
                </button>
              </div>
            ) : (
              <>
                <div className="kv-grid selectable">
                  <span className="kv-key">WTF Folder</span>
                  <span className="mono">{wtfSummary?.wtfPath ?? "Not scanned yet"}</span>
                  <span className="kv-key">SavedVariables</span>
                  <span>
                    {wtfSummary
                      ? wtfSummary.exists
                        ? `${wtfSummary.savedVariablesFiles} .lua file(s) • ${wtfSummary.totalFiles} total WTF files (${formatBytes(wtfSummary.totalBytes)})`
                        : "WTF folder not found yet (launch WoW once to generate it)"
                      : "—"}
                  </span>
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
                  <div className="field-group">
                    <label className="field-label" htmlFor="backup-scope-select">
                      What to Include
                    </label>
                    <select
                      id="backup-scope-select"
                      className="select"
                      value={scope}
                      onChange={(e) => setScope(e.target.value as BackupScope)}
                    >
                      <option value="saved_variables_only">
                        SavedVariables Only (Addon Configs)
                      </option>
                      <option value="full_wtf">
                        Full WTF (Addon Configs + Macros, Keybinds &amp; Layout)
                      </option>
                    </select>
                  </div>

                  <div className="field-group">
                    <label className="field-label" htmlFor="backup-label-input">
                      Snapshot Label (optional)
                    </label>
                    <input
                      id="backup-label-input"
                      className="input"
                      placeholder={`e.g. Pre-Patch ${targetMeta.label} UI`}
                      value={label}
                      onChange={(e) => setLabel(e.target.value)}
                    />
                  </div>
                </div>

                <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
                  <button
                    id="btn-create-local-backup"
                    type="button"
                    className="btn"
                    disabled={creatingBackup || !wtfSummary?.exists}
                    onClick={() => void createLocalBackup(scope, backupLabel)}
                  >
                    {creatingBackup ? (
                      <Loader2 size={14} className="spin" />
                    ) : (
                      <HardDrive size={14} />
                    )}
                    Save Local Backup
                  </button>

                  <button
                    id="btn-upload-gdrive-backup"
                    type="button"
                    className="btn btn-primary"
                    disabled={
                      syncingDrive || !gdriveStatus.connected || !wtfSummary?.exists
                    }
                    onClick={() => void uploadGdriveBackup(scope, backupLabel)}
                    title={
                      gdriveStatus.connected
                        ? `Upload ${targetMeta.label} variables directly to Google Drive`
                        : "Connect Google Drive below to enable cloud uploads"
                    }
                  >
                    {syncingDrive ? (
                      <Loader2 size={14} className="spin" />
                    ) : (
                      <CloudUpload size={14} />
                    )}
                    Back Up to Google Drive
                  </button>
                </div>
              </>
            )}
          </section>

          {/* Direct Google Drive Cloud Sync Card */}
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
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <Cloud size={17} style={{ color: "var(--accent)" }} />
                  <h2>Google Drive Cloud Sync</h2>
                  {gdriveStatus.connected && (
                    <span className="status-pill status-up_to_date">
                      <CheckCircle2 size={11} />
                      Connected
                    </span>
                  )}
                </div>
                <p style={{ marginTop: 3 }}>
                  Direct OAuth 2.0 PKCE straight from your PC to your own Google Drive (
                  <code>{gdriveStatus.folderName}</code> folder via <code>drive.file</code> scope —
                  no third-party server, no ads, no telemetry).
                </p>
              </div>

              {gdriveStatus.connected && (
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    id="btn-refresh-gdrive"
                    type="button"
                    className="btn btn-primary btn-sm"
                    disabled={syncingDrive}
                    onClick={() => void refreshGdriveBackups()}
                  >
                    {syncingDrive ? (
                      <Loader2 size={13} className="spin" />
                    ) : (
                      <RefreshCw size={13} />
                    )}
                    Fetch Cloud Backups
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => void disconnectGoogleDrive()}
                  >
                    <CloudOff size={13} />
                    Disconnect
                  </button>
                </div>
              )}
            </div>

            {!gdriveStatus.connected ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div
                  className="toggle-row"
                  style={{ flexDirection: "column", alignItems: "flex-start", gap: 6 }}
                >
                  <div style={{ fontWeight: 600, fontSize: 12.5, display: "flex", alignItems: "center", gap: 6 }}>
                    <ShieldCheck size={14} style={{ color: "var(--status-ok-fg)" }} />
                    Free Self-Owned Setup (2 minutes in Google Cloud Console)
                  </div>
                  <ol
                    style={{
                      margin: "2px 0 0 18px",
                      padding: 0,
                      fontSize: 12,
                      color: "var(--text-secondary)",
                      lineHeight: 1.55,
                    }}
                  >
                    <li>Create a free project in Google Cloud Console and enable the <strong>Google Drive API</strong>.</li>
                    <li>Configure OAuth Consent Screen (External → add your own email as Test User).</li>
                    <li>Under <strong>Credentials → Create Credentials → OAuth Client ID</strong>, choose <strong>Desktop app</strong>.</li>
                    <li>Paste the Client ID (and Client Secret if shown) below, then click <strong>Connect Google Drive</strong>.</li>
                  </ol>
                </div>

                <form
                  onSubmit={handleSaveOAuth}
                  style={{ display: "flex", flexDirection: "column", gap: 10 }}
                >
                  <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                    <div className="field-group">
                      <label className="field-label" htmlFor="gdrive-client-id">
                        Google OAuth Desktop Client ID
                      </label>
                      <input
                        id="gdrive-client-id"
                        className="input mono"
                        placeholder="1234567890-xxxx.apps.googleusercontent.com"
                        value={clientId}
                        onChange={(e) => setClientId(e.target.value)}
                      />
                    </div>
                    <div className="field-group">
                      <label className="field-label" htmlFor="gdrive-client-secret">
                        Client Secret (optional — stored locally)
                      </label>
                      <input
                        id="gdrive-client-secret"
                        className="input mono"
                        type="password"
                        placeholder={
                          gdriveStatus.hasClientSecret ? "Saved (leave blank to keep)" : "GOCSPX-..."
                        }
                        value={clientSecret}
                        onChange={(e) => setClientSecret(e.target.value)}
                      />
                    </div>
                  </div>

                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                    <button type="submit" className="btn btn-sm">
                      Save Credentials
                    </button>
                    <button
                      id="btn-connect-gdrive"
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={connectingDrive || (!gdriveStatus.hasClientId && !clientId.trim())}
                      onClick={async () => {
                        if (clientId.trim() && clientId.trim() !== (gdriveStatus.clientId ?? "")) {
                          await saveGdriveConfig(
                            clientId,
                            clientSecret.trim() ? clientSecret : undefined
                          );
                        }
                        await connectGoogleDrive();
                      }}
                    >
                      {connectingDrive ? (
                        <Loader2 size={13} className="spin" />
                      ) : (
                        <Cloud size={13} />
                      )}
                      {connectingDrive ? "Waiting for Browser Sign-In..." : "Connect Google Drive"}
                    </button>
                  </div>
                </form>
              </div>
            ) : (
              <>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  Signed in as <strong>{gdriveStatus.email ?? "Google Account"}</strong> • Folder:{" "}
                  <code>{gdriveStatus.folderName}</code> • Showing backups for{" "}
                  <strong>{targetMeta.label}</strong>
                </div>

                {!gdriveFetchedOnce ? (
                  <p>
                    Wrangler never polls Google Drive automatically. Click{" "}
                    <strong>Fetch Cloud Backups</strong> to load your {targetMeta.label} cloud
                    snapshots on demand.
                  </p>
                ) : gdriveBackups.length === 0 ? (
                  <p>
                    No cloud backups found for <strong>{targetMeta.label}</strong> yet. Click{" "}
                    <strong>Back Up to Google Drive</strong> above to upload one.
                  </p>
                ) : (
                  <BackupList
                    records={gdriveBackups}
                    disabledRestore={!activeInst}
                    restoringId={restoringBackupId}
                    confirmKey={confirmRestoreKey}
                    onRequestRestore={setConfirmRestoreKey}
                    onConfirmRestore={(id) => {
                      setConfirmRestoreKey(null);
                      void restoreGdriveBackup(id);
                    }}
                    onDelete={(id) => void deleteGdriveBackup(id)}
                  />
                )}
              </>
            )}
          </section>

          {/* Local & Google Drive for Desktop Synced Folder Card */}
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
                <h2>Local &amp; Synced Folder Backups ({targetMeta.label})</h2>
                <p>
                  Works offline with zero setup—or point this folder to{" "}
                  <code>G:\My Drive\Wrangler Backups</code> if you use Google Drive for Desktop.
                </p>
              </div>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                <button type="button" className="btn btn-sm" onClick={handleChooseBackupDir}>
                  <FolderPlus size={13} />
                  Choose Folder
                </button>
                {localBackupDir && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => api.openFolderInExplorer(localBackupDir)}
                  >
                    <FolderOpen size={13} />
                    Open
                  </button>
                )}
              </div>
            </div>

            {localBackupDir && (
              <div className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                Folder: {localBackupDir}
              </div>
            )}

            {localBackups.length === 0 ? (
              <p>No local backups saved for {targetMeta.label} yet.</p>
            ) : (
              <BackupList
                records={localBackups}
                disabledRestore={!activeInst}
                restoringId={restoringBackupId}
                confirmKey={confirmRestoreKey}
                onRequestRestore={setConfirmRestoreKey}
                onConfirmRestore={(id) => {
                  setConfirmRestoreKey(null);
                  void restoreLocalBackup(id);
                }}
                onDelete={(id) => void deleteLocalBackup(id)}
              />
            )}
          </section>
        </div>
      </div>
    </>
  );
}

function BackupList({
  records,
  disabledRestore,
  restoringId,
  confirmKey,
  onRequestRestore,
  onConfirmRestore,
  onDelete,
}: {
  records: BackupRecord[];
  disabledRestore: boolean;
  restoringId: string | null;
  confirmKey: string | null;
  onRequestRestore: (key: string | null) => void;
  onConfirmRestore: (id: string) => void;
  onDelete: (id: string) => void;
}) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      {records.map((rec) => {
        const key = `${rec.source}:${rec.id}`;
        const isRestoring = restoringId === rec.id;
        const isConfirming = confirmKey === key;
        return (
          <div key={key} className="toggle-row">
            <div style={{ minWidth: 0, flex: 1 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <span style={{ fontWeight: 600, fontSize: 13 }}>{rec.label}</span>
                <span className="source-tag">
                  {rec.scope === "full_wtf" ? "Full WTF" : "SavedVariables"}
                </span>
                <span className="mono" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                  {formatBytes(rec.sizeBytes)}
                  {rec.fileCount !== null ? ` • ${rec.fileCount} files` : ""}
                </span>
              </div>
              <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2 }}>
                {formatRelativeTime(rec.createdAt)} • <span className="mono">{rec.filename}</span>
              </div>
            </div>

            <div style={{ display: "flex", gap: 6, flexShrink: 0, alignItems: "center" }}>
              {isConfirming ? (
                <>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => onRequestRestore(null)}
                  >
                    Cancel
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    disabled={disabledRestore || isRestoring}
                    onClick={() => onConfirmRestore(rec.id)}
                  >
                    Confirm Restore
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={disabledRestore || isRestoring}
                  onClick={() => onRequestRestore(key)}
                  title="Automatically saves a local pre-restore safety snapshot before writing files"
                >
                  {isRestoring ? (
                    <Loader2 size={13} className="spin" />
                  ) : (
                    <RotateCcw size={13} />
                  )}
                  {isRestoring ? "Restoring..." : "Restore"}
                </button>
              )}
              <button
                type="button"
                className="icon-btn"
                title="Delete backup"
                onClick={() => onDelete(rec.id)}
              >
                <Trash2 size={15} />
              </button>
            </div>
          </div>
        );
      })}
    </div>
  );
}
