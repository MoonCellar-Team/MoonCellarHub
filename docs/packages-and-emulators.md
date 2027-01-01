# Packages, Emulators & Downloads

MoonCellarHub manages runtimes, compatibility tools, emulator cores, and game downloads through a single background **Download Manager**.

![Packages](screenshots/packages.png)

## Packages & Runtimes

Open the **Packages** tab to install and update components:

- **UMU & Anti-Cheat:** install or update the built-in `umu-run` launcher and the **Easy Anti-Cheat / BattlEye** runtime components.
- **Proton:** browse and install community Proton releases (**GE-Proton**, **Proton-CachyOS**, **DW-Proton**, **Proton-Wineland**) directly into Steam's `compatibilitytools.d` directory so they are immediately usable in both MoonCellarHub and Steam.
- **Tools:** one-click installers for **Legendary CLI**, **Winetricks**, **Luxtorpeda**, and **aria2c**.
- **Catalog:** install additional Git and GitHub Release packages defined in `packages.json`.
- **RetroArch Cores:** browse the full Libretro core catalog, filter by console or installed status, check for updates via **CRC32** checksums, and update all outdated cores in a single batch.
- **Check for updates:** click **Check for updates** in the sub-bar to scan installed runtimes and tools for newer releases.

## Standalone Emulators (Native & Flatpak)

MoonCellarHub supports **RetroArch**, **PCSX2**, **Dolphin**, **RPCS3**, **Eden**, **DuckStation**, and **PPSSPP** out of the box:

- Both **native** system binaries and **Flatpak** installations (`flatpak run ...`) are detected automatically.
- When launching a Flatpak emulator, MoonCellarHub automatically forwards configured environment variables via `--env=` and exposes ROM/directory paths with `--filesystem=` flags when needed (including symlinked ROM paths).
- To override a detected emulator binary globally, open **Settings → Default launcher executables**. You can also override the emulator executable per game inside the **Unified Editor**.

## Unified Download Manager

Every download, runtime installation, core update, and Legendary operation runs in the **Download Manager** (click the download speed / icon button in the top-right header, or open **Quick Menu → Downloads** in TV Mode).

![Download Manager](screenshots/downloads.png)

- **Background execution:** downloads survive switching tabs or views and display live aggregate speed and active count in the header badge.
- **Live progress & controls:** view percentage, downloaded/total size, speed, ETA, and peer/connection count; click **Cancel** to stop an active task cleanly.
- **Post-download actions:** once a game download completes, click **Create launcher** to jump directly into the **Unified Editor** with the download folder and detected executables pre-filled, **Open folder** to inspect files, **Rescan folder**, or **Delete files** to remove it from disk.
- **Clean shutdown:** exiting MoonCellarHub automatically cancels in-flight downloads so no orphaned `aria2c`, `curl`, or `legendary` processes are left running.
