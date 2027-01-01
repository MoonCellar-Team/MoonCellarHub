# MoonCellarHub — Project Rules

## Language
- Keep the **repository** (documentation, README, code comments, commit messages, PRs, scripts, metadata, and Rust backend errors) in **English**.
- The **application UI** defaults to **English** (`DEFAULT_LOCALE = "en"`) and supports localization via `apps/mooncellarhub-tauri/src/lib/i18n.tsx` (`en`, `ru`). Do not hardcode Russian (or other non-English) strings in components, dialogs, or Rust backend errors — add localized strings through `i18n.tsx`.

## Branding
- Always spell the brand strictly as **`MoonCellar`** and **`MoonCellarHub`** (capital `M`, `C`, and `H`) in UI, titles, copy, metadata, docs, and logos.
- Lowercase is allowed only for technical identifiers, paths, and package/crate names (`mooncellarhub-*`, `space.mooncellar.mooncellarhub`).

## Engineering Notes
- **External processes in AppImage:** Always apply `mooncellarhub_core::shell::clean_host_command(&mut cmd)` (or use `shell::run` / `shell::run_streaming` / `shell::run_program_streaming`) when spawning host binaries (`curl`, `bash`, `sh`, `git`, `tar`, `python3`/`umu-run`, `wine`, clipboard tools, game launchers) so `$APPDIR`-scoped entries in `LD_LIBRARY_PATH`, `PYTHONHOME`, and GTK/GLib env vars are stripped and host libraries (e.g. system `libcrypto.so.3`) resolve properly.
- **Unified Download Manager:** Every download, installation, and update in MoonCellarHub (games, Legendary, RetroArch cores, Proton/UMU, Luxtorpeda, Git/Release packages, tools, DXVK/VKD3D, settings catalog, etc.) **must** go through `DownloadManager` (`apps/mooncellarhub-tauri/src-tauri/src/download_manager.rs`) via `start`, `start_legendary`, or `start_managed_job`. Never run downloads or updates as page-scoped requests or blocking `runTask` calls: managed jobs run in the background, survive tab/view switches, stream live progress to `mooncellarhub-downloads`, support cancellation, and emit `mooncellarhub-state-changed` on completion so the UI refreshes automatically.
- **Launcher Settings Audit for New Launcher Types:** Whenever adding a new launcher type (emulator, storefront, streaming client, Flatpak app, etc.), always audit the launch settings catalog (`crates/mooncellarhub-core/src/settings.rs`, `apps/mooncellarhub-tauri/src/types.ts`, and `EditorPage.tsx`):
  1. Decide which existing options apply and which must be excluded via `limitation.launcher` / `limitation.video` / `limitation.file` or runner/runtime context rules.
  2. Verify command generation (`crates/mooncellarhub-core/src/command.rs`) — argument placement (`Add arguments`), `preLaunch`/`postLaunch`, and Flatpak `--env=` forwarding when applicable.
  3. Identify useful launcher-specific options to add to the built-in catalog (with proper limitations and `en`/`ru` i18n labels) and exclude obsolete or no-op options.
- **Dual UI Layouts (Desktop + TV / Gamepad Mode):** MoonCellarHub ships **two first-class UI layouts** — **Desktop** and **TV / Gamepad mode** (e.g. `GameDetailModal` Desktop vs TV branches, `LaunchersPage` vs `TvLaunchersView`, `MoonCellarPage` vs `TvMoonCellarView`, `TvTwoPane`, `data-mc-focusable` / `mch-tv-focusable`, and footer button hints). Every UI feature, modal, panel, or task specification **must** account for and implement both Desktop and TV/gamepad layouts with full D-pad/controller navigation — never Desktop-only.
- **Checks:**
  - Rust workspace: `cargo test --workspace`
  - Tauri frontend: `cd apps/mooncellarhub-tauri && bun run build`
  - Tauri AppImage (Linux): `bash packaging/appimage/build.sh` (delegates to `apps/mooncellarhub-tauri/tools/linux-dist/build.sh` via `podman`).

## UI Kit (`vendor/mooncellar-ui-kit`)
- Shared Tauri UI components, tokens, and brand logos live in the standalone repository **`MoonCellar-Team/mooncellar-ui-kit`** (`tauri-ui/src`), mounted here as a git submodule at `vendor/mooncellar-ui-kit` and re-exported through `apps/mooncellarhub-tauri/src/mooncellar-ui.ts`.
- **Never commit local forks or direct edits inside `vendor/mooncellar-ui-kit` without pushing upstream first:** make all UI kit changes in `MoonCellar-Team/mooncellar-ui-kit`, run `bun scripts/sync.ts --check`, bump SemVer (`package.json` + `CHANGELOG.md` + `vX.Y.Z` tag on release), and push to `main`.
- **Updating the submodule version here:**
  1. Update to latest `main` (`git submodule update --remote vendor/mooncellar-ui-kit`) or pin a release tag (`git -C vendor/mooncellar-ui-kit fetch --tags && git -C vendor/mooncellar-ui-kit checkout vX.Y.Z`).
  2. Verify the Tauri frontend builds: `cd apps/mooncellarhub-tauri && bun run build`.
  3. Commit the updated `vendor/mooncellar-ui-kit` submodule pointer.

## Plan

- **The plan of this project lives in the MoonCellar status hub
  (https://status.mooncellar.space/mooncellarhub), not in the repository: read it from there
  every time — `node .claude/hub/tasks.mjs list`, or `/task` — never from memory or a
  file.** People take and finish tasks on the site, agents with `/task`; a task found on the way
  goes in with `node .claude/hub/tasks.mjs add <section> "<task>"`.
- **Each machine connects once with `/hub`** and gets a token of its own (Manage projects → Tokens
  in the hub revokes it). Never print the token or copy it anywhere: only the scripts read it.
- **`.claude/hub/` is the hub connector, downloaded from the hub (Manage projects → Hub connector):
  never edit its files.** To update it, unpack a fresh `hub-connector.zip` over the repository root;
  it replaces `.claude/hub/` and `/hub-init` and leaves `/hub`, `/task` and
  `.claude/status-hub.json` alone.
