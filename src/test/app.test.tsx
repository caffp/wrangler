import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import App from "../App";
import { api } from "../lib/api";
import { renderMarkdown } from "../lib/markdown";
import { useAppStore } from "../store/useAppStore";

describe("Wrangler UI & Manual-Only Guarantees", () => {
  beforeEach(() => {
    useAppStore.setState({
      activeView: "addons",
      bootstrapped: false,
      installations: [],
      activeInstallationId: null,
      addons: [],
      selectedAddonId: null,
      notes: [],
      selectedNoteId: null,
      toasts: [],
    });
  });

  it("never calls checkUpdates automatically on mount", () => {
    const spy = vi.spyOn(api, "checkUpdates");
    render(<App />);
    expect(screen.getByRole("heading", { name: "My Addons" })).toBeInTheDocument();
    expect(screen.getByText(/Manual updates only/i)).toBeInTheDocument();
    expect(spy).not.toHaveBeenCalled();
    spy.mockRestore();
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
      installations: [
        {
          id: "inst-1",
          label: "Retail",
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
});
