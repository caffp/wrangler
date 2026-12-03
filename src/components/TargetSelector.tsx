import { Layers } from "lucide-react";
import {
  DOWNLOAD_TARGETS,
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  type DownloadTarget,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

interface Props {
  id?: string;
  compact?: boolean;
  label?: string;
}

export function TargetSelector({
  id = "download-target-select",
  compact = false,
  label = "WoW Version",
}: Props) {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const setActiveTarget = useAppStore((s) => s.setActiveTarget);

  const activeInstallation = findInstallationForTarget(installations, activeTarget);

  return (
    <div className={`target-selector ${compact ? "compact" : ""}`}>
      {!compact && (
        <label htmlFor={id} className="target-selector-label">
          <Layers size={13} aria-hidden="true" />
          <span>{label}</span>
        </label>
      )}
      <div className="target-select-wrap">
        <span
          className={`target-status-dot ${activeInstallation ? "configured" : "unset"}`}
          title={
            activeInstallation
              ? `Configured: ${activeInstallation.addonsPath}`
              : `${DOWNLOAD_TARGET_META[activeTarget].label} folder not configured yet`
          }
          aria-hidden="true"
        />
        <select
          id={id}
          className="select target-select"
          aria-label={label}
          value={activeTarget}
          onChange={(e) => void setActiveTarget(e.target.value as DownloadTarget)}
        >
          {DOWNLOAD_TARGETS.map((target) => {
            const meta = DOWNLOAD_TARGET_META[target];
            const configured = Boolean(
              findInstallationForTarget(installations, target)
            );
            return (
              <option key={target} value={target}>
                {configured ? meta.label : `${meta.label} (Set folder)`}
              </option>
            );
          })}
        </select>
      </div>
    </div>
  );
}
