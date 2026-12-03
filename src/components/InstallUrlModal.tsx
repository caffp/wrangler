import { useState } from "react";
import { Link2, Loader2, X } from "lucide-react";
import {
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";
import { TargetSelector } from "./TargetSelector";

interface Props {
  open: boolean;
  onClose: () => void;
}

export function InstallUrlModal({ open, onClose }: Props) {
  const [url, setUrl] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const installFromUrl = useAppStore((s) => s.installFromUrl);

  if (!open) return null;

  const targetMeta = DOWNLOAD_TARGET_META[activeTarget];
  const targetInst = findInstallationForTarget(installations, activeTarget);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!url.trim()) return;
    setSubmitting(true);
    setError(null);
    try {
      await installFromUrl(url.trim());
      setUrl("");
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="install-url-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Link2 size={17} />
            <h2 id="install-url-title" style={{ margin: 0, fontSize: 16 }}>
              Install from URL
            </h2>
          </div>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close">
            <X size={16} />
          </button>
        </div>

        <p style={{ margin: 0, fontSize: 12.5, color: "var(--text-secondary)" }}>
          Paste a GitHub repository (<code>owner/repo</code> or URL), WoWInterface addon page,
          TukUI link, or direct <code>.zip</code> download URL.
        </p>

        <div className="toggle-row">
          <TargetSelector id="install-url-target-select" label="Download Target" />
          <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
            {targetInst ? "Ready" : "Folder not set"}
          </span>
        </div>

        <form onSubmit={handleSubmit} className="field-group">
          <input
            id="install-url-input"
            className="input"
            type="text"
            placeholder="https://github.com/owner/addon-repo"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            autoFocus
            disabled={submitting}
          />
          {!targetInst && (
            <div style={{ fontSize: 12, color: "var(--status-warn-fg)" }}>
              Set a download folder for {targetMeta.label} in Settings or My Addons before installing.
            </div>
          )}
          {error && (
            <div style={{ fontSize: 12, color: "var(--status-err-fg)" }}>{error}</div>
          )}
          <div className="modal-actions">
            <button type="button" className="btn" onClick={onClose} disabled={submitting}>
              Cancel
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={submitting || !url.trim() || !targetInst}
            >
              {submitting && <Loader2 size={14} className="spin" />}
              {submitting ? "Installing..." : `Install to ${targetMeta.label}`}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
