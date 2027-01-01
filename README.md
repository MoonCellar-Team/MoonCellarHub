<p align="center">
  <img src="assets/app-icon.png" width="112" alt="MoonCellarHub icon">
</p>

<h1 align="center">MoonCellarHub</h1>

<p align="center">
  Desktop &amp; TV game launcher manager for <b>Linux</b> and <b>Steam Deck</b>, by MoonCellar Team.<br>
  <a href="https://github.com/MoonCellar-Team/MoonCellarHub/releases"><b>Download</b></a> ·
  <a href="docs/README.md"><b>User Guides</b></a> ·
  <a href="docs/tv-gamepad-mode.md"><b>TV / Gamepad Mode</b></a> ·
  <a href="docs/architecture.md"><b>Architecture</b></a>
</p>

<p align="center">
  <a href="https://github.com/MoonCellar-Team/MoonCellarHub/releases"><img src="https://img.shields.io/github/v/release/MoonCellar-Team/MoonCellarHub?style=flat-square&color=6951ee" alt="Release"></a>
  <a href="https://github.com/MoonCellar-Team/MoonCellarHub/releases"><img src="https://img.shields.io/badge/platform-Linux%20%7C%20Steam%20Deck-212731?style=flat-square" alt="Platform"></a>
  <a href="apps/mooncellarhub-tauri"><img src="https://img.shields.io/badge/Tauri%202%20%2B%20Rust%20%2B%20React-6951ee?style=flat-square" alt="Stack"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MoonCellar%201.0-374151?style=flat-square" alt="License"></a>
</p>

Configure a game once — **UMU / Proton**, **Wine**, **Legendary (Epic Games)**, **RetroArch**, standalone emulators (**PCSX2**, **Dolphin**, **RPCS3**, **Eden**, **DuckStation**, **PPSSPP**), or native **Linux** — and launch it from MoonCellarHub, standalone shell scripts, your desktop menu, or **Steam** with synced artwork. Built on a shared Rust core (`crates/mooncellarhub-core`) and a **Tauri 2 + React 19** UI powered by [`mooncellar-ui-kit`](https://github.com/MoonCellar-Team/mooncellar-ui-kit).

<p align="center">
  <img src="docs/screenshots/launchers.png" width="100%" alt="MoonCellarHub Launchers">
</p>
<p align="center">
  <img src="docs/screenshots/tv-mode.png" width="49%" alt="TV and Gamepad Mode">
  <img src="docs/screenshots/editor.png" width="49%" alt="Unified Launcher Editor">
  <img src="docs/screenshots/downloads.png" width="49%" alt="Unified Download Manager">
  <img src="docs/screenshots/wine.png" width="49%" alt="Wine, Proton, and UMU Management">
</p>

## Features

<details>
<summary><b>Launchers &amp; Library</b></summary>

- **List**, **Posters**, and **Banners** views with card zoom control, **Favorites** section/filter, categories, and instant search.
- Live playtime tracking, **Running** badges, graceful **Stop** (with automatic `SIGKILL` escalation), and **Force kill all**.
- **Auto-reattach on restart:** games keep running if MoonCellarHub is closed or restarted, and MoonCellarHub automatically re-attaches to running games from `/proc` on next launch.
- Per-launcher **Script / Desktop / Steam** export toggles, bulk export to Steam (`MoonCellarHub` collection), and one-click **Add MoonCellarHub to Steam**.
- Built-in importers for **Lutris**, **Faugus Launcher**, **wLib**, and legacy **HLU**.

</details>

<details>
<summary><b>Unified Launcher Editor</b></summary>

- Supports all 12 launcher types (`umu`, `proton`, `wine`, `legendary`, `retroarch`, `pcsx2`, `dolphin`, `rpcs3`, `eden`, `duckstation`, `ppsspp`, `linux`) — including native and Flatpak emulators.
- Built-in **Game files** sidebar and **Disc Installer Assistant** for `.iso` / `.bin` / `.mdf` releases.
- Prefix and Proton/runner pickers, plus **UMU** `GAMEID` / `protonfixes` search modal.
- **SteamGridDB** &amp; **MoonCellar** artwork manager (icon, poster, banner, hero, logo).
- Categorized launch options with host availability checks (NTSYNC, NVAPI, GameMode, MangoHud, Gamescope, FSR, Wayland, locale), pre/post-launch commands, and live command preview.

</details>

<details>
<summary><b>TV / Gamepad Mode &amp; Steam Deck</b></summary>

- Full controller-first **TV Mode** with automatic **SteamOS Game Mode** detection and one-click Desktop/TV switching.
- Native Linux gamepad support (`gilrs`) + Web Gamepad API with context-sensitive button glyphs (`A/B/X/Y`, `LB/RB`, `LT/RT`, `R3`, `Menu`, `View`) and adaptive low-power idle polling.
- Covers the entire app: Library hero/shelf, **Quick Menu**, MoonCellar &amp; Legendary two-column browsers, Releases modal, Editor, Wine/UMU, Packages, Downloads, Logs, and Settings.

</details>

<details>
<summary><b>MoonCellar &amp; Legendary (Epic Games)</b></summary>

- **[MoonCellar](https://mooncellar.space):** browse `Playing`, `Wishlist`, and `Backlog` lists, rate games, log playthroughs, sync artwork, and scrobble live game presence (with per-launcher Private mode).
- Optional custom sources (**Jackett**, **Torrent API**, **XenForo** forums) and **Site Auth** cookie import/export (including Firefox cookie import), passed securely via `curl -K -` stdin.
- **Legendary:** two-step Epic Games login, **Installed** &amp; **Full Library** views, non-interactive install/import/move/update/verify/repair/uninstall via the Download Manager, cloud saves, update checks, and EOS overlay.

</details>

<details>
<summary><b>Wine / Proton / UMU, Packages &amp; Emulators</b></summary>

- Create and manage `win64` / `win32` Wine, Proton, and UMU prefixes; run `winecfg`/`regedit`/`wineserver -k`; run **Winetricks** (including through Proton/UMU); deploy **DXVK** / **VKD3D** (Releases or Git).
- One-click **UMU** runtime and **EAC / BattlEye** anti-cheat setup.
- **Proton** version manager (**GE-Proton**, **Proton-CachyOS**, **DW-Proton**, **Proton-Wineland**).
- **RetroArch** Libretro core catalog with **CRC32** update checks and batch updates, plus **Luxtorpeda**, **Legendary CLI**, **Winetricks**, and **aria2c** installers.

</details>

<details>
<summary><b>Unified Download Manager &amp; Desktop Integration</b></summary>

- Shared background **Download Manager** for games, Legendary, RetroArch cores, Proton/UMU, and packages — survives tab switches, shows live speed/ETA, supports cancellation and disk cleanup, and offers one-click **Create launcher**.
- **English** (default) and **Russian** UI localization, **Close to tray** with quick-launch menu, persisted window state, and live command logs.

</details>

## Download &amp; Quick Start

Download the latest Linux release from [GitHub Releases](https://github.com/MoonCellar-Team/MoonCellarHub/releases):

```bash
chmod +x MoonCellarHub_<version>_amd64.AppImage
./MoonCellarHub_<version>_amd64.AppImage
```

Also available as a standalone archive (`MoonCellarHub_<version>_amd64.tar.gz`) with `SHA256SUMS.txt`. See **[Getting Started](docs/getting-started.md)** for Steam Deck setup and first-run runtime configuration.

## User Guides

| Guide | Topics Covered |
|---|---|
| **[Getting Started](docs/getting-started.md)** | Installation (AppImage, `.tar.gz`, Steam Deck), first-time setup, system tray, data directory |
| **[Launchers &amp; Unified Editor](docs/launchers-and-editor.md)** | Views, favorites, running-game tracking, all 10 launcher types, UMU fixes, artwork, launch options |
| **[TV / Gamepad Mode](docs/tv-gamepad-mode.md)** | Controller mapping, SteamOS auto-detect, Quick Menu, Steam Deck tips |
| **[Wine, Proton &amp; UMU](docs/wine-proton-umu.md)** | Prefixes, Winetricks, DXVK/VKD3D, custom runners, EAC/BattlEye |
| **[Packages, Emulators &amp; Downloads](docs/packages-and-emulators.md)** | Proton builds, RetroArch CRC32 core updates, Flatpak emulators, Download Manager |
| **[MoonCellar &amp; Legendary](docs/mooncellar-and-legendary.md)** | MoonCellar lists, presence scrobbling, custom sources, Epic Games via Legendary |
| **[Steam Export &amp; Imports](docs/steam-and-imports.md)** | Script/Desktop/Steam exports, bulk export, Lutris/Faugus/wLib/HLU importers |

## Reference &amp; Development

<details>
<summary><b>Data directory &amp; environment variables</b></summary>

MoonCellarHub stores its data under `~/.local/share/MoonCellarHub/`:

```text
~/.local/share/MoonCellarHub/
├── launchers.json        # Configured launchers
├── prefixes.json         # Wine / Proton / UMU prefixes
├── runners.json          # Wine / Proton runners
├── settings.json         # Launch options catalog (updatable)
├── packages.json         # Package definitions (updatable)
├── app_config.json       # UI preferences, language, playtime, default executables
├── mooncellar.json       # MoonCellar integration & custom sources
├── site-auth.json        # Optional site-auth cookies
├── Artwork/ Icons/       # Synced poster, banner, hero, logo, and icon assets
├── Scripts/<category>/   # Generated .sh launch scripts
├── Downloads/ Packages/  # Managed downloads & extracted packages
└── Cache/ .history/ .logs/ .proton/
```

Desktop menu entries are written to `~/.local/share/applications/MoonCellarHub/` and `~/.local/share/applications/MoonCellarHub.desktop`.

- `MOONCELLARHUB_DATA_DIR` — override `~/.local/share/MoonCellarHub` (desktop menu entries stay isolated inside this directory when overridden).
- `MOONCELLARHUB_EXEC` — executable path written into `MoonCellarHub.desktop` (defaults to the running binary).
- `MOONCELLARHUB_SGDB_TOKEN` — custom SteamGridDB API token.

</details>

<details>
<summary><b>Building from source</b></summary>

**Prerequisites:** Rust (stable `>= 1.80`), Bun, and Linux Tauri 2 + gamepad dev libraries:
`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libssl-dev`, `libudev-dev`, `libxdo-dev`.

```bash
git clone --recurse-submodules https://github.com/MoonCellar-Team/MoonCellarHub.git
cd MoonCellarHub

# Rust core tests
cargo test --workspace

# Tauri 2 frontend & app
cd apps/mooncellarhub-tauri
bun install
bun run build
bunx tauri dev
```

</details>

<details>
<summary><b>Packaging &amp; releases</b></summary>

**Local AppImage build** (via Podman `localhost/mooncellar-tauri-build:latest`):

```bash
bash packaging/appimage/build.sh
# -> dist/MoonCellarHub_<version>_amd64.AppImage
```

**Automated GitHub Releases:** pushing a version tag matching `v*` (for example `v0.9.0`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which runs `cargo test --workspace`, builds the Tauri 2 Linux bundle, and publishes `AppImage`, `.tar.gz`, and `SHA256SUMS.txt`.

</details>

## License

MoonCellarHub is licensed under the **MoonCellar Source-Available License, Version 1.0** — see [LICENSE](LICENSE) for full terms.

The `MoonCellar` and `MoonCellarHub` names and branding belong to the copyright holders (`MoonCellar-Team`). Versions published prior to the license change remain available under GPL-3.0.
