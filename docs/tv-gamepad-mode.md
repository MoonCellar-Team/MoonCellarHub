# TV / Gamepad Mode & Steam Deck

MoonCellarHub includes a full **TV / Gamepad Mode** designed for couch play, handheld PCs, and **Steam Deck Game Mode**.

![MoonCellarHub TV Mode](screenshots/tv-mode.png)

## Switching Between Desktop and TV Mode

- **Automatic on Steam Deck:** when launched inside SteamOS Game Mode, MoonCellarHub starts in TV Mode automatically.
- **Manual toggle:**
  - In **Desktop Mode**, click **TV Mode** in the top-right header.
  - In **TV Mode**, open the **Quick Menu** (`View` / `Select`) and choose **Switch to Desktop Mode**.
- Your preference (`Auto`, `Desktop`, or `TV`) is persisted in local settings and can also be changed in **Settings**.

## Controller Mapping

MoonCellarHub supports both native Linux gamepads via `gilrs` and browser Gamepad API devices, displaying button glyphs in the bottom HUD bar.

| Input | Action |
|---|---|
| **D-Pad / Left Stick** | Navigate cards, lists, tabs, and dialog controls |
| **A** (`Enter`) | Play selected game / confirm / open item |
| **B** (`Esc`) | Go back / close modal or drawer |
| **X** | Edit selected launcher / secondary action (context-dependent, shown in HUD) |
| **Y** | Toggle Favorite / secondary action (context-dependent, shown in HUD) |
| **LB / RB** | Switch main sections (**Launchers**, **MoonCellar**, **Legendary**, **Wine / UMU**, **Packages**) |
| **LT / RT** | Switch categories or sub-tabs inside the active section |
| **R3** (Right Stick click) | Cycle library layout (**Posters 2:3** → **Banners** → **List**) |
| **Menu** (`Start`) | Open contextual Actions drawer for the selected game |
| **View** (`Select`) | Open **Quick Menu** (Downloads, Logs, Settings, Running games, Desktop Mode toggle, Quit) |

> **Tip:** The bottom HUD bar always updates to reflect the exact actions available in the current screen or modal.

## Views Adapted for TV Mode

Every major area of MoonCellarHub works without a mouse or keyboard:

- **Launchers:** hero banner for the focused game + scrollable Posters/Banners/List shelf + **Actions** drawer (Play/Stop, Edit, Export, Delete).
- **MoonCellar:** two-column catalog browser with hero banner, source tabs (`LT`/`RT`), and a gamepad-friendly **Releases** modal for searching and starting downloads.
- **Legendary:** two-column Epic Games library with install, update, verify, cloud saves, and uninstall actions.
- **Wine / UMU & Packages:** sidebar-driven prefix/runner management, Proton builds, UMU runtime, and RetroArch core updates.
- **Quick Menu:** shows live badges for active downloads, running games, and available package updates, and lets you jump straight to **Downloads**, **Logs**, or **Settings**.

## Steam Deck Tips

- Use **Launchers → Export → Add MoonCellarHub to Steam** once from Desktop Mode so Steam gets high-resolution artwork and launches the AppImage cleanly.
- In Steam's controller configuration for MoonCellarHub, the standard **Gamepad with Mouse Trackpad** template works out of the box — you get full D-pad/stick navigation plus trackpad fallback whenever a game's own launcher pops up.
- Gamepad polling automatically drops to a low-power idle rate when no controller input is active, saving battery on handhelds.
