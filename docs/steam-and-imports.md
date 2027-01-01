# Steam Export & Library Imports

MoonCellarHub lets you configure a game once and launch it from anywhere — standalone scripts, your desktop application menu, or directly inside **Steam** — and makes migrating from other Linux game launchers effortless.

## Exporting Launchers

### Per-Launcher Export Toggles

Each launcher has three independent export checkboxes (available in the **Export** popover on any game card):

| Target | What Gets Created |
|---|---|
| **Script** | Standalone shell script in `~/.local/share/MoonCellarHub/Scripts/<category>/<name>.sh` |
| **Desktop** | `.desktop` application menu entry under the **MoonCellarHub** category with synced game icon |
| **Steam** | Non-Steam shortcut inside Steam's `shortcuts.vdf`, with synced poster, banner, hero, logo, and icon copied into Steam's `grid` folder |

Unchecking an export target cleanly removes the corresponding script, `.desktop` file, or Steam shortcut.

### Bulk Steam Export

Open **Launchers → Export → Export to Steam** to export multiple launchers at once:

- Choose the target Steam account (auto-detected from `~/.local/share/Steam/userdata/`).
- Exported shortcuts are tagged under the **`MoonCellarHub`** Steam collection for easy filtering in Steam Desktop and Steam Deck Game Mode.
- **Note:** Steam reads `shortcuts.vdf` on startup — restart Steam after exporting or removing shortcuts for changes to appear.

### Add MoonCellarHub Itself to Steam

Click **Launchers → Export → Add MoonCellarHub to Steam** to register MoonCellarHub itself as a non-Steam app with full official branding artwork (poster, hero, logo, icon). This is the fastest way to run MoonCellarHub inside **Steam Deck Game Mode**.

## Importing Existing Libraries

Open **Launchers → Import** to import games from other Linux launcher managers without recreating prefixes or losing playtime:

| Source | What Is Imported |
|---|---|
| **Lutris** | Games, launch executables, working directories, Wine/Proton prefixes, categories, icons, and recorded playtime (with options to skip hidden or Steam-native entries) |
| **Faugus Launcher** | Configured Windows launchers, prefixes, and launch paths |
| **wLib** | Configured game entries and metadata |
| **Legacy HLU** | Launchers, Wine/Proton prefixes & runners, icons, and settings/packages catalogs |

Every importer shows a preview list first so you can select which games to import, decide whether to overwrite existing launchers with the same name, and choose whether to automatically generate launch scripts/desktop files on import.
