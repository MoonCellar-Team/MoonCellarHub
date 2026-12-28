const PLATFORM_SHORT_LABELS: Array<[RegExp, string]> = [
  [/^PC \(Microsoft Windows\)$/i, "PC"],
  [/^Microsoft Windows$/i, "PC"],
  [/^PlayStation 5$/i, "PS5"],
  [/^PlayStation 4$/i, "PS4"],
  [/^PlayStation 3$/i, "PS3"],
  [/^PlayStation 2$/i, "PS2"],
  [/^PlayStation$/i, "PS1"],
  [/^PlayStation Portable$/i, "PSP"],
  [/^PlayStation Vita$/i, "PS Vita"],
  [/^PlayStation VR2$/i, "PSVR2"],
  [/^PlayStation VR$/i, "PSVR"],
  [/^Nintendo Switch 2$/i, "Switch 2"],
  [/^Nintendo Switch$/i, "Switch"],
  [/^New Nintendo 3DS$/i, "New 3DS"],
  [/^Nintendo 3DS$/i, "3DS"],
  [/^Nintendo DSi$/i, "DSi"],
  [/^Nintendo DS$/i, "DS"],
  [/^Nintendo GameCube$/i, "GameCube"],
  [/^Nintendo 64$/i, "N64"],
  [/^Super Nintendo Entertainment System$/i, "SNES"],
  [/^Nintendo Entertainment System$/i, "NES"],
  [/^Game Boy Advance$/i, "GBA"],
  [/^Game Boy Color$/i, "GBC"],
  [/^Game Boy$/i, "GB"],
  [/^Xbox Series X\|S$/i, "Xbox Series"],
  [/^Xbox One$/i, "Xbox One"],
  [/^Xbox 360$/i, "Xbox 360"],
  [/^Sega Mega Drive\/Genesis$/i, "Genesis"],
  [/^Sega Saturn$/i, "Saturn"],
  [/^Sega Dreamcast$/i, "Dreamcast"],
];

export function formatPlatformShort(name: string): string {
  const trimmed = name.trim();
  for (const [pattern, short] of PLATFORM_SHORT_LABELS) {
    if (pattern.test(trimmed)) return short;
  }
  return trimmed;
}
