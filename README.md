# MoonCellarHub

[![Release](https://img.shields.io/github/v/release/MoonCellar-Team/MoonCellarHub?style=flat-square&color=6951ee)](https://github.com/MoonCellar-Team/MoonCellarHub/releases)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Steam%20Deck-212731?style=flat-square)](https://github.com/MoonCellar-Team/MoonCellarHub/releases)
[![Stack](https://img.shields.io/badge/Tauri%202%20%2B%20Rust%20%2B%20React-6951ee?style=flat-square)](apps/mooncellarhub-tauri)
[![License](https://img.shields.io/badge/license-MoonCellar%201.0-374151?style=flat-square)](LICENSE)

Desktop game launcher manager for **Linux** and **Steam Deck** supporting **Wine**, **Proton / UMU**, **Legendary (Epic Games)**, **RetroArch**, standalone emulators (**PCSX2**, **Dolphin**, **RPCS3**, **Eden**), native **Linux** games, and **[MoonCellar](https://mooncellar.space)** integration.

MoonCellarHub is built on a shared Rust core (`crates/mooncellarhub-core`) with a **Tauri 2 + React 19 + TypeScript** desktop interface styled with [`mooncellar-ui-kit`](https://github.com/MoonCellar-Team/mooncellar-ui-kit) (`apps/mooncellarhub-tauri`), plus a legacy `egui` frontend (`crates/mooncellarhub-gui`).

![MoonCellarHub Launchers](docs/screenshots/launchers.png)

## Overview

Configure a game once — its launcher type (`umu`, `proton`, `wine`, `legendary`, `retroarch`, `pcsx2`, `dolphin`, `rpcs3`, `eden`, or `linux`), executable or ROM path, prefix, runner, artwork, and launch options — and MoonCellarHub assembles the full launch command and exports it wherever you play:

- a standalone shell script in `~/.local/share/MoonCellarHub/Scripts/<category>/<name>.sh`;
- a `.desktop` entry with an icon in your desktop application menu under **MoonCellarHub**;
- a non-Steam shortcut directly inside **Steam** (with synced SteamGridDB / MoonCellar artwork and optional bulk export under the `MoonCellarHub` collection).

## Features

| Section | Capabilities |
|---|---|
| **Launchers** | **List**, **Posters**, and **Banners** views with zoom control; **Favorites** section and filter; categories; live playtime tracking, running-game indicators, and `Stop` / `Force kill all`; per-launcher **Script / Desktop / Steam** export toggles; bulk export to Steam and one-click *Add MoonCellarHub to Steam*; importers for **Lutris**, **Faugus Launcher**, **wLib**, and legacy **HLU** |
| **Unified Editor** | Built-in game files browser sidebar; configuration for all 10 launcher types (native & Flatpak emulators supported); prefix and Proton/runner pickers; **UMU** `GAMEID` / `protonfixes` search modal; **SteamGridDB** & **MoonCellar** artwork manager (icon, poster, banner, hero, logo); collapsible launch settings catalog with automatic availability checks (NTSYNC, NVAPI, GameMode, MangoHud, Gamescope, FSR, Wayland, locale) and live command preview |
| **MoonCellar** | Optional integration with [mooncellar.space](https://mooncellar.space): browse your `Playing`, `Wishlist`, and `Backlog` lists, rate games, log playthroughs, sync artwork, scrobble live game presence, and search custom sources / Jackett / XenForo forums with optional site-auth cookie import/export |
| **Legendary** | Two-step Epic Games authentication, **Installed** and **Full Library** views with banners and metadata modals, non-interactive install/import/move/update/verify/repair/uninstall via the Download Manager, cloud save sync, update checks, and EOS overlay |
| **Wine / Proton / UMU** | Create and remove `win64`/`win32` Wine and Proton prefixes, run prefix tools (`winecfg`, `regedit`, `wineserver -k`), run **Winetricks** (including through Proton/UMU), deploy **DXVK** / **VKD3D**, and manage Wine/Proton runners |
| **Packages** | One-click **UMU** runtime and EAC/BattlEye anti-cheat setup; **Proton** version manager (**GE-Proton**, **Proton-CachyOS**, **DW-Proton**, **Proton-Wineland**); **RetroArch** Libretro core catalog with CRC32 update checks and batch updates; **Luxtorpeda**, **Legendary CLI**, and **Winetricks** installers; Git & GitHub Releases package catalog |
| **Downloads** | Unified background **Download Manager** shared across game downloads, Legendary, RetroArch cores, Proton/UMU, and packages — survives tab switches, shows live speed/ETA, supports cancellation and disk cleanup, and offers one-click **Create launcher** on completion |
| **Settings & Gamepad** | **English** (default) and **Russian** UI localization, default emulator/runner executables, close-to-tray & system tray quick-launch menu, full **gamepad navigation** (`gilrs` + Web Gamepad API with Steam Deck-friendly button hints), persisted window state, and live command logs |

## Screenshots

### Unified Launcher Editor
![Unified Launcher Editor](docs/screenshots/editor.png)

### Wine, Proton & UMU Manager
![Wine, Proton & UMU Manager](docs/screenshots/wine.png)

### Packages & Proton Version Manager
![Packages & Proton Version Manager](docs/screenshots/packages.png)

### Unified Download Manager
![Unified Download Manager](docs/screenshots/downloads.png)

## Installation

Download the latest Linux build from [GitHub Releases](https://github.com/MoonCellar-Team/MoonCellarHub/releases):

- **`MoonCellarHub_<version>_amd64.AppImage`** — portable AppImage (`chmod +x` and run).
- **`MoonCellarHub_<version>_amd64.tar.gz`** — standalone binary archive.
- **`SHA256SUMS.txt`** — release checksums.

## Data Directory & Environment Variables

MoonCellarHub stores its data under `~/.local/share/MoonCellarHub/`:

```text
~/.local/share/MoonCellarHub/
├── launchers.json        # Configured launchers
├── prefixes.json         # Wine / Proton prefixes
├── runners.json          # Wine / Proton runners
├── settings.json         # Launch options catalog (updatable)
├── packages.json         # Package definitions (updatable)
├── app_config.json       # UI preferences, language, default executables
├── mooncellar.json       # MoonCellar integration & custom sources
├── site-auth.json        # Optional site-auth cookies
├── Artwork/              # Synced poster, banner, hero, and logo artwork
├── Icons/                # Game icons
├── Scripts/<category>/   # Generated .sh launch scripts
├── Downloads/            # Managed downloads
├── Packages/Releases/    # Built / extracted packages
├── Cache/                # Source & provider caches
└── .history/ .logs/ .proton/
```

Desktop menu entries are written to:

- `~/.local/share/applications/MoonCellarHub/`
- `~/.local/share/desktop-directories/mooncellarhub.directory`
- `~/.config/menus/applications-merged/mooncellarhub.menu`
- `~/.local/share/applications/MoonCellarHub.desktop`

Supported environment variables:

- `MOONCELLARHUB_DATA_DIR` — override `~/.local/share/MoonCellarHub` (desktop menu entries stay isolated inside this directory when overridden).
- `MOONCELLARHUB_EXEC` — executable path written into `MoonCellarHub.desktop` (defaults to the running binary).
- `MOONCELLARHUB_SGDB_TOKEN` — custom SteamGridDB API token.

## Building from Source

### Prerequisites

- **Rust** (stable, `>= 1.80`)
- **Bun** (for the Tauri 2 frontend)
- Linux system libraries for Tauri 2 + gamepad support:
  `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libssl-dev`, `libudev-dev`, `libxdo-dev`

Clone with submodules (required for `vendor/mooncellar-ui-kit`):

```bash
git clone --recurse-submodules https://github.com/MoonCellar-Team/MoonCellarHub.git
cd MoonCellarHub
```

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

Pushing a version tag matching `v*` (for example `v0.6.0`) triggers the GitHub Actions release workflow (`.github/workflows/release.yml`), which runs `cargo test --workspace`, builds the Tauri 2 Linux bundle, and publishes:

- `MoonCellarHub_<version>_amd64.AppImage`
- `MoonCellarHub_<version>_amd64.tar.gz`
- `SHA256SUMS.txt`

## License

MoonCellarHub is licensed under the **MoonCellar Source-Available License, Version 1.0** — see [LICENSE](LICENSE) for full terms.

The `MoonCellar` and `MoonCellarHub` names and branding belong to the copyright holders (`MoonCellar-Team`). Versions published prior to the license change remain available under GPL-3.0.
