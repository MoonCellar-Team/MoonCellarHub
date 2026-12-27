# MoonCellarHub — Project Rules

## Language
- Keep the **repository** (documentation, README, code comments, commit messages, PRs, scripts, metadata, and Rust backend errors) in **English**.
- The **application UI** defaults to **English** (`DEFAULT_LOCALE = "en"`) and supports localization via `apps/mooncellarhub-tauri/src/lib/i18n.tsx` (`en`, `ru`). Do not hardcode Russian (or other non-English) strings in components, dialogs, or Rust backend errors — add localized strings through `i18n.tsx`.

## Branding
- Always spell the brand strictly as **`MoonCellar`** and **`MoonCellarHub`** (capital `M`, `C`, and `H`) in UI, titles, copy, metadata, docs, and logos.
- Lowercase is allowed only for technical identifiers, paths, and package/crate names (`mooncellarhub-*`, `space.mooncellar.mooncellarhub`).

## Engineering Notes
- **External processes in AppImage:** Always apply `mooncellarhub_core::shell::clean_host_command(&mut cmd)` (or use `shell::run` / `shell::run_streaming` / `shell::run_program_streaming`) when spawning host binaries (`curl`, `bash`, `sh`, `git`, `tar`, `python3`/`umu-run`, `wine`, clipboard tools, game launchers) so `$APPDIR`-scoped entries in `LD_LIBRARY_PATH`, `PYTHONHOME`, and GTK/GLib env vars are stripped and host libraries (e.g. system `libcrypto.so.3`) resolve properly.
- **Checks:**
  - Rust workspace: `cargo test --workspace`
  - Tauri frontend: `cd apps/mooncellarhub-tauri && bun run build`
  - Tauri AppImage (Linux): `bash packaging/appimage/build.sh` (delegates to `apps/mooncellarhub-tauri/tools/linux-dist/build.sh` via `podman`; pass `--egui` for the legacy egui build).
