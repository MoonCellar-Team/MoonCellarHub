export const EMULATOR_TYPES = ["pcsx2", "retroarch", "dolphin", "eden", "rpcs3"] as const;

export type EmulatorType = (typeof EMULATOR_TYPES)[number];

export interface DefaultLauncherExecutableSpec {
  key: string;
  label: string;
  sub: string;
  placeholder: string;
  kind: "emulator" | "wine" | "proton" | "umu";
}

export const DEFAULT_LAUNCHER_EXECUTABLE_SPECS: DefaultLauncherExecutableSpec[] = [
  {
    key: "pcsx2",
    label: "PCSX2",
    sub: "PlayStation 2",
    placeholder: "pcsx2-qt / flatpak run net.pcsx2.PCSX2",
    kind: "emulator",
  },
  {
    key: "retroarch",
    label: "RetroArch",
    sub: "Libretro",
    placeholder: "retroarch / flatpak run org.libretro.RetroArch",
    kind: "emulator",
  },
  {
    key: "dolphin",
    label: "Dolphin",
    sub: "GameCube / Wii",
    placeholder: "dolphin-emu / flatpak run org.DolphinEmu.dolphin-emu",
    kind: "emulator",
  },
  {
    key: "eden",
    label: "Eden",
    sub: "Nintendo Switch",
    placeholder: "eden / flatpak run dev.eden_emu.eden",
    kind: "emulator",
  },
  {
    key: "rpcs3",
    label: "RPCS3",
    sub: "PlayStation 3",
    placeholder: "rpcs3 / flatpak run net.rpcs3.RPCS3",
    kind: "emulator",
  },
  {
    key: "wine",
    label: "Wine",
    sub: "Windows (.exe)",
    placeholder: "/usr/bin/wine",
    kind: "wine",
  },
  {
    key: "proton",
    label: "Proton",
    sub: "Windows (.exe)",
    placeholder: "/path/to/GE-Proton/proton",
    kind: "proton",
  },
  {
    key: "umu",
    label: "UMU (Proton)",
    sub: "PROTONPATH",
    placeholder: "GE-Proton / /path/to/GE-Proton",
    kind: "umu",
  },
];

export function isEmulatorType(type: string): type is EmulatorType {
  return (EMULATOR_TYPES as readonly string[]).includes(type);
}

export const LAUNCHER_TYPE_OPTIONS = [
  { value: "umu", label: "UMU (Proton)", sub: "Windows .exe via umu-run" },
  { value: "proton", label: "Proton", sub: "Windows .exe via Proton" },
  { value: "wine", label: "Wine", sub: "Windows .exe via Wine" },
  { value: "linux", label: "Linux", sub: "Native Linux binary / script" },
  { value: "pcsx2", label: "PCSX2", sub: "PlayStation 2 (.iso / .chd)" },
  { value: "retroarch", label: "RetroArch", sub: "Libretro core + ROM" },
  { value: "dolphin", label: "Dolphin", sub: "GameCube / Wii (.rvz / .iso / .wbfs)" },
  { value: "eden", label: "Eden", sub: "Nintendo Switch (.nsp / .xci)" },
  { value: "rpcs3", label: "RPCS3", sub: "PlayStation 3 (EBOOT.BIN / .iso)" },
];

export const EMULATOR_DEFAULT_BIN: Record<EmulatorType, string> = {
  pcsx2: "pcsx2-qt",
  retroarch: "retroarch",
  dolphin: "dolphin-emu",
  eden: "eden",
  rpcs3: "rpcs3",
};

export const EMULATOR_FLATPAK_ID: Record<EmulatorType, string> = {
  pcsx2: "net.pcsx2.PCSX2",
  retroarch: "org.libretro.RetroArch",
  dolphin: "org.DolphinEmu.dolphin-emu",
  eden: "dev.eden_emu.eden",
  rpcs3: "net.rpcs3.RPCS3",
};

export const EMULATOR_ROM_PLACEHOLDER: Record<EmulatorType, string> = {
  pcsx2: "/path/to/game.iso",
  retroarch: "/path/to/rom.sfc",
  dolphin: "/path/to/game.rvz",
  eden: "/path/to/game.nsp",
  rpcs3: "/path/to/PS3_GAME/USRDIR/EBOOT.BIN",
};

export function emulatorExecPlaceholderArgs(type: string): {
  bin: string;
  flatpak: string;
} {
  if (isEmulatorType(type)) {
    return {
      bin: EMULATOR_DEFAULT_BIN[type],
      flatpak: EMULATOR_FLATPAK_ID[type],
    };
  }
  return {
    bin: EMULATOR_DEFAULT_BIN.pcsx2,
    flatpak: EMULATOR_FLATPAK_ID.pcsx2,
  };
}

export function emulatorRomPlaceholder(type: string): string {
  if (isEmulatorType(type)) {
    return EMULATOR_ROM_PLACEHOLDER[type];
  }
  return "/path/to/game.iso";
}

export function defaultEmulatorExecutable(
  type: string,
  detected: Record<string, string>,
  configured?: Record<string, string>,
): string {
  if (!isEmulatorType(type)) return "";
  return configured?.[type]?.trim() || detected[type] || EMULATOR_DEFAULT_BIN[type];
}

export function inferLauncherType(filePath: string, hintText?: string): string {
  const lower = filePath.toLowerCase();
  const ctx = `${lower} ${(hintText ?? "").toLowerCase()}`;

  if (!filePath.trim() || lower.endsWith(".exe")) return "umu";
  if (lower.endsWith(".nsp") || lower.endsWith(".xci")) return "eden";
  if (
    lower.endsWith(".rvz") ||
    lower.endsWith(".wbfs") ||
    lower.endsWith(".gcm") ||
    lower.endsWith(".gcz")
  ) {
    return "dolphin";
  }
  if (lower.endsWith("eboot.bin") || lower.endsWith(".pkg")) return "rpcs3";
  if (
    lower.endsWith(".iso") ||
    lower.endsWith(".chd") ||
    lower.endsWith(".cso") ||
    lower.endsWith(".cue")
  ) {
    if (ctx.includes("playstation 3") || ctx.includes("ps3")) return "rpcs3";
    if (ctx.includes("gamecube") || ctx.includes("wii")) return "dolphin";
    if (ctx.includes("switch")) return "eden";
    return "pcsx2";
  }
  if (
    lower.endsWith(".gba") ||
    lower.endsWith(".gbc") ||
    lower.endsWith(".gb") ||
    lower.endsWith(".nds") ||
    lower.endsWith(".3ds") ||
    lower.endsWith(".sfc") ||
    lower.endsWith(".smc") ||
    lower.endsWith(".nes") ||
    lower.endsWith(".n64") ||
    lower.endsWith(".z64") ||
    lower.endsWith(".v64") ||
    lower.endsWith(".md") ||
    lower.endsWith(".gen") ||
    lower.endsWith(".sms") ||
    lower.endsWith(".gg") ||
    lower.endsWith(".pce") ||
    lower.endsWith(".pbp")
  ) {
    return "retroarch";
  }
  return "linux";
}
