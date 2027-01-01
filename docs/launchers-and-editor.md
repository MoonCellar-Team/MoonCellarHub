# Launchers & Unified Editor

The **Launchers** tab is your central game library, and the **Unified Editor** is where every game's runtime, files, artwork, and launch options are configured.

![MoonCellarHub Launchers](screenshots/launchers.png)

## Managing Your Library

### Views, Filtering & Favorites

- **Three view modes:** switch between **List**, **Posters** (2:3 vertical cards), and **Banners** (wide cards). In Posters and Banners views, use the **zoom slider** to adjust card density.
- **Favorites:** click the heart icon on any game to pin it to the collapsible **Favorites** section at the top, or toggle **Favorites only** to filter the view.
- **Categories & Search:** filter by category tabs or search instantly by game name, launcher type (`umu`, `proton`, `pcsx2`, etc.), or category.

### Running Games, Playtime & Stopping

- Clicking **Play** launches the game in its own Unix process group tagged with `MOONCELLARHUB_RUN_ID` and `MOONCELLARHUB_LAUNCHER`.
- While a game is running, its card displays a **Running** badge and live playtime counter. Playtime is persisted periodically and on exit.
- **Re-attach after restart:** if you close and reopen MoonCellarHub while a game is still running, MoonCellarHub automatically detects the running process in `/proc` and restores the **Running** indicator, **Stop** button, playtime tracking, and MoonCellar presence.
- **Stop vs. Force kill:**
  - Clicking **Stop** sends `SIGTERM` to the game's process group and escalates to `SIGKILL` after a 3-second grace period if processes ignore termination (common with Wine/Proton). Clicking **Stop** a second time sends `SIGKILL` immediately.
  - **Force kill all** (top-right red button) terminates every running launcher and any orphaned MoonCellarHub-tagged processes.

## Unified Launcher Editor

Click **New launcher** or the **Edit** icon on any game to open the Unified Editor.

![Unified Launcher Editor](screenshots/editor.png)

### Supported Launcher Types

| Type | Best For | Key Fields |
|---|---|---|
| `umu` | Modern Windows games via **UMU + Proton** (recommended) | Executable, Prefix, Proton build, `GAMEID` (`protonfixes`), Store, optional Steam Runtime |
| `proton` | Windows games via standalone Steam Proton | Executable, Prefix, Proton build |
| `wine` | Classic Windows games / custom Wine builds | Executable, Prefix, Wine runner |
| `legendary` | Epic Games Store titles | Epic App ID, Prefix, Runner (`umu` / `proton` / `wine`) |
| `linux` | Native Linux binaries & scripts | Executable, optional Working Directory |
| `retroarch` | Retro consoles via Libretro cores | Libretro core (`.so`), ROM path |
| `pcsx2` | PlayStation 2 | ROM / ISO / CHD path, optional emulator override |
| `dolphin` | GameCube & Wii | ROM / RVZ / ISO path, optional emulator override |
| `rpcs3` | PlayStation 3 | `EBOOT.BIN` / game path, optional emulator override |
| `eden` | Nintendo Switch | ROM path, optional emulator override |
| `duckstation` | PlayStation (PS1) | ROM / CHD / CUE / ISO path, optional emulator override |
| `ppsspp` | PlayStation Portable (PSP) | ROM / ISO / CSO / PBP path, optional emulator override |

### Game Files Sidebar & Disc Installer Assistant

- The **Game files** sidebar lets you browse the game's installation folder, switch between **Launchable** executables and **All files**, and pick the main executable in one click without typing paths.
- If a folder contains optical disc images (`.iso`, `.bin`/`.cue`, `.mdf`/`.mds`) or a separate crack directory, the built-in **Disc Installer Assistant** automatically offers to prepare/extract the disc image, launch the Windows installer inside the selected prefix, and apply files with automatic backups.

### UMU `GAMEID` & `protonfixes`

For `umu` launchers, click **Find fix** next to `GAMEID` to search the UMU database by game title. Selecting an entry fills in `GAMEID` (e.g., `umu-1091500`) and `STORE` so `umu-run` automatically applies community `protonfixes` (DLL overrides, codecs, workarounds) on launch.

### Artwork Tab

Manage all five artwork slots from one place:
- **Icon**, **Poster** (2:3), **Banner** (grid), **Hero**, and **Logo**.
- Fetch artwork directly from **SteamGridDB** or your linked **MoonCellar** entry, paste an image URL, or pick a local file.
- Synced artwork is reused automatically in MoonCellarHub views, `.desktop` menu entries, and Steam non-Steam shortcuts.

### Launch Options & Command Preview

- Open the **Options** tab to toggle built-in environment variables and wrappers grouped by category:
  - **Performance & Sync:** NTSYNC, NVAPI / DLSS, Feral GameMode, Esync/Fsync.
  - **HUD & Display:** MangoHud, Gamescope, AMD FSR, Proton Wayland driver.
  - **Compatibility & Locale:** `LC_ALL`, custom arguments, pre-launch / post-launch shell commands.
- MoonCellarHub automatically checks which host tools (`gamemoderun`, `mangohud`, `gamescope`, `flatpak`, etc.) and GPU features are available on your system, and filters options relevant to the selected launcher type.
- Scroll down to inspect the **live command preview** before saving or launching.
