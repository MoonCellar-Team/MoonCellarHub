export interface NamedPath {
  name: string;
  path: string;
}

export interface PrefixLists {
  wine: NamedPath[];
  proton: NamedPath[];
  umu: NamedPath[];
}

export interface LauncherInfo {
  type: string;
  exec?: string;
  workingDir?: string;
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
  gameId?: string;
  store?: string;
  runtime?: string;
  preLaunch?: string;
  postLaunch?: string;
  sgdbId?: number;
  mooncellarId?: string;
  mooncellarSlug?: string;
  mooncellarName?: string;
  mooncellarPrivate?: boolean;
  favorite?: boolean;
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
  vkbasalt: boolean;
  strangle: boolean;
  gamescope: boolean;
  obsGamecapture: boolean;
  winetricks: boolean;
  legendary: boolean;
  retroarch: boolean;
  flatpak: boolean;
  umuRun: boolean;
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

export interface RetroCoreCatalogItem {
  id: string;
  filename: string;
  displayName: string;
  coreName: string;
  systemName: string;
  manufacturer: string;
  extensions: string[];
  categories: string;
  license: string;
  notes: string;
  buildDate: string;
  crc32: string;
  downloadUrl: string;
  installed: boolean;
  installedPath?: string | null;
  installedCrc32?: string | null;
  updateAvailable: boolean;
  removable: boolean;
}

export interface RetroCoreCatalog {
  arch: string;
  coresDir: string;
  infoDir: string;
  checkedAt: number;
  updatesAvailableCount: number;
  cores: RetroCoreCatalogItem[];
}

export interface RetroCoreUpdateFailure {
  id: string;
  error: string;
}

export interface RetroCoreBatchUpdateResult {
  updated: string[];
  failed: RetroCoreUpdateFailure[];
}

export interface SystemInfo {
  gpu: string;
  tools: ToolsInfo;
  steamWine: SteamWineApp[];
  steamNative: SteamApp[];
  protonBuilds: string[];
  retroCores: RetroCore[];
}

export interface CompatTool {
  name: string;
  path: string;
  source: string;
  isLatestChannel: boolean;
  removable: boolean;
}

export interface ProtonRelease {
  tag: string;
  assetName: string;
  url: string;
  installed: boolean;
}

export interface UmuStatus {
  installed: boolean;
  managed: boolean;
  umuPath: string | null;
  umuVersion: string | null;
  eacInstalled: boolean;
  beInstalled: boolean;
  componentsVersion: string | null;
  compatibilityDir: string;
  protonTools: CompatTool[];
}

export interface LegendaryStatus {
  installed: boolean;
  binaryPath: string | null;
  version: string | null;
  inPath: boolean;
  installDir: string;
  installDirInPath: boolean;
  pathHint: string | null;
}

export interface LegendaryInstallResult {
  version: string;
  binaryPath: string;
  installDir: string;
  inPath: boolean;
  pathHint: string | null;
}

export interface WinetricksStatus {
  installed: boolean;
  binaryPath: string | null;
  version: string | null;
  inPath: boolean;
  installDir: string;
  installDirInPath: boolean;
  pathHint: string | null;
}

export interface WinetricksInstallResult {
  version: string;
  binaryPath: string;
  installDir: string;
  inPath: boolean;
  pathHint: string | null;
}

export interface Aria2cStatus {
  installed: boolean;
  binaryPath: string | null;
  version: string | null;
  inPath: boolean;
  installDir: string;
  installDirInPath: boolean;
  pathHint: string | null;
}

export interface LuxtorpedaStatus {
  installed: boolean;
  path: string | null;
  version?: string | null;
  compatibilityDir: string;
}

export interface UpdateItemStatus {
  id: string;
  installed: boolean;
  installedVersion: string | null;
  latestVersion: string | null;
  updateAvailable: boolean;
  error: string | null;
}

export interface PackageUpdatesReport {
  checkedAt: number;
  umuRun: UpdateItemStatus;
  umuComponents: UpdateItemStatus;
  proton: Record<string, UpdateItemStatus>;
  luxtorpeda: UpdateItemStatus;
  legendary: UpdateItemStatus;
  winetricks: UpdateItemStatus;
  aria2c: UpdateItemStatus;
  releasePackages: Record<string, UpdateItemStatus>;
  gitPackages: Record<string, UpdateItemStatus>;
  umuUpdatesCount: number;
  protonUpdatesCount: number;
  toolsUpdatesCount: number;
  catalogUpdatesCount: number;
  totalUpdatesCount: number;
}

export interface FaugusSource {
  kind: string;
  label: string;
  dataDir: string;
  configDir: string | null;
  gamesCount: number;
  defaultRunner: string | null;
  defaultPrefix: string | null;
  hasUmuRun: boolean;
}

export interface FaugusGamePreview {
  gameid: string;
  title: string;
  runner: string;
  resolvedType: string;
  exec: string;
  prefix: string;
  category: string;
  hidden: boolean;
  isSteam: boolean;
  iconPath: string | null;
  alreadyExists: boolean;
}

export interface FaugusImportPreview {
  dataDir: string;
  configDir: string | null;
  defaultRunner: string;
  defaultPrefix: string;
  games: FaugusGamePreview[];
}

export interface FaugusImportOptions {
  dataDir: string;
  configDir: string | null;
  selectedGameids: string[];
  overwrite: boolean;
  includeHidden: boolean;
  includeSteam: boolean;
  importIcons: boolean;
  registerPrefixes: boolean;
  generateFiles: boolean;
}

export interface LutrisSource {
  kind: string;
  label: string;
  dataDir: string;
  configDir: string | null;
  gamesCount: number;
  supportedCount: number;
}

export interface LutrisGamePreview {
  id: number;
  slug: string;
  title: string;
  lutrisRunner: string;
  runnerVersion: string;
  resolvedType: string;
  supported: boolean;
  exec: string;
  workingDir: string;
  prefix: string;
  category: string;
  hidden: boolean;
  isSteam: boolean;
  playtimeSeconds: number;
  iconPath: string | null;
  alreadyExists: boolean;
}

export interface LutrisImportPreview {
  dataDir: string;
  configDir: string | null;
  games: LutrisGamePreview[];
}

export interface LutrisImportOptions {
  dataDir: string;
  configDir: string | null;
  selectedIds: number[];
  overwrite: boolean;
  includeHidden: boolean;
  includeSteam: boolean;
  importIcons: boolean;
  importPlaytime: boolean;
  registerPrefixes: boolean;
  generateFiles: boolean;
}

export interface LegacyHluSource {
  dataDir: string;
  launchersCount: number;
  winePrefixesCount: number;
  protonPrefixesCount: number;
  wineRunnersCount: number;
  protonRunnersCount: number;
  iconsCount: number;
  hasSettings: boolean;
  hasPackages: boolean;
}

export interface LegacyLauncherPreview {
  name: string;
  kind: string;
  category: string;
  exec: string;
  settingsCount: number;
  hasIcon: boolean;
  alreadyExists: boolean;
}

export interface LegacyImportPreview {
  source: LegacyHluSource;
  launchers: LegacyLauncherPreview[];
}

export interface LegacyImportOptions {
  sourceDir: string;
  selectedNames: string[];
  overwrite: boolean;
  importPrefixes: boolean;
  importRunners: boolean;
  importIcons: boolean;
  importCatalog: boolean;
  generateFiles: boolean;
}

export interface RunningLauncher {
  name: string;
  pid: number;
  startedAtUnix: number;
  basePlaytimeSeconds: number;
  stopping: boolean;
}

export interface PlaytimeUpdatedEvent {
  name: string;
  totalSeconds: number;
}

export interface ForceKillSummary {
  launchersKilled: number;
  processesSignaled: number;
}

export interface AppState {
  dataDir: string;
  language?: string;
  launchers: Launcher[];
  launcherIcons: Record<string, string>;
  launcherArtwork: Record<string, LauncherArtwork>;
  launcherExports: Record<string, LauncherExportStatus>;
  launcherPlaytime: Record<string, number>;
  defaultLauncherExecutables: Record<string, string>;
  runningLaunchers: RunningLauncher[];
  settingsCatalog: SettingGroup[];
  packages: PackagesFile;
  prefixes: PrefixLists;
  runners: PrefixLists;
  system: SystemInfo;
  legendarySignedIn: boolean;
  legendaryAccountId: string | null;
  legendaryDefaultDir: string;
  legendaryStatus: LegendaryStatus;
  winetricksStatus: WinetricksStatus;
  aria2cStatus: Aria2cStatus;
  luxtorpeda: LuxtorpedaStatus;
  umu: UmuStatus;
  faugusSources: FaugusSource[];
  lutrisSources: LutrisSource[];
  wlibSources: WlibSource[];
  legacyHlu: LegacyHluSource | null;
  steamAccounts: SteamAccount[];
}

export interface ReleaseAsset {
  name: string;
  url: string;
}

export interface LegendGame {
  appName: string;
  appTitle: string;
  bannerUrl?: string | null;
  posterUrl?: string | null;
}

export interface LegendaryUpdateInfo {
  appName: string;
  appTitle: string;
  installedVersion: string;
  availableVersion: string;
  updateAvailable: boolean;
  installSize: number;
  installPath: string;
  platform: string;
}

export interface UmuDatabaseEntry {
  title: string;
  umuId: string;
  store?: string | null;
  codename?: string | null;
  acronym?: string | null;
  exeString?: string | null;
  notes?: string | null;
}

export interface TrayStatus {
  available: boolean;
  closeToTray: boolean;
}

export interface SgdbGame {
  id: number;
  name: string;
  verified?: boolean;
}

export interface SgdbIcon {
  id: number;
  url: string;
  thumb: string;
  width: number;
  height: number;
  mime?: string;
  style?: string;
}

export type ArtworkKind = "icon" | "poster" | "banner" | "hero" | "logo";

export interface LauncherArtwork {
  icon?: string;
  poster?: string;
  banner?: string;
  hero?: string;
  logo?: string;
}

export interface ArtworkUpdateResult {
  artwork: LauncherArtwork;
  iconDataUrl?: string | null;
}

export interface SgdbDownloadAllResult {
  artwork: LauncherArtwork;
  downloaded: ArtworkKind[];
  iconDataUrl?: string;
}

export interface SteamAccount {
  id: string;
  personaName?: string | null;
  accountName?: string | null;
  mostRecent: boolean;
  userdataDir: string;
  isFlatpak: boolean;
}

export interface SteamShortcutStatus {
  accountId: string;
  appId: number;
  present: boolean;
}

export interface AddToSteamOptions {
  accountId?: string;
  downloadSgdb: boolean;
  overwriteArtwork: boolean;
  sgdbGameId?: number;
}

export interface AddToSteamResult {
  accountId: string;
  accountLabel: string;
  appId: number;
  updatedExisting: boolean;
  sgdbGameId?: number | null;
  installedArtworks: ArtworkKind[];
  downloadedArtworks: ArtworkKind[];
}

export interface AddToSteamResponse {
  result: AddToSteamResult;
  artwork: LauncherArtwork;
  iconDataUrl?: string | null;
}

export interface AddAllToSteamOptions {
  accountId?: string;
  downloadSgdb: boolean;
  overwriteArtwork: boolean;
  skipSteamLaunchers: boolean;
}

export interface AddAllToSteamResult {
  accountId: string;
  accountLabel: string;
  added: number;
  updated: number;
  skipped: number;
  artworksInstalled: number;
  failed: string[];
}

export interface LauncherExportStatus {
  steam: boolean;
  desktop: boolean;
  script: boolean;
}

export function isSettingInputBased(def: SettingDef): boolean {
  return Boolean(def.exampleValue && def.exampleValue.includes("input_value"));
}

export interface SettingAvailabilityCtx {
  launcherType: string;
  runnerType?: string;
  runtime?: string;
  runner?: string;
  gpu?: string;
  tools?: ToolsInfo;
}

function isFileLimitationMet(paths: string[], tools?: ToolsInfo): boolean {
  if (!tools || paths.length === 0) return true;
  let matchedKnownTool = false;
  for (const raw of paths) {
    const lower = raw.toLowerCase();
    if (lower.includes("gamemoderun")) {
      matchedKnownTool = true;
      if (tools.gamemoderun) return true;
    } else if (lower.includes("mangohud")) {
      matchedKnownTool = true;
      if (tools.mangohud) return true;
    } else if (lower.includes("vkbasalt")) {
      matchedKnownTool = true;
      if (tools.vkbasalt) return true;
    } else if (lower.includes("strangle")) {
      matchedKnownTool = true;
      if (tools.strangle) return true;
    } else if (lower.includes("gamescope")) {
      matchedKnownTool = true;
      if (tools.gamescope) return true;
    } else if (lower.includes("obs-gamecapture")) {
      matchedKnownTool = true;
      if (tools.obsGamecapture) return true;
    }
  }
  return !matchedKnownTool;
}

export function isSettingAllowedFor(
  def: SettingDef,
  ctx: SettingAvailabilityCtx,
): boolean {
  const isUmuNative = ctx.launcherType === "umu" && Boolean(ctx.runtime?.trim());
  const isUmuRunner = ctx.launcherType === "umu" || ctx.runnerType === "umu";
  const isWineland =
    isUmuRunner &&
    !isUmuNative &&
    Boolean(ctx.runner?.toLowerCase().includes("wineland"));

  if (isWineland && def.name === "Enable Wayland") return false;
  if (def.name === "Enable virtual desktop" && ctx.launcherType !== "wine") return false;
  if (def.name === "Enable EasyAntiCheat" && isUmuRunner) return false;

  const limitation = def.limitation;
  if (!limitation) return true;

  if (limitation.file && limitation.file.length > 0) {
    if (!isFileLimitationMet(limitation.file, ctx.tools)) return false;
  }

  if (limitation.launcher && limitation.launcher.length > 0) {
    const current: string[] = [];
    if (isUmuNative) {
      current.push("umu-native");
    } else {
      if (ctx.launcherType) current.push(ctx.launcherType);
      if (ctx.runnerType && !current.includes(ctx.runnerType)) {
        current.push(ctx.runnerType);
      }
      if (current.includes("umu") && !current.includes("proton")) {
        current.push("proton");
      }
    }
    if (!limitation.launcher.some((item) => current.includes(item))) return false;
  }

  if (limitation.video && limitation.video.length > 0) {
    const gpu = (ctx.gpu ?? "").toLowerCase();
    if (!limitation.video.some((item) => gpu.includes(item.toLowerCase()))) {
      return false;
    }
  }

  return true;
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

export type SourceKind =
  | "url"
  | "file"
  | "xenforo"
  | "torrentApi"
  | "internetArchive"
  | "httpIndex"
  | "browserSearch";
export type TorrentHandler = "system" | "aria2c";

export interface MoonCellarAccount {
  id: string;
  userName: string;
  avatar?: string;
}

export interface DownloadSource {
  id: string;
  name: string;
  kind: SourceKind;
  location: string;
  enabled: boolean;
  lastSyncedUnix?: number;
  itemCount: number;
  updateCommand?: string;
}

export interface MoonCellarConfig {
  apiBaseUrl: string;
  webBaseUrl: string;
  authToken?: string;
  account?: MoonCellarAccount;
  scrobblingEnabled: boolean;
  adultConsent: boolean;
  defaultDownloadDir?: string;
  torrentHandler: TorrentHandler;
  downloadSpeedLimitKbps?: number;
  jackettUrl?: string;
  jackettApiKey?: string;
  sources: DownloadSource[];
}

export interface JackettTestResult {
  ok: boolean;
  indexersCount: number;
  message: string;
}

export interface MoonCellarGame {
  id: string;
  slug: string;
  name: string;
  cover?: string;
  bannerImage?: string;
  backgroundImage?: string;
  artworks: string[];
  screenshots: string[];
  summary?: string;
  steamAppId?: number;
  releaseYear?: number;
  rating?: number;
  averageRating?: number;
  ratingsCount?: number;
  genres?: string[];
  platforms?: string[];
}

export type MoonCellarCategory =
  | "playing"
  | "wishlist"
  | "backlog"
  | "completed"
  | "played"
  | "dropped";

export interface MoonCellarPlaythrough {
  id: string;
  userId: string;
  gameId: string;
  category: MoonCellarCategory | string;
  platformId?: string;
  date?: string;
  time?: number;
  comment?: string;
  isMastered: boolean;
  isPublic: boolean;
  isSpoiler: boolean;
  createdAt?: string;
  updatedAt?: string;
}

export interface MoonCellarUserRating {
  id: string;
  gameId: string;
  userId: string;
  rating?: number;
}

export interface MoonCellarUserLibrary {
  playthroughs: MoonCellarPlaythrough[];
  ratings: MoonCellarUserRating[];
}

export interface MoonCellarSearchResult {
  results: MoonCellarGame[];
  total: number;
}

export interface DeviceCodeResponse {
  deviceCode: string;
  userCode: string;
  verificationUrl: string;
  verificationUrlComplete: string;
  expiresIn: number;
  interval: number;
}

export interface DeviceTokenPoll {
  status: string;
  token?: string;
  account?: MoonCellarAccount;
}

export interface ArtworkSyncResult {
  fromMooncellar: string[];
  fromSgdb: string[];
  sgdbId?: number;
  artwork?: LauncherArtwork;
  iconDataUrl?: string | null;
}

export interface SourceRelease {
  title: string;
  uris: string[];
  uploadDate?: string;
  fileSize?: string;
  mooncellarSlug?: string;
  mooncellarId?: string;
  steamAppId?: number;
  version?: string;
  platform?: string;
  executableHint?: string;
  headers?: Record<string, string>;
}

export interface MatchedRelease {
  sourceId: string;
  sourceName: string;
  score: number;
  release: SourceRelease;
  headers?: Record<string, string>;
}

export interface DownloadOutcome {
  status: "completed" | "handedOff" | string;
  installDir: string;
  executables: string[];
  message?: string;
}

export type DownloadTaskStatus =
  | "queued"
  | "downloading"
  | "extracting"
  | "completed"
  | "handedOff"
  | "cancelled"
  | "failed";

export interface DownloadTask {
  id: string;
  gameId?: string | null;
  gameSlug: string;
  gameName: string;
  gameCover?: string | null;
  releaseTitle: string;
  uri: string;
  kind:
    | "http"
    | "aria2c"
    | "system"
    | "legendary"
    | "retroarch"
    | "proton"
    | "umu"
    | "package"
    | "tool"
    | "wine"
    | string;
  status: DownloadTaskStatus | string;
  installDir: string;
  executableHint?: string | null;
  executables: string[];
  progress: number;
  downloadedBytes: number;
  totalBytes: number;
  speedBps: number;
  etaSecs?: number | null;
  connections?: number | null;
  message?: string | null;
  startedAt: number;
  finishedAt?: number | null;
}

export interface GameFileEntry {
  path: string;
  relativePath: string;
  name: string;
  ext: string;
  sizeBytes: number;
  launchable: boolean;
}

export interface DiscImageInfo {
  path: string;
  name: string;
  relativePath: string;
  ext: string;
  sizeBytes: number;
}

export interface CrackDirInfo {
  path: string;
  relativePath: string;
  files: string[];
}

export interface DiscReleaseInspection {
  discImages: DiscImageInfo[];
  crackDirs: CrackDirInfo[];
  crackExecutables: string[];
  hasNonCrackExe: boolean;
  needsDiscInstall: boolean;
}

export interface DiscPreparedResponse {
  isoPath: string;
  extractDir: string;
  installerCandidates: string[];
  prefixExesBefore: string[];
  prefixPath: string;
}

export interface ApplyCrackResult {
  copiedFiles: string[];
  backedUpFiles: string[];
  targetDir: string;
}

export interface WlibSource {
  kind: string;
  label: string;
  dataDir: string;
  gamesCount: number;
  installedCount: number;
}

export interface WlibGamePreview {
  id: number;
  title: string;
  developer: string;
  engine: string;
  launchMode: string;
  resolvedType: string;
  supported: boolean;
  exec: string;
  prefix: string;
  runner: string;
  playtimeSeconds: number;
  coverPath?: string | null;
  alreadyExists: boolean;
  sandboxEnabled: boolean;
  blockNetwork: boolean;
}

export interface WlibImportPreview {
  dataDir: string;
  defaultRunner: string;
  defaultPrefix: string;
  games: WlibGamePreview[];
}

export interface WlibImportOptions {
  dataDir: string;
  selectedIds: number[];
  overwrite: boolean;
  importIcons: boolean;
  importPlaytime: boolean;
  registerPrefixes: boolean;
  generateFiles: boolean;
}

export interface SiteAuthEntry {
  domain: string;
  enabled: boolean;
  cookie: string;
  userAgent: string;
  authorization: string;
  headers?: Record<string, string>;
  lastVerifiedUnix?: number | null;
  lastStatus?: string | null;
}

export interface SiteAuthStore {
  sites: Record<string, SiteAuthEntry>;
}

export interface SiteAuthTestResult {
  domain: string;
  ok: boolean;
  status: string;
  message: string;
}

export interface BrowserCookieImportResult {
  domain: string;
  browser: string;
  cookieCount: number;
  store: SiteAuthStore;
}

export interface SiteAuthImportResult {
  store: SiteAuthStore;
  imported: number;
  skipped: number;
}

export interface ForumSearchItem {
  threadId: number;
  title: string;
  creator?: string | null;
  version?: string | null;
  rating?: number | null;
  likes?: number | null;
  views?: number | null;
  updatedAt?: string | null;
  coverUrl?: string | null;
  url: string;
  score: number;
}

export interface ForumMirror {
  host: string;
  label: string;
  url: string;
  isMasked: boolean;
  inAppSupported: boolean;
  part?: string | null;
}

export interface ForumBuild {
  label: string;
  platform: string;
  kind: string;
  mirrors: ForumMirror[];
}

export interface ForumThreadBuilds {
  threadId: number;
  title: string;
  version?: string | null;
  signedIn: boolean;
  archivePassword?: string | null;
  builds: ForumBuild[];
}

export interface ForumResolvedLink {
  url: string;
  host: string;
  inAppSupported: boolean;
  requiresBrowser: boolean;
  message?: string | null;
}

export interface TorrentApiItem {
  id: number;
  title: string;
  sizeBytes?: number | null;
  seeders?: number | null;
  leechers?: number | null;
  uploadedAt?: string | null;
  category?: string | null;
}

export interface IaFile {
  name: string;
  url: string;
  sizeBytes?: number | null;
  sizeLabel?: string | null;
  mtime?: string | null;
  format?: string | null;
  md5?: string | null;
  sha1?: string | null;
}

export interface IaItemMetadata {
  identifier: string;
  title: string;
  mediatype?: string | null;
  date?: string | null;
  files: IaFile[];
}

export interface IaSearchItem {
  identifier: string;
  title: string;
  detailsUrl: string;
  mediatype?: string | null;
  date?: string | null;
  sizeBytes?: number | null;
  downloads?: number | null;
}

export interface AppUpdateConfig {
  autoCheck: boolean;
  autoDownload: boolean;
  includePrereleases: boolean;
}

export interface AppReleaseInfo {
  version: string;
  tag: string;
  name: string;
  body: string;
  htmlUrl: string;
  publishedAt?: string | null;
  prerelease: boolean;
  assetName: string;
  assetUrl: string;
  assetSize: number;
  sha256Expected?: string | null;
}

export interface StagedAppUpdate {
  version: string;
  tag: string;
  assetName: string;
  filePath: string;
  size: number;
  sha256: string;
  sha256Verified: boolean;
  releaseUrl: string;
  releaseNotes: string;
  publishedAt?: string | null;
  downloadedAt: number;
}

export interface AppUpdateStatus {
  currentVersion: string;
  canSelfUpdate: boolean;
  appimagePath?: string | null;
  config: AppUpdateConfig;
  updateAvailable: boolean;
  latestRelease?: AppReleaseInfo | null;
  staged?: StagedAppUpdate | null;
  checkedAt?: number | null;
  error?: string | null;
}
