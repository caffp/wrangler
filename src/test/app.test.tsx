import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import App from "../App";
import { api } from "../lib/api";
import { renderMarkdown } from "../lib/markdown";
import { useAppStore } from "../store/useAppStore";

describe("Wrangler UI, 3 Download Targets & Manual-Only Guarantees", () => {
  beforeEach(() => {
    window.localStorage.clear();
    useAppStore.setState({
      activeView: "addons",
      bootstrapped: false,
      activeTarget: "wow_retail",
      installations: [],
      activeInstallationId: null,
      addons: [],
      selectedAddonId: null,
      notes: [],
      selectedNoteId: null,
      toasts: [],
      searchQuery: "",
      searchResults: [],
      searchErrors: [],
      hasSearched: false,
    });
  });

  it("never calls checkUpdates or checkAppUpdate automatically on mount", () => {
    const addonSpy = vi.spyOn(api, "checkUpdates");
    const appSpy = vi.spyOn(api, "checkAppUpdate");
    render(<App />);
    expect(screen.getByRole("heading", { name: "My Addons" })).toBeInTheDocument();
    expect(screen.getByText(/Manual updates only/i)).toBeInTheDocument();
    expect(addonSpy).not.toHaveBeenCalled();
    expect(appSpy).not.toHaveBeenCalled();
    addonSpy.mockRestore();
    appSpy.mockRestore();
  });

  it("exposes all 3 WoW download targets (WoW Retail, WoW Classic, WoW Forever) and persists selection across views and restarts", () => {
    const { unmount } = render(<App />);

    // Dropdown in My Addons contains all 3 canonical WoW versions
    const addonsSelect = screen.getByLabelText("WoW Version") as HTMLSelectElement;
    const optionTexts = Array.from(addonsSelect.options).map((o) => o.text);
    expect(optionTexts.some((t) => t.includes("WoW Retail"))).toBe(true);
    expect(optionTexts.some((t) => t.includes("WoW Classic"))).toBe(true);
    expect(optionTexts.some((t) => t.includes("WoW Forever"))).toBe(true);
    expect(addonsSelect.value).toBe("wow_retail");

    // Switch to WoW Forever in My Addons
    fireEvent.change(addonsSelect, { target: { value: "wow_forever" } });
    expect(addonsSelect.value).toBe("wow_forever");
    expect(screen.getByText("Target: WoW Forever")).toBeInTheDocument();

    // Navigate to Discover -> WoW Forever remains selected
    fireEvent.click(screen.getByRole("button", { name: /Discover/i }));
    const discoverSelect = screen.getByLabelText("WoW Version") as HTMLSelectElement;
    expect(discoverSelect.value).toBe("wow_forever");
    expect(
      screen.getByText(/Ready to search for WoW Forever/i)
    ).toBeInTheDocument();

    // Open Install from URL modal -> WoW Forever is selected there too
    fireEvent.click(screen.getByRole("button", { name: /Install from URL/i }));
    const modalSelect = screen.getByLabelText("Download Target") as HTMLSelectElement;
    expect(modalSelect.value).toBe("wow_forever");

    // Change to WoW Classic inside the modal -> persists back to Discover, Notes, Settings, and My Addons
    fireEvent.change(modalSelect, { target: { value: "wow_classic" } });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect((screen.getByLabelText("WoW Version") as HTMLSelectElement).value).toBe(
      "wow_classic"
    );

    fireEvent.click(screen.getByRole("button", { name: /Notes/i }));
    expect((screen.getByLabelText("WoW Version") as HTMLSelectElement).value).toBe(
      "wow_classic"
    );

    // Backups view inherits WoW Classic and never polls Google Drive automatically
    const gdriveListSpy = vi.spyOn(api, "listGdriveBackups");
    fireEvent.click(screen.getByRole("button", { name: /Backups/i }));
    expect(
      screen.getByRole("heading", { name: "Addon Variable Backups" })
    ).toBeInTheDocument();
    expect((screen.getByLabelText("WoW Version") as HTMLSelectElement).value).toBe(
      "wow_classic"
    );
    expect(screen.getByText(/Google Drive Cloud Sync/i)).toBeInTheDocument();
    expect(gdriveListSpy).not.toHaveBeenCalled();
    gdriveListSpy.mockRestore();

    fireEvent.click(screen.getByRole("button", { name: /Settings/i }));
    expect((screen.getByLabelText("Active Target") as HTMLSelectElement).value).toBe(
      "wow_classic"
    );
    expect(
      screen.getByText(/Download Targets \(WoW Retail, WoW Classic, WoW Forever\)/i)
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /My Addons/i }));
    expect((screen.getByLabelText("WoW Version") as HTMLSelectElement).value).toBe(
      "wow_classic"
    );

    // Simulate app restart (remount + bootstrap) -> WoW Classic persists from storage
    unmount();
    useAppStore.setState({ bootstrapped: false, activeTarget: "wow_retail" });
    render(<App />);
    expect((screen.getByLabelText("WoW Version") as HTMLSelectElement).value).toBe(
      "wow_classic"
    );
  });

  it("navigates across My Addons, Discover, Notes, and Settings views", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Discover/i }));
    expect(screen.getByRole("heading", { name: "Discover Addons" })).toBeInTheDocument();
    expect(
      screen.getByText(/does not query external catalogs in the background/i)
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Notes/i }));
    expect(
      screen.getByRole("heading", { name: /Notes & Scratchpad/i })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Settings/i }));
    expect(screen.getByRole("heading", { name: "Settings" })).toBeInTheDocument();
    expect(screen.getByText(/Zero Ads/i)).toBeInTheDocument();
  });

  it("escapes raw HTML in Markdown notes to prevent XSS", () => {
    const html = renderMarkdown(
      "# Raid Macro\n<script>alert(1)</script>\n```lua\nprint('hi')\n```"
    );
    expect(html).toContain("<h1>Raid Macro</h1>");
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;");
    expect(html).toContain("language-lua");
    expect(html).toContain("print(&#39;hi&#39;)");
  });

  it("renders installed addons, hides update button for Local/Dev addons, and opens .toc Inspector", () => {
    useAppStore.setState({
      bootstrapped: true,
      activeTarget: "wow_retail",
      installations: [
        {
          id: "inst-1",
          label: "WoW Retail",
          rootPath: "C:\\World of Warcraft",
          addonsPath: "C:\\World of Warcraft\\_retail_\\Interface\\AddOns",
          flavor: "retail",
          lastCheckedAt: null,
          createdAt: "2026-12-01T00:00:00Z",
        },
      ],
      activeInstallationId: "inst-1",
      addons: [
        {
          id: "addon-1",
          installationId: "inst-1",
          name: "ElvUI",
          primaryFolder: "ElvUI",
          ownedFolders: ["ElvUI", "ElvUI_Options"],
          author: "Tukui",
          summary: "Full UI replacement",
          installedVersion: "13.80",
          latestVersion: "13.81",
          latestDownloadUrl: "https://example.com/elvui.zip",
          latestChangelog: null,
          provider: "tuk_ui",
          externalId: "elvui",
          externalUrl: "https://tukui.org/elvui",
          releaseChannel: "stable",
          isIgnored: false,
          isLocalDev: false,
          status: "update_available",
          statusMessage: null,
          toc: {
            folderName: "ElvUI",
            tocFile: "ElvUI_Mainline.toc",
            title: "ElvUI",
            rawTitle: "|cff1784d1ElvUI|r",
            version: "13.80",
            author: "Tukui",
            notes: "UI replacement",
            interfaceVersions: ["120000"],
            dependencies: [],
            optionalDeps: [],
            partOf: null,
            wagoId: null,
            wowiId: null,
            tukuiId: "1",
            githubRepo: null,
            curseId: null,
          },
          hasNote: false,
          updatedAt: "2026-12-01T00:00:00Z",
          lastCheckedAt: null,
        },
        {
          id: "addon-2",
          installationId: "inst-1",
          name: "MyDevAddon",
          primaryFolder: "MyDevAddon",
          ownedFolders: ["MyDevAddon"],
          author: "Me",
          summary: "WIP addon",
          installedVersion: "0.1.0",
          latestVersion: null,
          latestDownloadUrl: null,
          latestChangelog: null,
          provider: "local",
          externalId: null,
          externalUrl: null,
          releaseChannel: "stable",
          isIgnored: false,
          isLocalDev: true,
          status: "local_dev",
          statusMessage: null,
          toc: null,
          hasNote: false,
          updatedAt: "2026-12-01T00:00:00Z",
          lastCheckedAt: null,
        },
      ],
    });

    render(<App />);
    const elvNodes = screen.getAllByText("ElvUI");
    expect(elvNodes.length).toBeGreaterThan(0);
    expect(screen.getAllByText("MyDevAddon").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: /Update All \(1\)/i })).toBeInTheDocument();

    // Open ElvUI drawer and inspect .toc tab
    fireEvent.click(elvNodes[0]);
    fireEvent.click(screen.getByRole("tab", { name: /\.toc Inspector/i }));
    expect(screen.getByText("ElvUI_Mainline.toc")).toBeInTheDocument();
    expect(screen.getByText("120000")).toBeInTheDocument();
  });

  it("renders available Wrangler GitHub release with release notes and Download & Install button in Settings", () => {
    useAppStore.setState({
      activeView: "settings",
      bootstrapped: true,
      appVersion: "0.1.0",
      appUpdateInfo: {
        currentVersion: "0.1.0",
        latestVersion: "0.2.0",
        updateAvailable: true,
        releaseName: "Wrangler v0.2.0",
        releaseNotes: "### Highlights\n- Self-contained updater",
        releaseUrl: "https://github.com/caffp/wrangler/releases/tag/v0.2.0",
        publishedAt: "2026-12-04T18:00:00Z",
        assetName: "Wrangler_0.2.0_x64-setup.exe",
        assetDownloadUrl: "https://github.com/caffp/wrangler/releases/download/v0.2.0/Wrangler_0.2.0_x64-setup.exe",
        assetSizeBytes: 5_242_880,
        checksumUrl: "https://github.com/caffp/wrangler/releases/download/v0.2.0/SHA256SUMS.txt",
        checkedAt: "2026-12-04T18:05:00Z",
      },
    });

    render(<App />);
    expect(screen.getByText(/Wrangler App Updates/i)).toBeInTheDocument();
    expect(screen.getByText(/Wrangler v0\.2\.0/i)).toBeInTheDocument();
    expect(screen.getByText(/Self-contained updater/i)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Download & Install v0\.2\.0/i })
    ).toBeEnabled();
  });

  it("renders formatted Markdown Release Notes when Wrangler is already up to date", () => {
    useAppStore.setState({
      activeView: "settings",
      bootstrapped: true,
      appVersion: "0.1.0",
      appUpdateInfo: {
        currentVersion: "0.1.0",
        latestVersion: "0.1.0",
        updateAvailable: false,
        releaseName: "Wrangler v0.1.0",
        releaseNotes: "### What's New\n- Clean release notes rendering",
        releaseUrl: "https://github.com/caffp/wrangler/releases/tag/v0.1.0",
        publishedAt: "2026-12-04T18:00:00Z",
        assetName: "Wrangler-Setup.exe",
        assetDownloadUrl: null,
        assetSizeBytes: null,
        checksumUrl: null,
        checkedAt: "2026-12-05T18:00:00Z",
      },
    });

    render(<App />);
    expect(screen.getByText("Release Notes (v0.1.0)")).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "What's New" })
    ).toBeInTheDocument();
    expect(screen.getByText("Clean release notes rendering")).toBeInTheDocument();
  });

  it("renders MirrorView plan with Available pre-selected, Unavailable disabled, and SavedVariables toggle", () => {
    const planSpy = vi.spyOn(api, "planMirror");
    useAppStore.setState({
      activeView: "mirror",
      bootstrapped: true,
      activeTarget: "wow_retail",
      installations: [
        {
          id: "inst-retail",
          label: "WoW Retail",
          rootPath: "C:\\WoW",
          addonsPath: "C:\\WoW\\_retail_\\Interface\\AddOns",
          flavor: "retail",
          lastCheckedAt: null,
          createdAt: "2026-12-01T00:00:00Z",
        },
        {
          id: "inst-forever",
          label: "WoW Forever",
          rootPath: "C:\\WoW",
          addonsPath: "C:\\WoW\\_classic_era_\\Interface\\AddOns",
          flavor: "classic_era",
          lastCheckedAt: null,
          createdAt: "2026-12-01T00:00:00Z",
        },
      ],
      mirrorPlan: {
        sourceTarget: "wow_retail",
        destTarget: "wow_forever",
        sourceInstallationId: "inst-retail",
        destInstallationId: "inst-forever",
        checkedAt: "2026-12-04T18:50:00Z",
        totalSourceAddons: 2,
        availableCount: 1,
        alreadyInstalledCount: 0,
        localCopyableCount: 0,
        unavailableCount: 1,
        addonsWithSettingsCount: 1,
        items: [
          {
            sourceAddonId: "a1",
            name: "ElvUI",
            primaryFolder: "ElvUI",
            ownedFolders: ["ElvUI", "ElvUI_Options"],
            sourceProvider: "tuk_ui",
            sourceVersion: "13.85",
            availability: "available",
            reason: null,
            destInstalledVersion: null,
            resolvedProvider: "tuk_ui",
            resolvedExternalId: "elvui",
            resolvedVersion: "13.85-forever",
            resolvedDownloadUrl: "https://api.tukui.org/v1/download/elvui",
            resolvedExternalUrl: "https://tukui.org/elvui",
            resolvedChangelog: null,
            releaseChannel: "stable",
            isLocalDev: false,
            hasSavedVariables: true,
            savedVariablesFiles: ["ElvUI.lua"],
          },
          {
            sourceAddonId: "a2",
            name: "RetailOnlyUI",
            primaryFolder: "RetailOnlyUI",
            ownedFolders: ["RetailOnlyUI"],
            sourceProvider: "git_hub",
            sourceVersion: "5.0.0",
            availability: "unavailable",
            reason: "No WoW Forever build on GitHub",
            destInstalledVersion: null,
            resolvedProvider: null,
            resolvedExternalId: null,
            resolvedVersion: null,
            resolvedDownloadUrl: null,
            resolvedExternalUrl: null,
            resolvedChangelog: null,
            releaseChannel: "stable",
            isLocalDev: false,
            hasSavedVariables: false,
            savedVariablesFiles: [],
          },
        ],
      },
    });

    render(<App />);
    expect(planSpy).not.toHaveBeenCalled();
    expect(
      screen.getByRole("heading", { name: /Mirror Addons & Settings/i })
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Select ElvUI")).toBeChecked();
    expect(screen.getByLabelText("Select RetailOnlyUI")).toBeDisabled();
    expect(screen.getByText("1 .lua")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Mirror Selected \(1\)/i })
    ).toBeEnabled();
    planSpy.mockRestore();
  });
});
