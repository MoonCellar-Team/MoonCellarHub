# MoonCellarHub

Desktop game launcher manager for Linux supporting **Wine**, **Proton / UMU**, **Legendary (Epic Games)**, **RetroArch**, and native **Linux** games.

MoonCellarHub is built on a shared Rust core (`crates/mooncellarhub-core`) with a **Tauri 2 + React + TypeScript** desktop interface styled with the MoonCellar design system (`apps/mooncellarhub-tauri`), plus a legacy `egui` frontend (`crates/mooncellarhub-gui`).

## Overview

Describe a game once — its launcher type (`wine`, `proton`, `legendary`, `retroarch`, or `linux`), executable path, prefix, runner, and launch options — and MoonCellarHub assembles the full launch command to produce:

- a standalone shell script in `~/.local/share/MoonCellarHub/Scripts/<category>/<name>.sh`;
- a `.desktop` entry with an icon in the application menu under **MoonCellarHub**;
- a ready-to-paste Steam launch options string (`%command%`).

## Features

| Section | Capabilities |
|---|---|
| **Launchers** | Searchable list of launchers across all five types, direct launch, add/edit/remove, **Import** menu (including Faugus Launcher import), and **Export** menu (scripts, desktop entries, Steam launch options) |
| **Editor** | Name, category, paths, prefix and runner selection, SteamGridDB icon lookup, **UMU** fixes database search modal, and a collapsible launch settings catalog with availability checks (files, launcher type, detected GPU) |
| **Packages** | Install or rebuild git packages (DXVK, VKD3D, Media Foundation), browse GitHub releases and install the latest versions (DXVK, VKD3D, GE-Proton, GE-Wine, Luxtorpeda), and update `settings.json` / `packages.json` from upstream |
| **Wine & Proton** | Create and remove Wine/Proton prefixes, run prefix tools (`winecfg`, `regedit`, `wineserver -k`, etc.), install **Winetricks** packages (including via Proton/UMU), deploy DXVK/VKD3D/Media Foundation, and manage runners |
| **Legendary** | Two-step Epic Games authentication, **Installed** and **Full Library** views with game banners and structured game info modals, install/import/move/update/verify/repair/uninstall, save sync, update checks, and EOS overlay |
| **Steam options** | Auto-detect Steam libraries, pick a game, build `%command%` launch strings, copy to clipboard, and install Luxtorpeda |
| **Settings & Logs** | Interface language selector (**English** default, **Russian**), close-to-tray preference, system tray quick-launch menu (5 most recently launched games), persisted window size/state, gamepad navigation (`gilrs` + Web Gamepad API), and live command logs |

## Data Directory & Environment Variables

MoonCellarHub stores its data under `~/.local/share/MoonCellarHub/`:

```text
~/.local/share/MoonCellarHub/
├── launchers.json        # Configured launchers
├── prefixes.json         # Wine / Proton prefixes
├── runners.json          # Wine / Proton runners
├── settings.json         # Launch options catalog (updatable)
├── packages.json         # Package definitions (updatable)
├── MoonCellarHub.png
├── Icons/                # Downloaded game icons
├── Scripts/<category>/   # Generated .sh launch scripts
├── Packages/Releases/    # Built / extracted packages
└── .history/ .logs/ .proton/
```

Desktop menu entries are written to:

- `~/.local/share/applications/MoonCellarHub/`
- `~/.local/share/desktop-directories/mooncellarhub.directory`
- `~/.config/menus/applications-merged/mooncellarhub.menu`
- `~/.local/share/applications/MoonCellarHub.desktop`

Supported environment variables:

- `MOONCELLARHUB_DATA_DIR` — override `~/.local/share/MoonCellarHub` (desktop menu entries also stay isolated inside this directory when overridden).
- `MOONCELLARHUB_EXEC` — executable path written into `MoonCellarHub.desktop` (defaults to the running binary).
- `MOONCELLARHUB_SGDB_TOKEN` — custom SteamGridDB API token.

## Building from Source

### Prerequisites

- **Rust** (stable, `>= 1.80`)
- **Bun** (for the Tauri 2 frontend)
- Linux system libraries for Tauri 2 + gamepad support: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libssl-dev`, `libudev-dev`, `libxdo-dev`

### Rust Core & Tests

```bash
cargo test --workspace
```

### Tauri 2 App (Primary)

```bash
cd apps/mooncellarhub-tauri
bun install
bun run build                  # TypeScript check + Vite production bundle
bunx tauri dev                 # Run in development mode
bunx tauri build --bundles appimage
```

### Legacy `egui` Frontend

```bash
cargo build --release          # target/release/mooncellarhub-gui
cargo run                      # Run from source
```

## Packaging & Releases

### Local AppImage Build

```bash
./packaging/appimage/build.sh
# -> dist/MoonCellarHub_<version>_amd64.AppImage
```

By default, `packaging/appimage/build.sh` delegates to `apps/mooncellarhub-tauri/tools/linux-dist/build.sh` and builds the Tauri 2 AppImage inside the `localhost/mooncellar-tauri-build:latest` Podman image.

Pass `--egui` to build the legacy `egui` AppImage instead:

```bash
./packaging/appimage/build.sh --egui
```

### Automated GitHub Releases

Pushing a version tag matching `v*` (for example `v0.1.0`) triggers the GitHub Actions release workflow (`.github/workflows/release.yml`), which builds and publishes:

- `MoonCellarHub_<version>_amd64.AppImage`
- `MoonCellarHub_<version>_amd64.tar.gz`
- `SHA256SUMS.txt`

## License

MoonCellarHub is licensed under the **MoonCellar Source-Available License, Version 1.0** — see [LICENSE](LICENSE) for full terms.

The `MoonCellar` and `MoonCellarHub` names and branding belong to the copyright holders (`MoonCellar-Team`). Versions published prior to the license change remain available under GPL-3.0.
