import { useState } from "react";
import {
  Check,
  Compass,
  Download,
  ExternalLink,
  FolderPlus,
  Link2,
  Loader2,
  Search,
  Sparkles,
} from "lucide-react";
import { InstallUrlModal } from "../components/InstallUrlModal";
import { TargetSelector } from "../components/TargetSelector";
import { api } from "../lib/api";
import { formatDownloads } from "../lib/markdown";
import {
  DOWNLOAD_TARGET_META,
  findInstallationForTarget,
  PROVIDER_LABELS,
  type ProviderKind,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

const SEARCHABLE_PROVIDERS: Array<{ id: ProviderKind | null; label: string }> = [
  { id: null, label: "All Enabled" },
  { id: "wow_up_hub", label: "WowUp Hub" },
  { id: "wow_interface", label: "WoWInterface" },
  { id: "tuk_ui", label: "TukUI / ElvUI" },
  { id: "git_hub", label: "GitHub" },
  { id: "wago", label: "Wago Addons" },
];

export function DiscoverView() {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const installations = useAppStore((s) => s.installations);
  const addons = useAppStore((s) => s.addons);
  const searchQuery = useAppStore((s) => s.searchQuery);
  const searchProvider = useAppStore((s) => s.searchProvider);
  const searchResults = useAppStore((s) => s.searchResults);
  const searchErrors = useAppStore((s) => s.searchErrors);
  const searching = useAppStore((s) => s.searching);
  const hasSearched = useAppStore((s) => s.hasSearched);
  const installingKeys = useAppStore((s) => s.installingKeys);

  const setSearchQuery = useAppStore((s) => s.setSearchQuery);
  const setSearchProvider = useAppStore((s) => s.setSearchProvider);
  const setDownloadTargetFolder = useAppStore((s) => s.setDownloadTargetFolder);
  const runSearch = useAppStore((s) => s.runSearch);
  const installFromSearch = useAppStore((s) => s.installFromSearch);

  const [urlModalOpen, setUrlModalOpen] = useState(false);

  const targetMeta = DOWNLOAD_TARGET_META[activeTarget];
  const activeInst = findInstallationForTarget(installations, activeTarget);

  function isAlreadyInstalled(provider: ProviderKind, externalId: string): boolean {
    return addons.some(
      (a) =>
        a.provider === provider &&
        a.externalId?.toLowerCase() === externalId.toLowerCase()
    );
  }

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    runSearch(searchQuery, searchProvider);
  }

  async function handleSetTargetFolder() {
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
          <h1>Discover Addons</h1>
          <div className="view-subtitle">
            Multi-source search across WowUp Hub, WoWInterface, TukUI/ElvUI, GitHub, and Wago •
            Downloading for <strong>{targetMeta.label}</strong>
          </div>
        </div>
        <div className="header-actions">
          <TargetSelector id="discover-target-select" label="WoW Version" />

          <button
            id="btn-install-from-url"
            type="button"
            className="btn"
            onClick={() => setUrlModalOpen(true)}
          >
            <Link2 size={14} />
            Install from URL
          </button>
        </div>
      </header>

      <div className="toolbar">
        <form
          onSubmit={handleSubmit}
          style={{ display: "flex", alignItems: "center", gap: 8, flex: 1, minWidth: 280 }}
        >
          <div className="search-box" style={{ maxWidth: 460 }}>
            <Search size={14} />
            <input
              id="discover-search-input"
              className="input"
              placeholder={`Search ${targetMeta.label} addons or type owner/repo for GitHub...`}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
          <button
            id="btn-run-search"
            type="submit"
            className="btn btn-primary"
            disabled={searching}
          >
            {searching ? <Loader2 size={14} className="spin" /> : <Search size={14} />}
            Search
          </button>
          <button
            type="button"
            className="btn"
            disabled={searching}
            onClick={() => runSearch("", searchProvider)}
            title={`Fetch featured & popular lists for ${targetMeta.label} on demand`}
          >
            <Sparkles size={14} />
            Browse Popular
          </button>
        </form>

        <div className="chip-group" role="group" aria-label="Source filter">
          {SEARCHABLE_PROVIDERS.map((p) => (
            <button
              key={p.id ?? "all"}
              type="button"
              className={`chip ${searchProvider === p.id ? "active" : ""}`}
              onClick={() => setSearchProvider(p.id)}
            >
              {p.label}
            </button>
          ))}
        </div>
      </div>

      <div className="view-scroll">
        {!activeInst && (
          <div className="banner banner-warn">
            <span>
              No download folder configured for <strong>{targetMeta.label}</strong> yet. You can
              search catalogs now, or set a folder to enable one-click installs.
            </span>
            <button
              type="button"
              className="btn btn-sm"
              onClick={handleSetTargetFolder}
            >
              <FolderPlus size={13} />
              Set {targetMeta.label} Folder
            </button>
          </div>
        )}

        {searchErrors.length > 0 && (
          <div className="banner banner-warn">
            <span>
              Some sources returned errors:{" "}
              {searchErrors
                .map((e) => `${PROVIDER_LABELS[e.provider]} (${e.message})`)
                .join(" • ")}
            </span>
          </div>
        )}

        {!hasSearched ? (
          <div className="surface-card empty-state">
            <div className="empty-state-icon">
              <Compass size={24} />
            </div>
            <h2>Ready to search for {targetMeta.label}</h2>
            <p>
              Wrangler does not query external catalogs in the background. Enter a search
              query, click <strong>Browse Popular</strong>, or paste any GitHub / WoWInterface
              / ZIP link using <strong>Install from URL</strong>.
            </p>
          </div>
        ) : searching ? (
          <div className="surface-card empty-state">
            <Loader2 size={24} className="spin" style={{ color: "var(--accent)" }} />
            <h2>Searching addon sources for {targetMeta.label}...</h2>
          </div>
        ) : searchResults.length === 0 ? (
          <div className="surface-card empty-state">
            <h2>No results found for {targetMeta.label}</h2>
            <p>
              Try another keyword, switch source filters, or use{" "}
              <strong>Install from URL</strong> for direct GitHub repositories.
            </p>
          </div>
        ) : (
          <div className="discover-list">
            {searchResults.map((item) => {
              const key = `${item.provider}:${item.externalId}`;
              const installing = Boolean(installingKeys[key]);
              const installed = isAlreadyInstalled(item.provider, item.externalId);
              return (
                <article key={key} className="discover-card">
                  <div className="discover-main">
                    <div className="discover-title-row">
                      <span className="discover-title">{item.name}</span>
                      <span className="source-tag">
                        {PROVIDER_LABELS[item.provider]}
                      </span>
                      {item.latestVersion && (
                        <span className="mono" style={{ color: "var(--text-muted)" }}>
                          {item.latestVersion}
                        </span>
                      )}
                    </div>
                    <p className="discover-summary">
                      {item.summary || "No summary provided."}
                    </p>
                    <div className="addon-meta-line">
                      <span>by {item.author || "Unknown"}</span>
                      {item.downloadCount !== null && (
                        <span>• {formatDownloads(item.downloadCount)} downloads</span>
                      )}
                    </div>
                  </div>

                  <div className="discover-actions">
                    {item.externalUrl && (
                      <button
                        type="button"
                        className="icon-btn"
                        title="Open source page"
                        aria-label={`Open ${item.name} homepage`}
                        onClick={() => api.openExternalUrl(item.externalUrl!)}
                      >
                        <ExternalLink size={15} />
                      </button>
                    )}

                    {installed ? (
                      <button type="button" className="btn btn-sm" disabled>
                        <Check size={13} />
                        Installed
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={installing || !activeInst}
                        onClick={() => installFromSearch(item)}
                      >
                        {installing ? (
                          <Loader2 size={13} className="spin" />
                        ) : (
                          <Download size={13} />
                        )}
                        {installing ? "Installing..." : "Install"}
                      </button>
                    )}
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>

      <InstallUrlModal
        open={urlModalOpen}
        onClose={() => setUrlModalOpen(false)}
      />
    </>
  );
}
