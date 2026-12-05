# Wrangler

An ad-free, user-controlled **World of Warcraft** addon manager for **Windows 11**, built with **Tauri v2** (Rust + React/TypeScript).

## Download for Windows 11

No compiling required — grab the latest ready-to-run installer directly from GitHub Releases:

- **Recommended (`.exe` Installer)**: [Download Wrangler-Setup.exe](https://github.com/caffp/wrangler/releases/latest/download/Wrangler-Setup.exe)
- **Windows MSI (`.msi` Installer)**: [Download Wrangler.msi](https://github.com/caffp/wrangler/releases/latest/download/Wrangler.msi)
- **All Releases & Changelogs**: [GitHub Releases](https://github.com/caffp/wrangler/releases/latest) • [SHA256SUMS.txt](https://github.com/caffp/wrangler/releases/latest/download/SHA256SUMS.txt)

*(Once installed, you can check for and install future Wrangler updates right inside **Settings → Wrangler App Updates** without needing to visit GitHub again.)*

## Philosophy

- **Zero Ads & Zero Telemetry**: No ad networks, no Overwolf SDK, no tracking, no background phone-home.
- **Strictly Manual Update Control**: Wrangler **never** checks for updates automatically—not on startup, not on a timer, not in the background. Network requests only run when you explicitly click **Check for Updates**, **Search**, **Install**, or **Update**.
- **Built for Players & Future Addon Developers**: Includes a local SQLite-backed Markdown notes & scratchpad workspace (both global notes and per-addon notes), a `.toc` metadata inspector, and **Local / Dev** addon protection so your own work-in-progress addons can never be overwritten.

## Features

- **Multi-Source Aggregation**:
  - **WowUp Hub** (`hub.wowup.io`) — keyless multi-repo WoW addon catalog
  - **WoWInterface** (`api.mmoui.com`) — keyless catalog & `X-WoWI-ID` matching
  - **TukUI / ElvUI** (`api.tukui.org`) — keyless ElvUI, TukUI, and community plugins
  - **GitHub Releases** (`api.github.com`) — flavor-aware `.zip` asset selection & optional PAT for higher rate limits
  - **Wago Addons** (`addons.wago.io`) — optional user API token in Settings for `X-Wago-ID` matching & search
  - **Direct URL Install** — paste a GitHub repo, WoWInterface page, TukUI link, or direct `.zip` URL
- **3 Persistent Download Targets**: Dedicated download folders and a synchronized WoW version dropdown (**WoW Retail**, **WoW Classic**, and **WoW Forever**) that persists across **My Addons**, **Discover**, **Backups**, **Install from URL**, **Notes**, **Settings**, and app restarts.
- **Cross-Version Addon & Settings Mirroring**: Inspect addons installed in one version of WoW (e.g., **WoW Retail**), check which ones have compatible builds for another version (e.g., **WoW Forever** or **WoW Classic**), download the destination-compatible builds selectively, and optionally copy matching `SavedVariables/*.lua` configs with an automatic local pre-mirror safety snapshot.
- **Free Ad-Free Google Drive & Local Addon Variable Sync**: Back up and restore `WTF/SavedVariables` (or full `WTF` including macros & keybinds) directly to your own Google Drive (`Wrangler Backups` folder via direct OAuth 2.0 PKCE loopback & `drive.file` scope — zero third-party servers, zero telemetry) or to any local / Google Drive for Desktop synced folder, with automatic pre-restore safety snapshots.
- **Self-Contained GitHub Releases Updater**: Manually check GitHub Releases for newer Wrangler versions from **Settings → Wrangler App Updates**, view release notes in-app, download with live progress, verify SHA-256 checksums against `SHA256SUMS.txt`, and launch the Windows 11 installer automatically to upgrade in place.
- **Safe Extraction & Uninstall**: Zip-slip path validation, automatic multi-folder addon grouping (e.g., `ElvUI` + `ElvUI_Options` + `ElvUI_Libraries`), and **never touches `WTF/SavedVariables`**.
- **Notes & Scratchpad**: Split-view Markdown editor with live preview, Lua & `/macro` snippet buttons, tags, pinning, and per-addon linked notes.

## Development

### Prerequisites (Windows 11)
- [Rust](https://rustup.rs/) (stable)
- [Node.js 22+](https://nodejs.org/) and `pnpm`
- Microsoft Visual Studio C++ Build Tools & WebView2 (pre-installed on Windows 11)

### Commands

```bash
pnpm install
pnpm typecheck
pnpm test
pnpm tauri dev
```

### Building & Publishing Windows 11 Releases (`.msi` & `.exe`)

```bash
pnpm tauri build --bundles msi,nsis
```

GitHub Actions (`.github/workflows/build.yml`) automatically tests every commit and builds Windows 11 `.msi` and NSIS `.exe` installers plus `SHA256SUMS.txt` on `windows-latest`. Pushing a version tag (e.g., `git tag v0.2.0 && git push origin v0.2.0`) automatically publishes a GitHub Release that Wrangler's built-in updater can check, verify, and install directly.