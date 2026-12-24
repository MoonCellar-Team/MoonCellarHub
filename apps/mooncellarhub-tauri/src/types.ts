export interface NamedPath {
  name: string;
  path: string;
}

export interface PrefixLists {
  wine: NamedPath[];
  proton: NamedPath[];
}

export interface LauncherInfo {
  type: string;
  exec?: string;
  category?: string;
  prefix?: string;
  runner?: string;
  runnerType?: string;
  userPath?: string;
  savePath?: string;
  id?: string;
  executable?: string;
  core?: string;
  rom?: string;
}

export interface LauncherSetting {
  name: string;
  value: string;
}

export interface Launcher {
  name: string;
  info: LauncherInfo;
  settings: LauncherSetting[];
}

export interface SettingLimitation {
  file?: string[];
  launcher?: string[];
  video?: string[];
}

export interface SettingDef {
  name: string;
  value?: string;
  exampleValue?: string;
  defaultValue?: string;
  text: string;
  additionalText?: string;
  limitation?: SettingLimitation;
}

export interface SettingGroup {
  name: string;
  settings: SettingDef[];
}

export interface GitPackage {
  url: string;
  build_command?: string;
}

export interface ReleasePackage {
  author: string;
  git_name: string;
  extension: string;
}

export interface PackagesFile {
  git: Record<string, GitPackage>;
  release: Record<string, ReleasePackage>;
}

export interface ToolsInfo {
  steam: boolean;
  gamemoderun: boolean;
  mangohud: boolean;
  strangle: boolean;
  winetricks: boolean;
  legendary: boolean;
  retroarch: boolean;
  flatpak: boolean;
}

export interface SteamApp {
  name: string;
  appid: string;
  path: string;
  installdir: string;
}

export interface SteamWineApp {
  name: string;
  appid: string;
  path: string;
  prefix: string;
}

export interface RetroCore {
  name: string;
  path: string;
}

export interface SystemInfo {
  gpu: string;
  tools: ToolsInfo;
  steamWine: SteamWineApp[];
  steamNative: SteamApp[];
  protonBuilds: string[];
  retroCores: RetroCore[];
}

export interface AppState {
  dataDir: string;
  launchers: Launcher[];
  launcherIcons: Record<string, string>;
  settingsCatalog: SettingGroup[];
  packages: PackagesFile;
  prefixes: PrefixLists;
  runners: PrefixLists;
  system: SystemInfo;
  legendarySignedIn: boolean;
  legendaryAccountId: string | null;
  legendaryDefaultDir: string;
}

export interface ReleaseAsset {
  name: string;
  url: string;
}

export interface LegendGame {
  appName: string;
  appTitle: string;
}

export interface TrayStatus {
  available: boolean;
  closeToTray: boolean;
}

export interface SgdbGame {
  id: number;
  name: string;
}

export interface SgdbIcon {
  id: number;
  url: string;
  thumb: string;
  width: number;
  height: number;
}

export function isSettingInputBased(def: SettingDef): boolean {
  return Boolean(def.exampleValue && def.exampleValue.includes("input_value"));
}

export function isSettingAllowedFor(def: SettingDef, launcherType: string): boolean {
  const allowed = def.limitation?.launcher;
  if (!allowed || allowed.length === 0) return true;
  return allowed.includes(launcherType);
}

export function buildSettingValue(def: SettingDef, userInput?: string): string {
  const tpl = def.exampleValue || def.value || "";
  if (tpl.includes("input_value")) {
    const val = (userInput ?? def.defaultValue ?? "").trim();
    if (!val) return "";
    return tpl.replace(/input_value/g, val);
  }
  return tpl || def.defaultValue || "1";
}

export function extractSettingInput(def: SettingDef, savedValue: string): string {
  const tpl = def.exampleValue || "";
  if (!tpl.includes("input_value")) return savedValue;
  const [prefix, suffix] = tpl.split("input_value");
  let out = savedValue;
  if (prefix && out.startsWith(prefix)) out = out.slice(prefix.length);
  if (suffix && out.endsWith(suffix)) out = out.slice(0, out.length - suffix.length);
  return out;
}

export function parseMarkup(text: string): Array<{ text: string; tone?: "cyan" | "green" }> {
  const out: Array<{ text: string; tone?: "cyan" | "green" }> = [];
  const regex = /(cyan_|green_)(.*?)_end/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = regex.exec(text)) !== null) {
    if (match.index > last) {
      out.push({ text: text.slice(last, match.index) });
    }
    out.push({
      text: match[2],
      tone: match[1] === "cyan_" ? "cyan" : "green",
    });
    last = regex.lastIndex;
  }
  if (last < text.length) {
    out.push({ text: text.slice(last) });
  }
  return out;
}
