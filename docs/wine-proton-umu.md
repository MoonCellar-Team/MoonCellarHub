# Wine, Proton & UMU

The **Wine / UMU** section lets you create isolated Windows prefixes, run configuration utilities, install Windows dependencies with Winetricks, deploy DXVK/VKD3D, and register custom Wine or Proton runners.

![Wine / Proton / UMU](screenshots/wine.png)

## Choosing Between UMU, Proton, and Wine

| Runtime | Recommended For | Notes |
|---|---|---|
| **UMU** (`umu-run` + Proton) | Most modern Windows games (DirectX 10/11/12) | Runs Proton outside Steam inside the Steam Linux Runtime with automatic `protonfixes` via `GAMEID`. |
| **Proton** | Games where you want direct Proton invocation without UMU | Uses your installed Proton builds (GE-Proton, Proton-CachyOS, Steam Proton). |
| **Wine** | Older Windows games, 32-bit titles (`win32`), or custom Wine-Staging builds | Full control over Wine runner path, DXVK, VKD3D, and Winetricks. |

## Managing Prefixes

Switch between the **Wine**, **Proton**, and **UMU** sub-tabs at the top of the **Wine / UMU** page:

1. **Create a prefix:** enter a name and target directory (or leave the default path), choose architecture (`win64` for modern games, `win32` for legacy 32-bit titles), and click **Create prefix**.
2. **Run tools inside a prefix:** type a command (such as `winecfg`, `regedit`, `control`, `taskmgr`, or `wineserver -k`) in the command input and click **Run** on the target prefix.
3. **Run Winetricks:** enter one or more Winetricks verbs (for example `vcrun2022 d3dcompiler_47 corefonts`) and click **Winetricks** on any Wine, Proton, or UMU prefix. MoonCellarHub automatically wraps Winetricks with the appropriate Proton/UMU environment when used on a Proton/UMU prefix.
4. **Deploy DXVK / VKD3D (Wine prefixes):** select **Release** (latest stable release) or **Git (master)** at the top of the prefix list, then click **DXVK** or **VKD3D** on the prefix. The download and installation run in the background through the **Download Manager**.
5. **Remove a prefix:** click **Remove** to unregister the prefix (and delete its files when confirmed).

## Managing Runners

At the bottom of each sub-tab, you can register custom runners:

- **Wine runners:** add custom Wine binaries (for example `/usr/bin/wine` or custom staging/tkg builds).
- **Proton / UMU runners:** Proton builds installed through **Packages → Proton** or located in `~/.local/share/Steam/compatibilitytools.d` are detected automatically; you can also register additional custom Proton directories here.

## Anti-Cheat Runtimes (EAC & BattlEye)

If you play online games using **Easy Anti-Cheat** or **BattlEye** through **UMU**:

1. Open **Packages → UMU & Anti-Cheat**.
2. Install or update **EAC & BattlEye runtime**.
3. MoonCellarHub automatically wires `PROTON_EAC_RUNTIME` and `PROTON_BATTLEYE_RUNTIME` when launching UMU games.
