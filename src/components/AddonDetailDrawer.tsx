import { useEffect, useState } from "react";
import {
  Code2,
  Download,
  ExternalLink,
  FileText,
  FolderOpen,
  Loader2,
  Save,
  Shield,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../lib/api";
import { renderMarkdown } from "../lib/markdown";
import {
  PROVIDER_LABELS,
  STATUS_LABELS,
  type InstalledAddon,
  type ProviderKind,
  type ReleaseChannel,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

type DrawerTab = "overview" | "notes" | "toc";

export function AddonDetailDrawer() {
  const selectedAddonId = useAppStore((s) => s.selectedAddonId);
  const addons = useAppStore((s) => s.addons);
  const notes = useAppStore((s) => s.notes);
  const updatingAddonIds = useAppStore((s) => s.updatingAddonIds);
  const setSelectedAddonId = useAppStore((s) => s.setSelectedAddonId);
  const updateAddonFlags = useAppStore((s) => s.updateAddonFlags);
  const updateSingleAddon = useAppStore((s) => s.updateSingleAddon);
  const uninstallAddon = useAppStore((s) => s.uninstallAddon);
  const saveNote = useAppStore((s) => s.saveNote);
  const pushToast = useAppStore((s) => s.pushToast);

  const addon: InstalledAddon | undefined = addons.find(
    (a) => a.id === selectedAddonId
  );

  const [tab, setTab] = useState<DrawerTab>("overview");
  const [sourceProvider, setSourceProvider] = useState<ProviderKind>("local");
  const [sourceExtId, setSourceExtId] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);

  // Per-addon note state
  const existingNote = addon
    ? notes.find((n) => n.addonId === addon.id) ?? null
    : null;
  const [noteTitle, setNoteTitle] = useState("");
  const [noteContent, setNoteContent] = useState("");
  const [previewNote, setPreviewNote] = useState(false);

  useEffect(() => {
    if (!addon) return;
    setTab("overview");
    setSourceProvider(addon.provider);
    setSourceExtId(addon.externalId ?? "");
    setConfirmDelete(false);
    const linked = notes.find((n) => n.addonId === addon.id);
    setNoteTitle(linked?.title ?? `${addon.name} Notes`);
    setNoteContent(linked?.content ?? "");
    setPreviewNote(false);
  }, [addon?.id]);

  if (!addon) return null;

  const isUpdating = Boolean(updatingAddonIds[addon.id]);

  async function handleOpenFolder() {
    if (!addon) return;
    try {
      const folderPath = await api.getAddonFolderPath(addon.id);
      await api.openFolderInExplorer(folderPath);
    } catch (err) {
      pushToast(`Could not open folder: ${String(err)}`, "error");
    }
  }

  async function handleSaveSourceLink() {
    if (!addon) return;
    await updateAddonFlags(addon.id, {
      provider: sourceProvider,
      externalId: sourceExtId,
    });
    pushToast("Source link saved — click Check for Updates to fetch status", "success");
  }

  async function handleSaveAddonNote() {
    if (!addon) return;
    await saveNote({
      id: existingNote?.id ?? null,
      title: noteTitle.trim() || `${addon.name} Notes`,
      content: noteContent,
      tags: existingNote?.tags ?? ["addon"],
      addonId: addon.id,
      addonName: addon.name,
      pinned: existingNote?.pinned ?? false,
    });
  }

  return (
    <div className="drawer-backdrop" onClick={() => setSelectedAddonId(null)}>
      <aside
        className="drawer-panel"
        aria-label={`Details for ${addon.name}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="drawer-header">
          <div style={{ minWidth: 0 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <h2 style={{ margin: 0, fontSize: 17 }}>{addon.name}</h2>
              <span className={`status-pill status-${addon.status}`}>
                {STATUS_LABELS[addon.status]}
              </span>
            </div>
            <div style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 3 }}>
              {addon.author ? `by ${addon.author} • ` : ""}
              <span className="mono">{addon.primaryFolder}</span>
            </div>
          </div>
          <button
            type="button"
            className="icon-btn"
            aria-label="Close drawer"
            onClick={() => setSelectedAddonId(null)}
          >
            <X size={17} />
          </button>
        </div>

        <div className="drawer-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "overview"}
            className={`tab-btn ${tab === "overview" ? "active" : ""}`}
            onClick={() => setTab("overview")}
          >
            Overview
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "notes"}
            className={`tab-btn ${tab === "notes" ? "active" : ""}`}
            onClick={() => setTab("notes")}
          >
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              <FileText size={13} />
              Addon Note {existingNote ? "•" : ""}
            </span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "toc"}
            className={`tab-btn ${tab === "toc" ? "active" : ""}`}
            onClick={() => setTab("toc")}
          >
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              <Code2 size={13} />
              .toc Inspector
            </span>
          </button>
        </div>

        <div className="drawer-body">
          {tab === "overview" && (
            <>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                {addon.status === "update_available" && !addon.isLocalDev && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={isUpdating}
                    onClick={() => updateSingleAddon(addon.id)}
                  >
                    {isUpdating ? (
                      <Loader2 size={14} className="spin" />
                    ) : (
                      <Download size={14} />
                    )}
                    {isUpdating ? "Updating..." : `Update to ${addon.latestVersion}`}
                  </button>
                )}
                <button type="button" className="btn" onClick={handleOpenFolder}>
                  <FolderOpen size={14} />
                  Open Folder
                </button>
                {addon.externalUrl && (
                  <button
                    type="button"
                    className="btn"
                    onClick={() => api.openExternalUrl(addon.externalUrl!)}
                  >
                    <ExternalLink size={14} />
                    Homepage
                  </button>
                )}
              </div>

              {addon.summary && (
                <p style={{ margin: 0, fontSize: 13, color: "var(--text-secondary)" }}>
                  {addon.summary}
                </p>
              )}

              <div className="kv-grid">
                <span className="kv-key">Installed</span>
                <span className="mono">{addon.installedVersion ?? "Unknown"}</span>
                <span className="kv-key">Latest Remote</span>
                <span className="mono">{addon.latestVersion ?? "Not checked"}</span>
                <span className="kv-key">Provider</span>
                <span>{PROVIDER_LABELS[addon.provider]}</span>
                <span className="kv-key">Owned Folders</span>
                <span className="mono">{addon.ownedFolders.join(", ")}</span>
              </div>

              {addon.statusMessage && (
                <div className="banner banner-warn" style={{ marginBottom: 0 }}>
                  {addon.statusMessage}
                </div>
              )}

              <div className="field-group">
                <label className="field-label" htmlFor="drawer-channel">
                  Release Channel
                </label>
                <select
                  id="drawer-channel"
                  className="select"
                  value={addon.releaseChannel}
                  disabled={addon.isLocalDev}
                  onChange={(e) =>
                    updateAddonFlags(addon.id, {
                      releaseChannel: e.target.value as ReleaseChannel,
                    })
                  }
                >
                  <option value="stable">Stable (Release)</option>
                  <option value="beta">Beta</option>
                  <option value="alpha">Alpha</option>
                </select>
              </div>

              <div className="toggle-row">
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13, display: "flex", alignItems: "center", gap: 6 }}>
                    <Shield size={14} style={{ color: "var(--status-dev-fg)" }} />
                    Local / In Development
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                    Skips update checks and protects folder from overwrites or accidental uninstall.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={addon.isLocalDev}
                  onChange={(e) =>
                    updateAddonFlags(addon.id, { isLocalDev: e.target.checked })
                  }
                />
              </div>

              <div className="toggle-row">
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13 }}>Ignore Updates</div>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                    Pin current version and exclude from Update All.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={addon.isIgnored}
                  onChange={(e) =>
                    updateAddonFlags(addon.id, { isIgnored: e.target.checked })
                  }
                />
              </div>

              <div className="field-group">
                <span className="field-label">Manual Source Mapping</span>
                <div style={{ display: "grid", gridTemplateColumns: "150px 1fr", gap: 8 }}>
                  <select
                    className="select"
                    value={sourceProvider}
                    onChange={(e) => setSourceProvider(e.target.value as ProviderKind)}
                  >
                    <option value="wow_up_hub">WowUp Hub</option>
                    <option value="wow_interface">WoWInterface</option>
                    <option value="tuk_ui">TukUI / ElvUI</option>
                    <option value="git_hub">GitHub (owner/repo)</option>
                    <option value="wago">Wago Addons</option>
                    <option value="local">Local / Unlinked</option>
                  </select>
                  <input
                    className="input mono"
                    placeholder="Project ID or owner/repo"
                    value={sourceExtId}
                    onChange={(e) => setSourceExtId(e.target.value)}
                  />
                </div>
                <div>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={handleSaveSourceLink}
                  >
                    Save Source Link
                  </button>
                </div>
              </div>

              {addon.latestChangelog && (
                <div className="field-group">
                  <span className="field-label">Latest Release Notes</span>
                  <div
                    className="markdown-preview selectable"
                    style={{
                      background: "var(--bg-surface-elevated)",
                      border: "1px solid var(--border-subtle)",
                      borderRadius: "var(--radius-md)",
                      maxHeight: 220,
                    }}
                    dangerouslySetInnerHTML={{
                      __html: renderMarkdown(addon.latestChangelog),
                    }}
                  />
                </div>
              )}

              <div
                style={{
                  borderTop: "1px solid var(--border-subtle)",
                  paddingTop: 14,
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  Uninstall keeps WTF/SavedVariables &amp; notes intact.
                </span>
                {!confirmDelete ? (
                  <button
                    type="button"
                    className="btn btn-danger btn-sm"
                    disabled={addon.isLocalDev}
                    onClick={() => setConfirmDelete(true)}
                  >
                    <Trash2 size={13} />
                    Uninstall
                  </button>
                ) : (
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => setConfirmDelete(false)}
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() => uninstallAddon(addon.id)}
                    >
                      Confirm Remove
                    </button>
                  </div>
                )}
              </div>
            </>
          )}

          {tab === "notes" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12, flex: 1 }}>
              <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                <input
                  className="input"
                  style={{ flex: 1 }}
                  value={noteTitle}
                  onChange={(e) => setNoteTitle(e.target.value)}
                  placeholder="Note title"
                />
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => setPreviewNote((p) => !p)}
                >
                  {previewNote ? "Edit" : "Preview"}
                </button>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={handleSaveAddonNote}
                >
                  <Save size={13} />
                  Save
                </button>
              </div>

              {previewNote ? (
                <div
                  className="markdown-preview selectable"
                  style={{
                    flex: 1,
                    background: "var(--bg-surface-elevated)",
                    border: "1px solid var(--border-subtle)",
                    borderRadius: "var(--radius-md)",
                    minHeight: 280,
                  }}
                  dangerouslySetInnerHTML={{
                    __html:
                      renderMarkdown(noteContent) ||
                      "<p style='color:var(--text-muted)'>No content yet.</p>",
                  }}
                />
              ) : (
                <textarea
                  className="textarea mono"
                  style={{ flex: 1, minHeight: 320, resize: "vertical" }}
                  placeholder={`Markdown notes for ${addon.name}...\n\n- Slash commands\n- Profile import notes\n- Known patch quirks`}
                  value={noteContent}
                  onChange={(e) => setNoteContent(e.target.value)}
                />
              )}
            </div>
          )}

          {tab === "toc" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {addon.toc ? (
                <div className="kv-grid selectable">
                  <span className="kv-key">TOC File</span>
                  <span className="mono">{addon.toc.tocFile}</span>
                  <span className="kv-key">Title</span>
                  <span>{addon.toc.title}</span>
                  <span className="kv-key">Raw Title</span>
                  <span className="mono">{addon.toc.rawTitle}</span>
                  <span className="kv-key">Version</span>
                  <span className="mono">{addon.toc.version ?? "—"}</span>
                  <span className="kv-key">Interface</span>
                  <span className="mono">
                    {addon.toc.interfaceVersions.length > 0
                      ? addon.toc.interfaceVersions.join(", ")
                      : "—"}
                  </span>
                  <span className="kv-key">Dependencies</span>
                  <span className="mono">
                    {addon.toc.dependencies.length > 0
                      ? addon.toc.dependencies.join(", ")
                      : "None"}
                  </span>
                  <span className="kv-key">OptionalDeps</span>
                  <span className="mono">
                    {addon.toc.optionalDeps.length > 0
                      ? addon.toc.optionalDeps.join(", ")
                      : "None"}
                  </span>
                  <span className="kv-key">X-Part-Of</span>
                  <span className="mono">{addon.toc.partOf ?? "—"}</span>
                  <span className="kv-key">X-WoWI-ID</span>
                  <span className="mono">{addon.toc.wowiId ?? "—"}</span>
                  <span className="kv-key">X-Tukui-ID</span>
                  <span className="mono">{addon.toc.tukuiId ?? "—"}</span>
                  <span className="kv-key">X-Wago-ID</span>
                  <span className="mono">{addon.toc.wagoId ?? "—"}</span>
                  <span className="kv-key">X-GitHub-Repo</span>
                  <span className="mono">{addon.toc.githubRepo ?? "—"}</span>
                  <span className="kv-key">X-Curse-ID</span>
                  <span className="mono">{addon.toc.curseId ?? "—"}</span>
                </div>
              ) : (
                <p style={{ color: "var(--text-muted)" }}>
                  No .toc metadata cached yet. Click Scan Disk to parse the addon folder.
                </p>
              )}

              <div className="field-group">
                <span className="field-label">
                  Managed Subfolders ({addon.ownedFolders.length})
                </span>
                <div className="kv-grid selectable" style={{ gridTemplateColumns: "1fr" }}>
                  {addon.ownedFolders.map((folder) => (
                    <span key={folder} className="mono">
                      Interface\AddOns\{folder}
                    </span>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>
      </aside>
    </div>
  );
}
