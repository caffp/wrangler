import {
  ArrowLeftRight,
  Cloud,
  Compass,
  FileText,
  Package,
  Settings,
  ShieldCheck,
} from "lucide-react";
import {
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
} from "../lib/types";
import { useAppStore, type NavView } from "../store/useAppStore";

export function Sidebar() {
  const activeView = useAppStore((s) => s.activeView);
  const setActiveView = useAppStore((s) => s.setActiveView);
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const addons = useAppStore((s) => s.addons);
  const appVersion = useAppStore((s) => s.appVersion);
  const appUpdateInfo = useAppStore((s) => s.appUpdateInfo);

  const activeInst = findInstallationForTarget(installations, activeTarget);
  const targetMeta = DOWNLOAD_TARGET_META[activeTarget];

  const updatesReady = addons.filter(
    (a) => a.status === "update_available" && !a.isIgnored && !a.isLocalDev
  ).length;

  const items: Array<{
    id: NavView;
    label: string;
    icon: React.ReactNode;
    badge?: string | number;
  }> = [
    {
      id: "addons",
      label: "My Addons",
      icon: <Package size={16} />,
      badge: updatesReady > 0 ? updatesReady : undefined,
    },
    {
      id: "discover",
      label: "Discover",
      icon: <Compass size={16} />,
    },
    {
      id: "mirror",
      label: "Mirror",
      icon: <ArrowLeftRight size={16} />,
    },
    {
      id: "backups",
      label: "Backups",
      icon: <Cloud size={16} />,
    },
    {
      id: "notes",
      label: "Notes",
      icon: <FileText size={16} />,
    },
    {
      id: "settings",
      label: "Settings",
      icon: <Settings size={16} />,
      badge: appUpdateInfo?.updateAvailable ? "New" : undefined,
    },
  ];

  return (
    <aside className="sidebar" aria-label="Main navigation">
      <div>
        <div className="brand-header">
          <div className="brand-mark" aria-hidden="true">
            W
          </div>
          <div>
            <div className="brand-title">Wrangler</div>
            <div className="brand-sub">v{appVersion} • WoW Addon Manager</div>
          </div>
        </div>

        <nav className="nav-list">
          {items.map((item) => (
            <button
              key={item.id}
              id={`nav-${item.id}`}
              type="button"
              className={`nav-item ${activeView === item.id ? "active" : ""}`}
              onClick={() => setActiveView(item.id)}
            >
              {item.icon}
              <span>{item.label}</span>
              {item.badge !== undefined && (
                <span className="nav-badge" title={`${item.badge} updates ready`}>
                  {item.badge}
                </span>
              )}
            </button>
          ))}
        </nav>
      </div>

      <div className="sidebar-footer">
        <div
          className="sidebar-target-pill"
          title={
            activeInst
              ? `Active download target: ${activeInst.addonsPath}`
              : `${targetMeta.label} download folder not set`
          }
        >
          <span
            className={`target-status-dot ${activeInst ? "configured" : "unset"}`}
            style={{ position: "static" }}
            aria-hidden="true"
          />
          <span>Target: {targetMeta.label}</span>
        </div>
        <div className="sidebar-policy">
          <ShieldCheck size={14} />
          <span>Manual updates only • Ad-free</span>
        </div>
      </div>
    </aside>
  );
}
