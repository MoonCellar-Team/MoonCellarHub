# Getting Started

This guide covers installing MoonCellarHub on Linux desktops and Steam Deck, setting up your first runtimes, and understanding where MoonCellarHub stores its data.

## Installation

Download the latest release from [GitHub Releases](https://github.com/MoonCellar-Team/MoonCellarHub/releases):

### AppImage (Recommended)

```bash
chmod +x MoonCellarHub_<version>_amd64.AppImage
./MoonCellarHub_<version>_amd64.AppImage
```

AppImages are self-contained and work across Arch, SteamOS, Fedora, Ubuntu, Debian, and other modern Linux distributions. When launching external tools (`wine`, `umu-run`, `git`, `curl`, emulators), MoonCellarHub automatically cleans AppImage-scoped library paths so host libraries resolve cleanly.

### Standalone Archive (`.tar.gz`)

```bash
tar -xzf MoonCellarHub_<version>_amd64.tar.gz
cd MoonCellarHub_<version>_amd64
./mooncellarhub-tauri
```

### Steam Deck (Game Mode)

1. Download the AppImage in **Desktop Mode** and place it in a permanent location (for example `~/Applications/MoonCellarHub.AppImage`).
2. Mark it executable (`chmod +x`) and launch it once.
3. Open **Launchers → Export → Add MoonCellarHub to Steam** (this adds MoonCellarHub as a non-Steam shortcut complete with icon, poster, hero, and logo artwork).
4. Return to **Game Mode** and launch **MoonCellarHub** — it automatically detects SteamOS Game Mode and opens in **[TV / Gamepad Mode](tv-gamepad-mode.md)**.

## First-Time Setup Checklist

1. **Choose your language** in **Settings** (`English` is the default; `Russian` is also supported).
2. **Install UMU & Proton** (for Windows games):
   - Open **Packages → UMU & Anti-Cheat** and install `umu-run` plus the **EAC / BattlEye** runtime if you play games with anti-cheat.
   - Open **Packages → Proton** and install a build such as **GE-Proton** or **Proton-CachyOS**.
3. **Install optional tools** in **Packages → Tools** as needed:
   - **Legendary CLI** (for Epic Games library management),
   - **Winetricks** (for installing Windows DLLs/fonts into prefixes),
   - **Luxtorpeda** (for running classic Steam games via native Linux engines),
   - **aria2c** (for multi-connection HTTP/torrent downloads).
4. **Configure default emulator executables** in **Settings** if you use Flatpak or custom paths for PCSX2, Dolphin, RPCS3, Eden, DuckStation, PPSSPP, or RetroArch.
5. **Import existing libraries** (optional): open **Launchers → Import** to import launchers from **Lutris**, **Faugus Launcher**, **wLib**, or legacy **HLU**.

## System Tray & Background Behavior

- Enable **Close to tray** in **Settings** to keep MoonCellarHub running quietly in the system tray when you close the window.
- Right-clicking the tray icon gives quick access to your recently played launchers, language toggle, and clean exit.
- Closing or restarting MoonCellarHub **does not terminate running games**: they run in their own process group, accumulated playtime is flushed before exit, and when MoonCellarHub starts again it automatically re-attaches to still-running games from `/proc`.

## Data Directory & Environment Variables

All configuration, artwork, scripts, and managed downloads live under `~/.local/share/MoonCellarHub/`:

| Path | Contents |
|---|---|
| `launchers.json` | Configured game launchers and launch options |
| `prefixes.json`, `runners.json` | Registered Wine / Proton / UMU prefixes and runners |
| `settings.json`, `packages.json` | Updatable launch-option and package catalogs |
| `app_config.json` | UI preferences, language, playtime, window state, default executables |
| `mooncellar.json`, `site-auth.json` | MoonCellar integration settings, custom sources, optional site-auth cookies |
| `Artwork/`, `Icons/` | Cached poster, banner, hero, logo, and icon assets |
| `Scripts/<category>/` | Generated standalone `.sh` launch scripts |
| `Downloads/`, `Packages/` | Managed downloads and built/extracted packages |

Desktop menu entries are written to `~/.local/share/applications/MoonCellarHub/` and `~/.local/share/applications/MoonCellarHub.desktop`.

### Environment Variables

| Variable | Effect |
|---|---|
| `MOONCELLARHUB_DATA_DIR` | Override `~/.local/share/MoonCellarHub` (desktop menu files stay isolated inside this directory when set). |
| `MOONCELLARHUB_EXEC` | Executable path written into `MoonCellarHub.desktop` (defaults to the running binary). |
| `MOONCELLARHUB_SGDB_TOKEN` | Use a custom SteamGridDB API token for artwork search. |
