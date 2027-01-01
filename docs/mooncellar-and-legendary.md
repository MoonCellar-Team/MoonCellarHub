# MoonCellar & Legendary (Epic Games)

MoonCellarHub integrates directly with **[MoonCellar](https://mooncellar.space)** for game tracking, artwork, and custom sources, and with **Legendary** for managing your Epic Games Store library.

## MoonCellar Integration

### Connecting Your Account

1. Open the **MoonCellar** tab and click **Sign in** (or configure your token in MoonCellar settings).
2. Once connected, you can browse your **Playing**, **Wishlist**, and **Backlog** lists directly inside MoonCellarHub.

### Linking Games, Playthroughs & Presence Scrobbling

- Inside the **Unified Editor → MoonCellar** tab (or from a launcher's menu), link any local launcher to its MoonCellar game entry.
- Once linked, you can:
  - **Sync artwork** (cover/poster, banner, hero) straight from MoonCellar.
  - **Rate games** and **log playthroughs** from the game's detail view.
  - **Scrobble live game presence:** when you launch a linked game, MoonCellarHub automatically sends presence heartbeats to MoonCellar so your profile reflects what you are playing.
  - **Private mode:** toggle **Private** on any individual launcher to keep its sessions off your public presence while still tracking local playtime.

### Custom Sources & Site-Auth Cookies

MoonCellarHub does not bundle hardcoded third-party sites. In **MoonCellar → Sources**, you can optionally configure your own:

- **Jackett / Torznab** endpoints,
- **Torrent API** endpoints,
- **XenForo forum** sources,
- **Download handler** (`aria2c` managed inside MoonCellarHub, or hand off magnet/torrent URIs to your system torrent client).

If a custom source requires authentication, use **Site Auth** to import cookies from Firefox or import/export a `site-auth.json` cookie bundle. Cookies and headers are passed securely via stdin (`curl -K -`), never exposed in process command-line arguments.

## Legendary (Epic Games Store)

### Setup & Sign-In

1. Make sure **Legendary CLI** is installed (**Packages → Tools → Install Legendary**).
2. Open the **Legendary** tab and follow the two-step sign-in flow:
   - Open the Epic Games login link in your browser.
   - Copy the authorization code (or full JSON/redirect URL) and paste it into MoonCellarHub.

### Managing Your Epic Library

- Switch between **Installed** and **Full Library** views with poster/banner cards and metadata modals.
- **Install / Update / Verify / Repair / Move / Import:** all operations run non-interactively through the **Download Manager** with live progress, speed, and ETA.
- **Cloud Saves:** download or upload Epic cloud saves for supported titles.
- **EOS Overlay:** install or update the Epic Online Services overlay from the Legendary actions menu.
- **Create Launcher:** installed Legendary titles can be added to your **Launchers** library with your preferred UMU, Proton, or Wine runner and exported to Steam or your desktop menu just like any other game.
