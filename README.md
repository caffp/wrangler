# Wrangler

An ad-free, user-controlled **World of Warcraft** addon manager for **Windows 11**, built with **Tauri v2** (Rust + React/TypeScript).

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
- **Multi-Flavor WoW Support**: Auto-detects or manually points to `_retail_`, `_classic_`, `_classic_era_`, `_classic_titan_`, `_ptr_`, `_xptr_`, `_beta_`, and `_classic_ptr_`.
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

### Building Windows 11 Installers (`.msi` & `.exe`)

```bash
pnpm tauri build --bundles msi,nsis
```

GitHub Actions (`.github/workflows/build.yml`) also automatically tests every commit and builds Windows 11 `.msi` and NSIS `.exe` installer artifacts on `windows-latest`.