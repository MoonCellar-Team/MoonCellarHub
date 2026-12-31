# MoonCellarHub Architecture

MoonCellarHub is split into a UI-agnostic Rust core crate (`crates/mooncellarhub-core`) and a Tauri 2 + React 19 + TypeScript desktop application (`apps/mooncellarhub-tauri`). Shared UI primitives, tokens, and brand assets come from the `vendor/mooncellar-ui-kit` git submodule.

```text
crates/
└── mooncellarhub-core/         # Core domain logic: storage, commands, runtimes, packages
    ├── src/
    │   ├── model.rs            # Launcher, LauncherInfo, SettingGroup, PrefixLists, ...
    │   ├── paths.rs            # HubPaths: all data, cache, and desktop integration paths
    │   ├── store.rs            # JSON persistence and sorting
    │   ├── command.rs          # Shell command builder for all launcher types
    │   ├── settings.rs         # Launch settings catalog, availability checks, merge
    │   ├── shell.rs            # Host command execution & AppImage env cleanup
    │   ├── http.rs             # HTTP client helpers
    │   ├── detect.rs           # System tools, Steam libraries, RetroArch cores, GPU
    │   ├── launcher_ops.rs     # Scripts, .desktop files, icons, playtime, scanning
    │   ├── steam_shortcuts.rs  # Steam shortcuts (VDF) and artwork sync
    │   ├── sgdb.rs             # SteamGridDB client
    │   ├── mooncellar.rs       # MoonCellar API, user library, and scrobbling
    │   ├── sources.rs          # Custom sources, release matching, download helpers
    │   ├── ddl.rs / jackett.rs / torrent_api.rs / xenforo.rs / site_auth.rs
    │   ├── packages.rs         # Git/release packages, archives, extraction
    │   ├── retroarch.rs        # RetroArch Libretro core catalog and CRC32 update checks
    │   ├── umu.rs              # UMU runtime, Proton version manager, and EAC/BattlEye
    │   ├── wine.rs             # Wine/Proton prefixes, Winetricks, DXVK/VKD3D, runners
    │   ├── legendary.rs        # Legendary CLI (Epic Games) integration
    │   ├── lutris_import.rs / faugus_import.rs / wlib_import.rs / legacy_import.rs
    │   ├── init.rs             # First-run directory layout and desktop menu setup
    │   └── update.rs           # Upstream settings.json / packages.json updates
    └── tests/                  # Integration tests against temporary HubPaths

apps/
└── mooncellarhub-tauri/
    ├── src-tauri/              # Tauri 2 Rust backend (IPC commands, tray, gamepad, downloads)
    │   └── src/
    │       ├── lib.rs          # Tauri app bootstrap, core launcher & package commands
    │       ├── artwork_cmd.rs  # SteamGridDB, launcher artwork CRUD, mchart:// protocol
    │       ├── steam_cmd.rs    # Steam shortcuts & bulk export commands
    │       ├── wine_cmd.rs     # Wine/Proton prefixes, Winetricks, DXVK/VKD3D, runners
    │       ├── legendary_cmd.rs# Legendary (Epic Games) commands
    │       ├── import_cmd.rs   # Lutris, Faugus, wLib, and legacy HLU importers
    │       ├── mooncellar_cmd.rs # MoonCellar API, catalog, and download commands
    │       ├── providers_cmd.rs# Site auth, XenForo, and torrent provider commands
    │       ├── download_manager.rs # Unified background download/install/update manager
    │       ├── process_manager.rs  # Running launcher tracking and playtime flush
    │       ├── gamepad.rs      # gilrs native gamepad bridge
    │       ├── tray.rs         # System tray quick-launch menu
    │       └── window_state.rs # Persisted window geometry and maximize state
    └── src/                    # React 19 + TypeScript UI (Vite + Bun)
        ├── App.tsx             # Top-level navigation, state sync, global modals
        ├── pages/              # Launchers, Editor, MoonCellar, Legendary, Wine, Packages, Settings, Downloads
        ├── components/         # Reusable modals, pickers, controls
        └── lib/                # Tauri IPC wrapper, i18n (en/ru), emulator helpers, gamepad focus

vendor/
└── mooncellar-ui-kit/          # Shared MoonCellar design system submodule
```

## Runtime & Data Flow

1. **Tauri IPC (`apps/mooncellarhub-tauri/src-tauri/src/lib.rs`)** exposes typed commands invoked from React via `src/lib/tauri.ts`.
2. **State synchronization**: mutations persist through `mooncellarhub-core` and emit `mooncellarhub-state-changed`, prompting the frontend to reload state.
3. **Unified Download Manager (`download_manager.rs`)**: all downloads, installs, and updates (games, Legendary, RetroArch cores, Proton/UMU, packages, tools) run as managed background jobs that survive view switches, stream progress to `mooncellarhub-downloads`, support cancellation, and trigger a state refresh on completion.
4. **Host process hygiene**: external commands spawned from an AppImage pass through `mooncellarhub_core::shell::clean_host_command` so `$APPDIR`-scoped `LD_LIBRARY_PATH`, `PYTHONHOME`, and GTK/GLib variables do not break host binaries.
5. **Isolated testing**: `HubPaths::with_root` and `MOONCELLARHUB_DATA_DIR` keep data and generated desktop entries isolated from `~/.local/share`.

## Packaging

- **AppImage**: `packaging/appimage/build.sh` delegates to `apps/mooncellarhub-tauri/tools/linux-dist/build.sh` (Podman build container).
- **Local user install**: `packaging/install.sh` builds the Tauri 2 release binary and installs it to `~/.local/bin/mooncellarhub-tauri`.
- **GitHub Releases**: `.github/workflows/release.yml` runs `cargo test --workspace`, builds the Tauri 2 AppImage and `.tar.gz`, and publishes `SHA256SUMS.txt`.
