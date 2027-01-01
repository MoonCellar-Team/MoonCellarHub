import { useEffect, useMemo, useRef, useState } from "react";
import { PathPicker } from "../components/PathPicker";
import { DEFAULT_LAUNCHER_EXECUTABLE_SPECS } from "../lib/emulators";
import { LOCALE_OPTIONS, useI18n, type Locale } from "../lib/i18n";
import { TvTwoPane, type TvHudPrompt } from "../mooncellar-ui";
import type { UiModePreference } from "../lib/uiMode";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Chip,
  ChipList,
  Input,
  Modal,
  SectionTitle,
  Segmented,
  Select,
  StatusBadge,
  SubTabs,
  Textarea,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  AddToSteamResult,
  AppReleaseInfo,
  AppUpdateConfig,
  AppUpdateStatus,
  Aria2cStatus,
  BrowserCookieImportResult,
  CompatTool,
  DeviceCodeResponse,
  DeviceTokenPoll,
  JackettTestResult,
  MoonCellarConfig,
  PrefixLists,
  SiteAuthEntry,
  SiteAuthImportResult,
  SiteAuthStore,
  SiteAuthTestResult,
  SourceKind,
  SteamAccount,
  SteamShortcutStatus,
  TorrentHandler,
  TrayStatus,
} from "../types";
import { buildBrowserSearchUrl } from "../components/mooncellar/helpers";

const SOURCE_KINDS: SourceKind[] = [
  "url",
  "file",
  "xenforo",
  "torrentApi",
  "internetArchive",
  "httpIndex",
  "browserSearch",
];

function extractHostDomain(raw: string): string {
  const trimmed = raw.trim();
  if (!/^https?:\/\//i.test(trimmed)) return "";
  try {
    return new URL(trimmed).hostname.replace(/^www\./i, "").toLowerCase();
  } catch {
    return "";
  }
}

export type SettingsTab = "general" | "executables" | "mooncellar" | "sources" | "siteAuth";

export function SettingsPage({
  locale,
  dataDir,
  gpu,
  tray,
  steamAccounts,
  isTauri,
  mooncellarConfig,
  aria2cStatus,
  defaultLauncherExecutables,
  runners,
  protonTools,
  initialTab = "general",
  uiMode = "auto",
  isSteamOsGamingMode = false,
  onChangeLocale,
  onChangeUiMode,
  onSetCloseToTray,
  onMooncellarConfigChanged,
  onSaveDefaultLauncherExecutables,
  onQuit,
  onCopy,
  onNotify,
  onOpenPackagesTools,
  onBack,
  appUpdateStatus = null,
  appUpdateChecking = false,
  appUpdateInstalling = false,
  onCheckAppUpdate,
  onUpdateAppUpdateConfig,
  onDownloadAppUpdate,
  onInstallAppUpdate,
  onOpenExternalUrl,
  tvMode = false,
  tvActionSignal = null,
  onTvHudChange,
}: {
  locale: Locale;
  dataDir: string;
  gpu: string;
  tray: TrayStatus;
  steamAccounts: SteamAccount[];
  isTauri: boolean;
  mooncellarConfig: MoonCellarConfig;
  aria2cStatus: Aria2cStatus;
  defaultLauncherExecutables: Record<string, string>;
  runners: PrefixLists;
  protonTools: CompatTool[];
  initialTab?: SettingsTab;
  uiMode?: UiModePreference;
  isSteamOsGamingMode?: boolean;
  onChangeLocale: (next: Locale) => void;
  onChangeUiMode?: (next: UiModePreference) => void;
  onSetCloseToTray: (closeToTray: boolean) => void;
  onMooncellarConfigChanged: (next: MoonCellarConfig) => void;
  onSaveDefaultLauncherExecutables: (
    next: Record<string, string>,
  ) => Promise<Record<string, string>>;
  onQuit: () => void;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
  onOpenPackagesTools?: () => void;
  onBack: () => void;
  appUpdateStatus?: AppUpdateStatus | null;
  appUpdateChecking?: boolean;
  appUpdateInstalling?: boolean;
  onCheckAppUpdate?: () => void;
  onUpdateAppUpdateConfig?: (next: AppUpdateConfig) => void;
  onDownloadAppUpdate?: (release: AppReleaseInfo) => void;
  onInstallAppUpdate?: () => void;
  onOpenExternalUrl?: (url: string) => void;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const exitOnClose = !tray.closeToTray;
  const [activeTab, setActiveTab] = useState<SettingsTab>(initialTab);
  const [steamAccountId, setSteamAccountId] = useState(() => steamAccounts[0]?.id ?? "");
  const [steamSelfStatus, setSteamSelfStatus] = useState<SteamShortcutStatus[]>([]);
  const [steamSelfBusy, setSteamSelfBusy] = useState(false);

  useEffect(() => {
    if (!steamAccountId && steamAccounts.length > 0) {
      setSteamAccountId(steamAccounts[0].id);
    }
  }, [steamAccountId, steamAccounts]);

  useEffect(() => {
    if (!isTauri || steamAccounts.length === 0) {
      setSteamSelfStatus([]);
      return;
    }
    let cancelled = false;
    void invokeOrFallback<SteamShortcutStatus[]>("steam_self_status", undefined, () => [])
      .then((list) => {
        if (!cancelled) setSteamSelfStatus(list);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [isTauri, steamAccounts]);

  const selectedSteamAccountId = steamAccountId || steamAccounts[0]?.id || "";
  const steamSelfPresent = useMemo(
    () =>
      steamSelfStatus.some(
        (s) => s.accountId === selectedSteamAccountId && s.present,
      ),
    [steamSelfStatus, selectedSteamAccountId],
  );

  const handleAddSelfToSteam = async () => {
    setSteamSelfBusy(true);
    try {
      const res = await invokeOrFallback<AddToSteamResult>(
        "add_self_to_steam",
        { accountId: selectedSteamAccountId || null },
        () => ({
          accountId: selectedSteamAccountId || "0",
          accountLabel: "Preview",
          appId: 0,
          updatedExisting: false,
          installedArtworks: ["poster", "banner", "hero", "logo", "icon"],
          downloadedArtworks: [],
        }),
      );
      setSteamSelfStatus((prev) => {
        const next = prev.filter((s) => s.accountId !== res.accountId);
        next.push({ accountId: res.accountId, appId: res.appId, present: true });
        return next;
      });
      onNotify(
        t("steamExport.toastTitle"),
        t(
          res.updatedExisting
            ? "settings.steamSelfUpdatedToast"
            : "settings.steamSelfAddedToast",
          {
            account: res.accountLabel,
            artCount: res.installedArtworks.length,
          },
        ),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setSteamSelfBusy(false);
    }
  };

  const handleRemoveSelfFromSteam = async () => {
    setSteamSelfBusy(true);
    try {
      await invokeOrFallback<boolean>(
        "remove_self_from_steam",
        { accountId: selectedSteamAccountId || null },
        () => true,
      );
      setSteamSelfStatus((prev) =>
        prev.map((s) =>
          s.accountId === selectedSteamAccountId ? { ...s, present: false, appId: 0 } : s,
        ),
      );
      onNotify(t("steamExport.toastTitle"), t("settings.steamSelfRemovedToast"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setSteamSelfBusy(false);
    }
  };

  const [mcBusy, setMcBusy] = useState(false);
  const [deviceAuth, setDeviceAuth] = useState<DeviceCodeResponse | null>(null);
  const [apiBaseUrl, setApiBaseUrl] = useState(mooncellarConfig.apiBaseUrl);
  const [webBaseUrl, setWebBaseUrl] = useState(mooncellarConfig.webBaseUrl);
  const [defaultDownloadDir, setDefaultDownloadDir] = useState(
    mooncellarConfig.defaultDownloadDir ?? "",
  );
  const formatLimitMb = (kbps?: number): string => {
    if (!kbps || kbps <= 0) return "";
    const mb = kbps / 1024;
    return Number.isInteger(mb) ? String(mb) : mb.toFixed(1).replace(/\.0$/, "");
  };
  const [speedLimitMb, setSpeedLimitMb] = useState(
    formatLimitMb(mooncellarConfig.downloadSpeedLimitKbps),
  );
  const [jackettUrl, setJackettUrl] = useState(mooncellarConfig.jackettUrl ?? "");
  const [jackettApiKey, setJackettApiKey] = useState(mooncellarConfig.jackettApiKey ?? "");
  const [jackettTesting, setJackettTesting] = useState(false);
  const [aria2cAvailable, setAria2cAvailable] = useState<boolean>(aria2cStatus.installed);

  const [newSourceName, setNewSourceName] = useState("");
  const [newSourceLocation, setNewSourceLocation] = useState("");
  const [newSourceUpdateCmd, setNewSourceUpdateCmd] = useState("");
  const [newSourceKindIdx, setNewSourceKindIdx] = useState(0); // 0 = url, 1 = file, 2 = xenforo, 3 = torrentApi
  const [scriptEditTarget, setScriptEditTarget] = useState<{ id: string; name: string } | null>(null);
  const [scriptEditValue, setScriptEditValue] = useState("");
  const [importSourcesOpen, setImportSourcesOpen] = useState(false);
  const [importSourcesText, setImportSourcesText] = useState("");
  const sourcesFileInputRef = useRef<HTMLInputElement | null>(null);

  const [siteAuth, setSiteAuth] = useState<SiteAuthStore>({ sites: {} });
  const [authBusy, setAuthBusy] = useState(false);
  const [authDomain, setAuthDomain] = useState("");
  const [authCookie, setAuthCookie] = useState("");
  const [authUserAgent, setAuthUserAgent] = useState("");
  const [authToken, setAuthToken] = useState("");
  const [importAuthOpen, setImportAuthOpen] = useState(false);
  const [importAuthText, setImportAuthText] = useState("");
  const authFileInputRef = useRef<HTMLInputElement | null>(null);

  const sourceDomains = useMemo(() => {
    const seen = new Set<string>();
    const list: Array<{ domain: string; label: string }> = [];
    for (const src of mooncellarConfig.sources) {
      const domain = extractHostDomain(src.location);
      if (!domain || seen.has(domain)) continue;
      seen.add(domain);
      list.push({ domain, label: src.name || domain });
    }
    return list;
  }, [mooncellarConfig.sources]);

  useEffect(() => {
    void invokeOrFallback<SiteAuthStore>("site_auth_get", {}, () => ({ sites: {} })).then(
      setSiteAuth,
    );
  }, []);

  const saveSiteAuth = async () => {
    const dom = authDomain.trim();
    if (!dom) return;
    setAuthBusy(true);
    try {
      const entry: SiteAuthEntry = {
        domain: dom,
        enabled: true,
        cookie: authCookie.trim(),
        userAgent: authUserAgent.trim(),
        authorization: authToken.trim(),
      };
      const updated = await invokeOrFallback<SiteAuthStore>(
        "site_auth_upsert",
        { entry },
        () => siteAuth,
      );
      setSiteAuth(updated);
      onNotify(t("siteAuth.title"), t("siteAuth.saved", { domain: dom }));
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const removeSiteAuth = async (domain: string) => {
    setAuthBusy(true);
    try {
      const updated = await invokeOrFallback<SiteAuthStore>(
        "site_auth_remove",
        { domain },
        () => siteAuth,
      );
      setSiteAuth(updated);
      onNotify(t("siteAuth.title"), t("siteAuth.removed", { domain }));
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const testSiteAuth = async (domain: string) => {
    setAuthBusy(true);
    try {
      const res = await invokeOrFallback<SiteAuthTestResult | null>(
        "site_auth_test",
        { domain },
        () => null,
      );
      const updated = await invokeOrFallback<SiteAuthStore>(
        "site_auth_get",
        {},
        () => siteAuth,
      );
      setSiteAuth(updated);
      if (res) {
        onNotify(`${t("siteAuth.title")} (${res.domain})`, res.message);
      }
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const openSiteInBrowser = async (domain: string) => {
    const dom = domain.trim().toLowerCase().replace(/^https?:\/\//, "").split("/")[0] ?? "";
    if (!dom) return;
    const url = `https://${dom}/`;
    try {
      await invokeOrFallback("open_external_url", { url }, () => window.open(url, "_blank"));
      onNotify(t("siteAuth.title"), t("siteAuth.browserOpened", { domain: dom }));
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    }
  };

  const importCookiesFromBrowser = async (domain: string) => {
    const dom = domain.trim();
    if (!dom) return;
    setAuthBusy(true);
    try {
      const res = await invokeOrFallback<BrowserCookieImportResult | null>(
        "site_auth_import_from_browser",
        { domain: dom, browser: null },
        () => null,
      );
      if (res) {
        setSiteAuth(res.store);
        const saved = res.store.sites[res.domain];
        if (saved) {
          setAuthDomain(saved.domain);
          setAuthCookie(saved.cookie);
        }
        onNotify(
          t("siteAuth.title"),
          t("siteAuth.importedFromBrowser", {
            count: res.cookieCount,
            domain: res.domain,
            browser: res.browser,
          }),
        );
      }
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const loadSiteIntoForm = (domain: string) => {
    setAuthDomain(domain);
    const existing = siteAuth.sites[domain];
    setAuthCookie(existing?.cookie ?? "");
    setAuthUserAgent(existing?.userAgent ?? "");
    setAuthToken(existing?.authorization ?? "");
  };

  const exportSiteAuthJson = () => {
    const entries = Object.values(siteAuth.sites).map((entry) => ({
      domain: entry.domain,
      enabled: entry.enabled,
      cookie: entry.cookie,
      userAgent: entry.userAgent,
      authorization: entry.authorization,
      ...(entry.headers && Object.keys(entry.headers).length > 0
        ? { headers: entry.headers }
        : {}),
    }));
    const payload = { version: 1, sites: entries };
    onCopy(JSON.stringify(payload, null, 2));
    onNotify(t("siteAuth.title"), t("siteAuth.exported", { count: entries.length }));
  };

  const pasteAuthFromClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) setImportAuthText(text);
    } catch {
      onNotify(t("common.error"), t("mc.clipboardReadError"));
    }
  };

  const importSiteAuthFromJson = async () => {
    const raw = importAuthText.trim();
    if (!raw) return;
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      onNotify(t("common.error"), t("siteAuth.importInvalid"));
      return;
    }
    let rawEntries: unknown[] | null = null;
    if (Array.isArray(parsed)) {
      rawEntries = parsed;
    } else if (parsed && typeof parsed === "object") {
      const sitesField = (parsed as { sites?: unknown }).sites;
      if (Array.isArray(sitesField)) {
        rawEntries = sitesField;
      } else if (sitesField && typeof sitesField === "object") {
        rawEntries = Object.entries(sitesField as Record<string, unknown>).map(([k, v]) =>
          v && typeof v === "object" ? { domain: k, ...(v as Record<string, unknown>) } : v,
        );
      }
    }
    if (!rawEntries) {
      onNotify(t("common.error"), t("siteAuth.importInvalid"));
      return;
    }
    const entries: SiteAuthEntry[] = [];
    for (const item of rawEntries) {
      if (!item || typeof item !== "object") continue;
      const obj = item as Record<string, unknown>;
      const domain = typeof obj.domain === "string" ? obj.domain.trim() : "";
      if (!domain) continue;
      const headers: Record<string, string> = {};
      if (obj.headers && typeof obj.headers === "object" && !Array.isArray(obj.headers)) {
        for (const [hk, hv] of Object.entries(obj.headers as Record<string, unknown>)) {
          if (typeof hv === "string" && hk.trim() && hv.trim()) {
            headers[hk.trim()] = hv.trim();
          }
        }
      }
      entries.push({
        domain,
        enabled: typeof obj.enabled === "boolean" ? obj.enabled : true,
        cookie: typeof obj.cookie === "string" ? obj.cookie : "",
        userAgent: typeof obj.userAgent === "string" ? obj.userAgent : "",
        authorization: typeof obj.authorization === "string" ? obj.authorization : "",
        headers,
      });
    }
    if (entries.length === 0) {
      onNotify(t("common.error"), t("siteAuth.importEmpty"));
      return;
    }
    setAuthBusy(true);
    try {
      const res = await invokeOrFallback<SiteAuthImportResult | null>(
        "site_auth_import_entries",
        { entries, overwrite: true },
        () => null,
      );
      if (res) {
        setSiteAuth(res.store);
        setImportAuthOpen(false);
        setImportAuthText("");
        onNotify(
          t("siteAuth.title"),
          t("siteAuth.importResult", { imported: res.imported, skipped: res.skipped }),
        );
      }
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const [execDraft, setExecDraft] = useState<Record<string, string>>(
    () => ({ ...defaultLauncherExecutables }),
  );
  const [detectedEmulators, setDetectedEmulators] = useState<Record<string, string>>({});
  const [execSaving, setExecSaving] = useState(false);

  useEffect(() => {
    setExecDraft({ ...defaultLauncherExecutables });
  }, [defaultLauncherExecutables]);

  useEffect(() => {
    void invokeOrFallback<Record<string, string>>("detect_emulators", {}, () => ({})).then(
      setDetectedEmulators,
    );
  }, []);

  useEffect(() => {
    setApiBaseUrl(mooncellarConfig.apiBaseUrl);
    setWebBaseUrl(mooncellarConfig.webBaseUrl);
    setDefaultDownloadDir(mooncellarConfig.defaultDownloadDir ?? "");
    setSpeedLimitMb(formatLimitMb(mooncellarConfig.downloadSpeedLimitKbps));
    setJackettUrl(mooncellarConfig.jackettUrl ?? "");
    setJackettApiKey(mooncellarConfig.jackettApiKey ?? "");
  }, [mooncellarConfig]);

  useEffect(() => {
    setAria2cAvailable(aria2cStatus.installed);
  }, [aria2cStatus.installed]);

  const saveSpeedLimitFromInput = () => {
    const normalized = speedLimitMb.trim().replace(",", ".");
    if (!normalized) {
      void saveMcConfig({ downloadSpeedLimitKbps: undefined });
      return;
    }
    const parsed = Number.parseFloat(normalized);
    if (!Number.isFinite(parsed) || parsed < 0) {
      onNotify(t("common.error"), t("mc.speedLimitInvalid"));
      return;
    }
    const kbps = parsed === 0 ? undefined : Math.max(1, Math.round(parsed * 1024));
    void saveMcConfig({ downloadSpeedLimitKbps: kbps });
  };

  // Poll device-code sign-in while active
  useEffect(() => {
    if (!deviceAuth) return;
    let cancelled = false;
    const intervalMs = Math.max(3, deviceAuth.interval || 5) * 1000;
    const timer = window.setInterval(async () => {
      try {
        const poll = await invokeOrFallback<DeviceTokenPoll>(
          "mooncellar_poll_device_token",
          { deviceCode: deviceAuth.deviceCode },
          () => ({ status: "pending" }),
        );
        if (cancelled) return;
        if (poll.status === "approved") {
          setDeviceAuth(null);
          const refreshed = await invokeOrFallback<MoonCellarConfig>(
            "get_mooncellar_config",
            undefined,
            () => mooncellarConfig,
          );
          onMooncellarConfigChanged(refreshed);
          onNotify(
            "MoonCellar",
            t("mc.signedInToast", { name: poll.account?.userName ?? "" }),
          );
        }
      } catch (err) {
        if (!cancelled) {
          setDeviceAuth(null);
          onNotify("MoonCellar", String(err));
        }
      }
    }, intervalMs);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [deviceAuth, mooncellarConfig, onMooncellarConfigChanged, onNotify, t]);

  const saveMcConfig = async (patch: Partial<MoonCellarConfig>, silent = false) => {
    const next: MoonCellarConfig = { ...mooncellarConfig, ...patch };
    setMcBusy(true);
    try {
      const saved = await invokeOrFallback<MoonCellarConfig>(
        "save_mooncellar_config",
        { config: next },
        () => next,
      );
      onMooncellarConfigChanged(saved);
      if (!silent) {
        onNotify("MoonCellar", t("mc.configSaved"));
      }
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const saveJackettSettings = async () => {
    const url = jackettUrl.trim();
    const key = jackettApiKey.trim();
    await saveMcConfig(
      {
        jackettUrl: url || undefined,
        jackettApiKey: key || undefined,
      },
      true,
    );
    onNotify(t("jackett.title"), url && key ? t("jackett.saved") : t("jackett.cleared"));
  };

  const testJackett = async () => {
    const url = jackettUrl.trim();
    const key = jackettApiKey.trim();
    if (!url || !key) return;
    setJackettTesting(true);
    try {
      const res = await invokeOrFallback<JackettTestResult | null>(
        "jackett_test",
        { url, apiKey: key },
        () => null,
      );
      if (res) {
        onNotify(t("jackett.title"), res.message);
      }
    } catch (err) {
      onNotify(t("jackett.title"), String(err));
    } finally {
      setJackettTesting(false);
    }
  };

  const startSignIn = async () => {
    setMcBusy(true);
    try {
      const resp = await invokeOrFallback<DeviceCodeResponse>(
        "mooncellar_start_device_auth",
        undefined,
        () => {
          throw new Error("Tauri runtime required");
        },
      );
      setDeviceAuth(resp);
    } catch (err) {
      onNotify("MoonCellar", String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const signOut = async () => {
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_sign_out",
        undefined,
        () => ({ ...mooncellarConfig, authToken: undefined, account: undefined }),
      );
      onMooncellarConfigChanged(next);
      onNotify("MoonCellar", t("mc.signedOutToast"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const addSource = async () => {
    const location = newSourceLocation.trim();
    if (!location) return;
    const kind: SourceKind = SOURCE_KINDS[newSourceKindIdx] ?? "url";
    const updateCommand = kind === "file" ? newSourceUpdateCmd.trim() || null : null;
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_add_source",
        { name: newSourceName.trim(), kind, location, updateCommand },
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(next);
      setNewSourceName("");
      setNewSourceLocation("");
      setNewSourceUpdateCmd("");
      onNotify("MoonCellar", t("mc.configSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const saveSourceScript = async () => {
    if (!scriptEditTarget) return;
    setMcBusy(true);
    try {
      const saved = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_update_source_command",
        { id: scriptEditTarget.id, updateCommand: scriptEditValue.trim() || null },
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(saved);
      setScriptEditTarget(null);
      setScriptEditValue("");
      onNotify(t("mc.sourcesTitle"), t("mc.sourceScriptSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const syncSource = async (id: string) => {
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_sync_source",
        { id },
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(next);
      onNotify("MoonCellar", t("mc.configSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const syncAllSources = async () => {
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_sync_all_sources",
        undefined,
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(next);
      onNotify("MoonCellar", t("mc.configSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const exportSourcesJson = () => {
    const payload = {
      version: 1,
      sources: mooncellarConfig.sources.map((src) => ({
        name: src.name,
        kind: src.kind,
        location: src.location,
        enabled: src.enabled,
        ...(src.updateCommand ? { updateCommand: src.updateCommand } : {}),
      })),
    };
    onCopy(JSON.stringify(payload, null, 2));
    onNotify(
      t("mc.sourcesTitle"),
      t("mc.sourcesExported", { count: mooncellarConfig.sources.length }),
    );
  };

  const pasteSourcesFromClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) setImportSourcesText(text);
    } catch {
      onNotify(t("common.error"), t("mc.clipboardReadError"));
    }
  };

  const importSourcesFromJson = async () => {
    const raw = importSourcesText.trim();
    if (!raw) return;
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      onNotify(t("common.error"), t("mc.importSourcesInvalid"));
      return;
    }
    const list = Array.isArray(parsed)
      ? parsed
      : parsed && typeof parsed === "object" && Array.isArray((parsed as { sources?: unknown }).sources)
        ? (parsed as { sources: unknown[] }).sources
        : null;
    if (!list) {
      onNotify(t("common.error"), t("mc.importSourcesInvalid"));
      return;
    }
    const normalized: Array<{
      name: string;
      kind: SourceKind;
      location: string;
      enabled: boolean;
      updateCommand?: string;
    }> = [];
    for (const item of list) {
      if (!item || typeof item !== "object") continue;
      const obj = item as Record<string, unknown>;
      const location = typeof obj.location === "string" ? obj.location.trim() : "";
      if (!location) continue;
      const name = typeof obj.name === "string" ? obj.name.trim() : "";
      const kind: SourceKind =
        obj.kind === "file" ||
        obj.kind === "url" ||
        obj.kind === "xenforo" ||
        obj.kind === "torrentApi" ||
        obj.kind === "internetArchive" ||
        obj.kind === "httpIndex" ||
        obj.kind === "browserSearch"
          ? obj.kind
          : /^https?:\/\//i.test(location)
            ? "url"
            : "file";
      const enabled = typeof obj.enabled === "boolean" ? obj.enabled : true;
      const updateCommand =
        typeof obj.updateCommand === "string" && obj.updateCommand.trim()
          ? obj.updateCommand.trim()
          : undefined;
      normalized.push({ name, kind, location, enabled, updateCommand });
    }
    if (normalized.length === 0) {
      onNotify(t("common.error"), t("mc.importSourcesEmpty"));
      return;
    }
    setMcBusy(true);
    try {
      const res = await invokeOrFallback<{
        config: MoonCellarConfig;
        added: number;
        skipped: number;
      }>(
        "mooncellar_import_sources",
        {
          entries: normalized.map((item) => ({
            name: item.name,
            kind: item.kind,
            location: item.location,
            enabled: item.enabled,
            updateCommand: item.updateCommand ?? null,
          })),
        },
        () => ({ config: mooncellarConfig, added: 0, skipped: normalized.length }),
      );
      onMooncellarConfigChanged(res.config);
      setImportSourcesOpen(false);
      setImportSourcesText("");
      onNotify(
        t("mc.sourcesTitle"),
        t("mc.importSourcesResult", { added: res.added, skipped: res.skipped }),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const toggleSource = async (id: string, enabled: boolean) => {
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_toggle_source",
        { id, enabled },
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(next);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const removeSource = async (id: string) => {
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_remove_source",
        { id },
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(next);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setMcBusy(false);
    }
  };

  const autoDetectExecutables = async () => {
    const detected = await invokeOrFallback<Record<string, string>>(
      "detect_emulators",
      {},
      () => detectedEmulators,
    );
    setDetectedEmulators(detected);
    let filled = 0;
    setExecDraft((prev) => {
      const next = { ...prev };
      for (const spec of DEFAULT_LAUNCHER_EXECUTABLE_SPECS) {
        if (next[spec.key]?.trim()) continue;
        if (spec.kind === "emulator" && detected[spec.key]) {
          next[spec.key] = detected[spec.key];
          filled += 1;
        } else if (spec.kind === "wine" && runners.wine[0]?.path) {
          next[spec.key] = runners.wine[0].path;
          filled += 1;
        } else if (spec.kind === "proton" && runners.proton[0]?.path) {
          next[spec.key] = runners.proton[0].path;
          filled += 1;
        } else if (spec.kind === "umu" && protonTools[0]?.path) {
          next[spec.key] = protonTools[0].path;
          filled += 1;
        }
      }
      return next;
    });
    onNotify(
      t("settings.defaultExecTitle"),
      filled > 0
        ? t("settings.defaultExecDetectedCount", { count: filled })
        : t("settings.defaultExecDetectedNone"),
    );
  };

  const saveDefaultExecutables = async () => {
    setExecSaving(true);
    try {
      const saved = await onSaveDefaultLauncherExecutables(execDraft);
      setExecDraft({ ...saved });
      onNotify(t("settings.defaultExecTitle"), t("settings.defaultExecSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setExecSaving(false);
    }
  };

  const savedSitesCount = Object.keys(siteAuth.sites).length;
  const settingsTabs = [
    { key: "general", label: t("settings.tabGeneral") },
    { key: "executables", label: t("settings.tabExecutables") },
    { key: "mooncellar", label: t("settings.tabMoonCellar") },
    {
      key: "sources",
      label:
        mooncellarConfig.sources.length > 0
          ? `${t("settings.tabSources")} (${mooncellarConfig.sources.length})`
          : t("settings.tabSources"),
    },
    {
      key: "siteAuth",
      label:
        savedSitesCount > 0
          ? `${t("settings.tabSiteAuth")} (${savedSitesCount})`
          : t("settings.tabSiteAuth"),
    },
  ] as const;

  useEffect(() => {
    if (!tvMode || !tvActionSignal) return;
    const keys = settingsTabs.map((item) => item.key);
    const curIdx = Math.max(0, keys.indexOf(activeTab));
    if (tvActionSignal.type === "prev_subtab") {
      setActiveTab(keys[(curIdx - 1 + keys.length) % keys.length]);
    } else if (tvActionSignal.type === "next_subtab") {
      setActiveTab(keys[(curIdx + 1) % keys.length]);
    }
  }, [tvActionSignal]);

  useEffect(() => {
    if (!tvMode || !onTvHudChange) return;
    onTvHudChange([
      { key: "A", label: t("tv.hudSelect") },
      { key: "B", label: t("tv.hudBack") },
      { key: "VIEW", label: t("tv.hudQuickMenu") },
    ]);
  }, [tvMode, onTvHudChange, t]);

  const sectionsContent = (
    <>
      {!tvMode && (
        <Box>
          <div className="mc-row mc-row--between">
            <SectionTitle>{t("settings.title")}</SectionTitle>
            <Button kind="ghost" onClick={onBack}>
              {t("common.back")}
            </Button>
          </div>

          <SubTabs
            items={settingsTabs.map((item) => item.label)}
            current={settingsTabs.findIndex((item) => item.key === activeTab)}
            onChange={(idx) => {
              const next = settingsTabs[idx];
              if (next) setActiveTab(next.key);
            }}
            ariaLabel={t("settings.title")}
          />
        </Box>
      )}

      {activeTab === "general" && (
        <>
      <Box>
        <div className="mch-field-col">
          <span className="mch-list-row__title">{t("settings.languageTitle")}</span>
          <Select
            value={locale}
            options={LOCALE_OPTIONS.map((opt) => ({
              value: opt.value,
              label: opt.label,
              sub: opt.sub,
            }))}
            placeholder={t("common.selectPlaceholder")}
            searchPlaceholder={t("common.search")}
            resetLabel={t("common.reset")}
            emptyLabel={t("common.nothingFound")}
            onChange={(value) => onChangeLocale(value as Locale)}
          />
          <p className="mc-caption">{t("settings.languageCaption")}</p>
        </div>

        {onChangeUiMode && (
          <div className="mch-field-col">
            <div className="mc-row mc-row--between">
              <span className="mch-list-row__title">{t("uiMode.title")}</span>
              {isSteamOsGamingMode && (
                <StatusBadge tone="positive">{t("uiMode.steamosDetected")}</StatusBadge>
              )}
            </div>
            <Select
              value={uiMode}
              options={[
                { value: "auto", label: t("uiMode.auto"), sub: t("uiMode.autoSub") },
                { value: "desktop", label: t("uiMode.desktop"), sub: t("uiMode.desktopSub") },
                { value: "tv", label: t("uiMode.tv"), sub: t("uiMode.tvSub") },
              ]}
              placeholder={t("common.selectPlaceholder")}
              searchPlaceholder={t("common.search")}
              resetLabel={t("common.reset")}
              emptyLabel={t("common.nothingFound")}
              onChange={(value) => onChangeUiMode(value as UiModePreference)}
            />
            <p className="mc-caption">{t("uiMode.caption")}</p>
          </div>
        )}

        <div className="mc-row mc-row--between">
          <span className="mch-list-row__title">{t("settings.trayTitle")}</span>
          <StatusBadge tone={tray.available ? "positive" : "attention"}>
            {tray.available ? t("settings.trayAvailable") : t("settings.trayUnavailable")}
          </StatusBadge>
        </div>

        <ToggleSwitch
          label={t("settings.exitOnCloseLabel")}
          checked={exitOnClose}
          onChange={(nextExitOnClose) => onSetCloseToTray(!nextExitOnClose)}
        />

        <p className="mc-caption">
          {!tray.available
            ? t("settings.trayUnavailableHint")
            : exitOnClose
              ? t("settings.exitOnCloseHint")
              : t("settings.minimizeToTrayHint")}
        </p>

        {isTauri && (
          <div className="mc-row">
            <Button kind="danger" onClick={onQuit}>
              {t("settings.quitApp")}
            </Button>
          </div>
        )}
      </Box>

      {appUpdateStatus && (
        <Box>
          <div className="mc-row mc-row--between">
            <SectionTitle>{t("appUpdate.title")}</SectionTitle>
            <div className="mc-row">
              <StatusBadge tone="neutral">
                {t("appUpdate.currentVersion", { version: appUpdateStatus.currentVersion })}
              </StatusBadge>
              <StatusBadge tone={appUpdateStatus.canSelfUpdate ? "positive" : "attention"}>
                {appUpdateStatus.canSelfUpdate
                  ? t("appUpdate.modeAppImage")
                  : t("appUpdate.modeManual")}
              </StatusBadge>
            </div>
          </div>

          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">
                {appUpdateStatus.staged
                  ? t("appUpdate.readyTitle", { tag: appUpdateStatus.staged.tag })
                  : appUpdateStatus.updateAvailable && appUpdateStatus.latestRelease
                    ? t("appUpdate.availableTitle", { tag: appUpdateStatus.latestRelease.tag })
                    : t("appUpdate.upToDate", { version: appUpdateStatus.currentVersion })}
              </span>
              <span className="mch-list-row__sub">
                {appUpdateStatus.appimagePath
                  ? appUpdateStatus.appimagePath
                  : "GitHub Releases · MoonCellar-Team/MoonCellarHub"}
              </span>
            </div>
            <div className="mc-row">
              {onCheckAppUpdate && (
                <Button
                  kind="ghost"
                  disabled={appUpdateChecking}
                  onClick={onCheckAppUpdate}
                >
                  {appUpdateChecking ? t("appUpdate.checking") : t("appUpdate.checkBtn")}
                </Button>
              )}
              {appUpdateStatus.staged ? (
                appUpdateStatus.canSelfUpdate && onInstallAppUpdate ? (
                  <button
                    type="button"
                    className="mc-btn mch-btn--positive"
                    disabled={appUpdateInstalling}
                    onClick={onInstallAppUpdate}
                  >
                    {appUpdateInstalling ? t("appUpdate.restarting") : t("appUpdate.restartBtn")}
                  </button>
                ) : (
                  appUpdateStatus.staged.releaseUrl &&
                  onOpenExternalUrl && (
                    <Button
                      kind="accent"
                      onClick={() => onOpenExternalUrl(appUpdateStatus.staged!.releaseUrl)}
                    >
                      {t("appUpdate.openGithubBtn")}
                    </Button>
                  )
                )
              ) : (
                appUpdateStatus.updateAvailable &&
                appUpdateStatus.latestRelease &&
                (appUpdateStatus.canSelfUpdate && onDownloadAppUpdate ? (
                  <Button
                    kind="accent"
                    onClick={() => onDownloadAppUpdate(appUpdateStatus.latestRelease!)}
                  >
                    {t("appUpdate.downloadBtn")}
                  </Button>
                ) : (
                  appUpdateStatus.latestRelease.htmlUrl &&
                  onOpenExternalUrl && (
                    <Button
                      kind="accent"
                      onClick={() => onOpenExternalUrl(appUpdateStatus.latestRelease!.htmlUrl)}
                    >
                      {t("appUpdate.openGithubBtn")}
                    </Button>
                  )
                ))
              )}
            </div>
          </div>

          {onUpdateAppUpdateConfig && (
            <>
              <ToggleSwitch
                label={t("appUpdate.autoCheckLabel")}
                checked={appUpdateStatus.config.autoCheck}
                onChange={(checked) =>
                  onUpdateAppUpdateConfig({ ...appUpdateStatus.config, autoCheck: checked })
                }
              />
              <p className="mc-caption">{t("appUpdate.autoCheckHint")}</p>

              <ToggleSwitch
                label={t("appUpdate.autoDownloadLabel")}
                checked={appUpdateStatus.config.autoDownload}
                onChange={(checked) =>
                  onUpdateAppUpdateConfig({ ...appUpdateStatus.config, autoDownload: checked })
                }
              />
              <p className="mc-caption">{t("appUpdate.autoDownloadHint")}</p>

              <ToggleSwitch
                label={t("appUpdate.prereleaseLabel")}
                checked={appUpdateStatus.config.includePrereleases}
                onChange={(checked) =>
                  onUpdateAppUpdateConfig({
                    ...appUpdateStatus.config,
                    includePrereleases: checked,
                  })
                }
              />
              <p className="mc-caption">{t("appUpdate.prereleaseHint")}</p>
            </>
          )}

          {!appUpdateStatus.canSelfUpdate && (
            <div className="mch-list-row mch-update-fallback-row">
              <div className="mch-list-row__main">
                <span className="mch-list-row__title">{t("appUpdate.manualFallbackTitle")}</span>
                <span className="mch-list-row__sub">{t("appUpdate.manualFallbackHint")}</span>
              </div>
            </div>
          )}
        </Box>
      )}

      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>{t("settings.steamSelfTitle")}</SectionTitle>
          {steamAccounts.length > 0 && (
            <StatusBadge tone={steamSelfPresent ? "positive" : "neutral"}>
              {steamSelfPresent
                ? t("settings.steamSelfPresent")
                : t("settings.steamSelfNotPresent")}
            </StatusBadge>
          )}
        </div>
        <p className="mc-caption">{t("settings.steamSelfCaption")}</p>
        {steamAccounts.length === 0 ? (
          <p className="mc-caption">{t("steamExport.noAccounts")}</p>
        ) : (
          <>
            {steamAccounts.length > 1 && (
              <div className="mch-field-col">
                <span className="mch-field-label">{t("steamExport.accountLabel")}</span>
                <Select
                  value={selectedSteamAccountId}
                  options={steamAccounts.map((acc) => ({
                    value: acc.id,
                    label: acc.personaName
                      ? `${acc.personaName} (${acc.id})`
                      : acc.accountName
                        ? `${acc.accountName} (${acc.id})`
                        : acc.id,
                    sub: acc.isFlatpak ? "Flatpak Steam" : "Steam",
                  }))}
                  onChange={setSteamAccountId}
                />
              </div>
            )}
            <div className="mc-row">
              <Button
                kind="accent"
                onClick={() => void handleAddSelfToSteam()}
                disabled={steamSelfBusy}
              >
                {steamSelfBusy
                  ? t("common.loading")
                  : steamSelfPresent
                    ? t("settings.steamSelfUpdateBtn")
                    : t("settings.steamSelfAddBtn")}
              </Button>
              {steamSelfPresent && (
                <Button
                  kind="danger"
                  onClick={() => void handleRemoveSelfFromSteam()}
                  disabled={steamSelfBusy}
                >
                  {t("settings.steamSelfRemoveBtn")}
                </Button>
              )}
            </div>
          </>
        )}
      </Box>

      <Box>
        <SectionTitle>{t("settings.dataAndSystem")}</SectionTitle>
        <div className="mch-list">
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">{t("settings.dataDir")}</span>
              <span className="mch-list-row__sub">{dataDir}</span>
            </div>
            <Button kind="ghost" onClick={() => onCopy(dataDir)}>
              {t("settings.copyPath")}
            </Button>
          </div>
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">{t("settings.gpu")}</span>
              <span className="mch-list-row__sub">{gpu}</span>
            </div>
          </div>
        </div>
      </Box>
        </>
      )}

      {activeTab === "executables" && (
      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("settings.defaultExecTitle")}</SectionTitle>
            <p className="mc-caption">{t("settings.defaultExecCaption")}</p>
          </div>
          <div className="mc-row">
            <Button kind="ghost" disabled={execSaving} onClick={() => void autoDetectExecutables()}>
              {t("settings.defaultExecAutoDetect")}
            </Button>
            <Button
              kind="accent"
              disabled={execSaving}
              onClick={() => void saveDefaultExecutables()}
            >
              {t("settings.defaultExecSave")}
            </Button>
          </div>
        </div>

        <div className="mch-exec-grid">
          {DEFAULT_LAUNCHER_EXECUTABLE_SPECS.map((spec) => {
            const value = execDraft[spec.key] ?? "";
            const detected = spec.kind === "emulator" ? detectedEmulators[spec.key] : undefined;
            const quickOptions: Array<{ label: string; value: string }> =
              spec.kind === "wine"
                ? runners.wine.slice(0, 3).map((r) => ({ label: r.name, value: r.path }))
                : spec.kind === "proton"
                  ? runners.proton.slice(0, 3).map((r) => ({ label: r.name, value: r.path }))
                  : spec.kind === "umu"
                    ? protonTools.slice(0, 3).map((p) => ({ label: p.name, value: p.path }))
                    : [];
            return (
              <div className="mch-exec-card" key={spec.key}>
                <div className="mch-exec-card__head">
                  <span className="mch-exec-card__title">{spec.label}</span>
                  <span className="mch-exec-card__sub">{spec.sub}</span>
                </div>
                <Input
                  value={value}
                  placeholder={detected || spec.placeholder}
                  onChange={(nextVal) =>
                    setExecDraft((prev) => ({ ...prev, [spec.key]: nextVal }))
                  }
                />
                {(detected || quickOptions.length > 0) && (
                  <ChipList>
                    {detected && (
                      <Chip
                        detected
                        dot
                        check
                        mono
                        active={value.trim() === detected.trim()}
                        title={t("settings.defaultExecDetectedHint", { value: detected })}
                        onClick={() =>
                          setExecDraft((prev) => ({ ...prev, [spec.key]: detected }))
                        }
                      >
                        {detected}
                      </Chip>
                    )}
                    {quickOptions.map((opt) => {
                      const isActive = value.trim() === opt.value.trim();
                      return (
                        <Chip
                          key={opt.value}
                          active={isActive}
                          check
                          title={opt.value}
                          onClick={() =>
                            setExecDraft((prev) => ({ ...prev, [spec.key]: opt.value }))
                          }
                        >
                          {opt.label}
                        </Chip>
                      );
                    })}
                  </ChipList>
                )}
              </div>
            );
          })}
        </div>
      </Box>
      )}

      {activeTab === "mooncellar" && (
      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>{t("mc.sectionAccount")}</SectionTitle>
          <StatusBadge tone={mooncellarConfig.account ? "positive" : "attention"}>
            {mooncellarConfig.account
              ? t("mc.signedInAs", { name: mooncellarConfig.account.userName })
              : t("mc.notSignedIn")}
          </StatusBadge>
        </div>

        {deviceAuth ? (
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">
                {t("mc.deviceCodePrompt")} <strong>{deviceAuth.userCode}</strong>
              </span>
              <span className="mch-list-row__sub">{t("mc.waitingApproval")}</span>
            </div>
            <div className="mc-row">
              <Button
                kind="accent"
                onClick={() =>
                  void invokeOrFallback(
                    "open_external_url",
                    { url: deviceAuth.verificationUrlComplete },
                    () => window.open(deviceAuth.verificationUrlComplete, "_blank"),
                  )
                }
              >
                {t("mc.openLinkPage")}
              </Button>
              <Button kind="ghost" onClick={() => setDeviceAuth(null)}>
                {t("mc.cancelSignIn")}
              </Button>
            </div>
          </div>
        ) : (
          <div className="mc-row">
            {mooncellarConfig.account ? (
              <Button kind="danger" disabled={mcBusy} onClick={() => void signOut()}>
                {t("mc.signOut")}
              </Button>
            ) : (
              <Button kind="accent" disabled={mcBusy} onClick={() => void startSignIn()}>
                {t("mc.signIn")}
              </Button>
            )}
          </div>
        )}

        <ToggleSwitch
          label={t("mc.scrobblingLabel")}
          checked={mooncellarConfig.scrobblingEnabled}
          onChange={(checked) => void saveMcConfig({ scrobblingEnabled: checked }, true)}
        />
        <p className="mc-caption">{t("mc.scrobblingHint")}</p>

        <ToggleSwitch
          label={t("mc.adultConsentLabel")}
          checked={mooncellarConfig.adultConsent}
          onChange={(checked) => void saveMcConfig({ adultConsent: checked }, true)}
        />

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">{t("mc.apiUrlLabel")}</span>
            <Input value={apiBaseUrl} onChange={setApiBaseUrl} />
          </div>
          <div className="mch-field-col">
            <span className="mch-field-label">{t("mc.webUrlLabel")}</span>
            <Input value={webBaseUrl} onChange={setWebBaseUrl} />
          </div>
        </div>

        <div className="mc-row">
          <Button
            kind="ghost"
            disabled={mcBusy}
            onClick={() =>
              void saveMcConfig({
                apiBaseUrl: apiBaseUrl.trim() || "https://api.mooncellar.space",
                webBaseUrl: webBaseUrl.trim() || "https://mooncellar.space",
                defaultDownloadDir: defaultDownloadDir.trim() || undefined,
              })
            }
          >
            {t("mc.saveConfig")}
          </Button>
        </div>
      </Box>
      )}

      {activeTab === "sources" && (
      <>
      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("mc.sourcesTitle")}</SectionTitle>
            <p className="mc-caption">{t("mc.sourcesCaption")}</p>
          </div>
          <div className="mc-row">
            <Button
              kind="ghost"
              disabled={mcBusy}
              onClick={() => {
                setImportSourcesText("");
                setImportSourcesOpen(true);
              }}
            >
              {t("mc.importSourcesJson")}
            </Button>
            {mooncellarConfig.sources.length > 0 && (
              <>
                <Button kind="ghost" disabled={mcBusy} onClick={exportSourcesJson}>
                  {t("mc.exportSourcesJson")}
                </Button>
                <Button kind="ghost" disabled={mcBusy} onClick={() => void syncAllSources()}>
                  {t("mc.syncAllSources")}
                </Button>
              </>
            )}
          </div>
        </div>

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">{t("mc.defaultDownloadDir")}</span>
            <div className="mc-row">
              <PathPicker
                mode="dir"
                value={defaultDownloadDir}
                onChange={setDefaultDownloadDir}
                placeholder={t("mc.defaultDownloadDirPlaceholder")}
                title={t("mc.defaultDownloadDir")}
              />
              <Button
                kind="ghost"
                disabled={mcBusy}
                onClick={() =>
                  void saveMcConfig({
                    defaultDownloadDir: defaultDownloadDir.trim() || undefined,
                  })
                }
              >
                {t("common.save")}
              </Button>
            </div>
          </div>
          <div className="mch-field-col">
            <div className="mc-row mc-row--between">
              <span className="mch-field-label">{t("mc.torrentHandlerLabel")}</span>
              <div className="mc-row">
                <StatusBadge tone={aria2cAvailable ? "positive" : "attention"}>
                  {aria2cAvailable ? t("mc.aria2cAvailable") : t("mc.aria2cMissing")}
                </StatusBadge>
                {!aria2cAvailable && onOpenPackagesTools && (
                  <Button kind="ghost" onClick={onOpenPackagesTools}>
                    {t("wine.installWinetricksBtn")}
                  </Button>
                )}
              </div>
            </div>
            <Segmented
              items={[t("mc.torrentSystem"), t("mc.torrentAria2c")]}
              current={mooncellarConfig.torrentHandler === "aria2c" ? 1 : 0}
              onChange={(idx) =>
                void saveMcConfig(
                  { torrentHandler: (idx === 1 ? "aria2c" : "system") as TorrentHandler },
                  true,
                )
              }
            />
          </div>
        </div>

        <div className="mch-field-col">
          <div className="mc-row mc-row--between">
            <span className="mch-field-label">{t("mc.speedLimitLabel")}</span>
            <StatusBadge tone={mooncellarConfig.downloadSpeedLimitKbps ? "accent" : "positive"}>
              {mooncellarConfig.downloadSpeedLimitKbps
                ? t("mc.speedLimitActive", {
                    mb: formatLimitMb(mooncellarConfig.downloadSpeedLimitKbps),
                  })
                : t("mc.speedLimitUnlimited")}
            </StatusBadge>
          </div>
          <div className="mc-row">
            <Input
              value={speedLimitMb}
              onChange={setSpeedLimitMb}
              placeholder={t("mc.speedLimitPlaceholder")}
              onKeyDown={(e) => {
                if (e.key === "Enter") saveSpeedLimitFromInput();
              }}
            />
            <Button kind="ghost" disabled={mcBusy} onClick={saveSpeedLimitFromInput}>
              {t("common.save")}
            </Button>
          </div>
          <div className="mc-row" style={{ flexWrap: "wrap", gap: "var(--gap-x1)" }}>
            {[
              { label: t("mc.speedLimitUnlimited"), kbps: undefined },
              { label: "1 MB/s", kbps: 1024 },
              { label: "5 MB/s", kbps: 5120 },
              { label: "10 MB/s", kbps: 10240 },
              { label: "25 MB/s", kbps: 25600 },
              { label: "50 MB/s", kbps: 51200 },
            ].map((preset) => {
              const active =
                (preset.kbps ?? 0) === (mooncellarConfig.downloadSpeedLimitKbps ?? 0);
              return (
                <Button
                  key={preset.label}
                  kind={active ? "accent" : "ghost"}
                  disabled={mcBusy}
                  onClick={() => void saveMcConfig({ downloadSpeedLimitKbps: preset.kbps }, true)}
                >
                  {preset.label}
                </Button>
              );
            })}
          </div>
          <span className="mc-caption">{t("mc.speedLimitHint")}</span>
        </div>

        <Segmented
          items={[
            t("mc.sourceKindUrl"),
            t("mc.sourceKindFile"),
            t("mc.sourceKindXenforo"),
            t("mc.sourceKindTorrentApi"),
            t("mc.sourceKindInternetArchive"),
            t("mc.sourceKindHttpIndex"),
            t("mc.sourceKindBrowserSearch"),
          ]}
          current={newSourceKindIdx}
          onChange={setNewSourceKindIdx}
        />

        <div className="mc-row">
          <Input
            value={newSourceName}
            onChange={setNewSourceName}
            placeholder={t("mc.sourceNamePlaceholder")}
          />
          {newSourceKindIdx === 1 ? (
            <PathPicker
              mode="file"
              value={newSourceLocation}
              onChange={setNewSourceLocation}
              placeholder={t("mc.sourceLocationPlaceholder")}
              onKeyDown={(e) => {
                if (e.key === "Enter") void addSource();
              }}
            />
          ) : (
            <Input
              value={newSourceLocation}
              onChange={setNewSourceLocation}
              placeholder={
                SOURCE_KINDS[newSourceKindIdx] === "internetArchive"
                  ? t("mc.sourceLocationPlaceholderIa")
                  : SOURCE_KINDS[newSourceKindIdx] === "httpIndex"
                    ? t("mc.sourceLocationPlaceholderHttpIndex")
                    : SOURCE_KINDS[newSourceKindIdx] === "browserSearch"
                      ? t("mc.sourceLocationPlaceholderBrowserSearch")
                      : t("mc.sourceLocationPlaceholder")
              }
              onKeyDown={(e) => {
                if (e.key === "Enter") void addSource();
              }}
            />
          )}
          <Button
            kind="accent"
            disabled={mcBusy || !newSourceLocation.trim()}
            onClick={() => void addSource()}
          >
            {t("mc.addSource")}
          </Button>
        </div>

        {SOURCE_KINDS[newSourceKindIdx] === "browserSearch" && (
          <div className="mch-field-col">
            <span className="mc-caption">{t("mc.browserSearchHint")}</span>
            {newSourceLocation.trim() && (
              <span className="mc-caption" style={{ wordBreak: "break-all" }}>
                {t("mc.browserSearchPreview")}{" "}
                <code>{buildBrowserSearchUrl(newSourceLocation, "Elden Ring")}</code>
              </span>
            )}
          </div>
        )}

        {newSourceKindIdx === 1 && (
          <div className="mch-field-col">
            <span className="mch-field-label">{t("mc.sourceUpdateCmdLabel")}</span>
            <PathPicker
              mode="file"
              value={newSourceUpdateCmd}
              onChange={setNewSourceUpdateCmd}
              placeholder={t("mc.sourceUpdateCmdPlaceholder")}
              title={t("mc.sourceUpdateCmdLabel")}
            />
          </div>
        )}

        {mooncellarConfig.sources.length === 0 ? (
          <p className="mc-caption">{t("mc.noSources")}</p>
        ) : (
          <div className="mch-list">
            {mooncellarConfig.sources.map((src) => (
              <div className="mch-list-row" key={src.id}>
                <div className="mch-list-row__main">
                  <span className="mch-list-row__title">
                    {src.name}{" "}
                    <span className="mc-caption">
                      (
                      {src.kind === "browserSearch"
                        ? t("mc.sourceBrowserSearch")
                        : src.kind === "xenforo" ||
                            src.kind === "torrentApi" ||
                            (src.kind === "internetArchive" && src.itemCount === 0)
                          ? t("mc.sourceLive")
                          : t("mc.sourceItems", { count: src.itemCount })}
                      )
                    </span>
                  </span>
                  <span className="mch-list-row__sub">
                    [{src.kind}] {src.location}
                    {src.updateCommand ? ` · ↻ ${src.updateCommand}` : ""}
                  </span>
                </div>
                <div className="mc-row">
                  <ToggleSwitch
                    label=""
                    checked={src.enabled}
                    onChange={(en) => void toggleSource(src.id, en)}
                  />
                  {src.kind === "file" && (
                    <Button
                      kind="ghost"
                      disabled={mcBusy}
                      onClick={() => {
                        setScriptEditTarget({ id: src.id, name: src.name });
                        setScriptEditValue(src.updateCommand ?? "");
                      }}
                    >
                      {t("mc.sourceEditScript")}
                    </Button>
                  )}
                  {src.kind !== "browserSearch" && (
                    <Button
                      kind="ghost"
                      disabled={mcBusy}
                      onClick={() => void syncSource(src.id)}
                    >
                      {t("mc.syncSource")}
                    </Button>
                  )}
                  <Button
                    kind="danger"
                    disabled={mcBusy}
                    onClick={() => void removeSource(src.id)}
                  >
                    {t("mc.removeSource")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </Box>

      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("jackett.title")}</SectionTitle>
            <p className="mc-caption">{t("jackett.caption")}</p>
          </div>
          <StatusBadge
            tone={
              mooncellarConfig.jackettUrl?.trim() && mooncellarConfig.jackettApiKey?.trim()
                ? "positive"
                : "neutral"
            }
          >
            {mooncellarConfig.jackettUrl?.trim() && mooncellarConfig.jackettApiKey?.trim()
              ? t("jackett.active")
              : t("jackett.inactive")}
          </StatusBadge>
        </div>

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">{t("jackett.urlLabel")}</span>
            <Input
              value={jackettUrl}
              onChange={setJackettUrl}
              placeholder={t("jackett.urlPlaceholder")}
            />
          </div>
          <div className="mch-field-col">
            <span className="mch-field-label">{t("jackett.apiKeyLabel")}</span>
            <Input
              value={jackettApiKey}
              onChange={setJackettApiKey}
              placeholder={t("jackett.apiKeyPlaceholder")}
            />
          </div>
        </div>

        <div className="mc-row">
          <Button kind="accent" disabled={mcBusy} onClick={() => void saveJackettSettings()}>
            {t("common.save")}
          </Button>
          <Button
            kind="ghost"
            disabled={jackettTesting || !jackettUrl.trim() || !jackettApiKey.trim()}
            onClick={() => void testJackett()}
          >
            {jackettTesting ? t("shell.busy") : t("jackett.test")}
          </Button>
        </div>
      </Box>
      </>
      )}

      {activeTab === "siteAuth" && (
      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("siteAuth.title")}</SectionTitle>
            <p className="mc-caption">{t("siteAuth.caption")}</p>
          </div>
          <div className="mc-row">
            <Button
              kind="ghost"
              disabled={authBusy || Object.keys(siteAuth.sites).length === 0}
              onClick={exportSiteAuthJson}
            >
              {t("siteAuth.exportJson")}
            </Button>
            <Button
              kind="ghost"
              disabled={authBusy}
              onClick={() => setImportAuthOpen(true)}
            >
              {t("siteAuth.importJson")}
            </Button>
          </div>
        </div>

        {sourceDomains.length > 0 && (
          <ChipList>
            {sourceDomains.map((item) => (
              <Chip
                key={item.domain}
                active={authDomain.trim().toLowerCase() === item.domain}
                check
                title={item.domain}
                onClick={() => loadSiteIntoForm(item.domain)}
              >
                {item.label}
              </Chip>
            ))}
          </ChipList>
        )}

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">Domain</span>
            <Input
              value={authDomain}
              onChange={setAuthDomain}
              placeholder={t("siteAuth.domainPlaceholder")}
            />
          </div>
          <div className="mch-field-col">
            <span className="mch-field-label">{t("siteAuth.userAgentLabel")}</span>
            <Input
              value={authUserAgent}
              onChange={setAuthUserAgent}
              placeholder={t("siteAuth.userAgentPlaceholder")}
            />
          </div>
        </div>

        <div className="mch-field-col">
          <span className="mch-field-label">{t("siteAuth.cookieLabel")}</span>
          <Textarea
            rows={5}
            spellCheck={false}
            value={authCookie}
            onChange={setAuthCookie}
            placeholder={t("siteAuth.cookiePlaceholder")}
          />
        </div>

        <div className="mch-field-col">
          <span className="mch-field-label">{t("siteAuth.authLabel")}</span>
          <Input
            value={authToken}
            onChange={setAuthToken}
            placeholder={t("siteAuth.authPlaceholder")}
          />
        </div>

        <div className="mc-row">
          <Button
            kind="accent"
            disabled={authBusy || !authDomain.trim()}
            onClick={() => void saveSiteAuth()}
          >
            {t("siteAuth.save")}
          </Button>
          <Button
            kind="ghost"
            disabled={authBusy || !authDomain.trim()}
            onClick={() => void openSiteInBrowser(authDomain)}
          >
            {t("siteAuth.openBrowser")}
          </Button>
          {isTauri && (
            <Button
              kind="ghost"
              disabled={authBusy || !authDomain.trim()}
              onClick={() => void importCookiesFromBrowser(authDomain)}
            >
              {t("siteAuth.importBrowser")}
            </Button>
          )}
        </div>

        {Object.keys(siteAuth.sites).length === 0 ? (
          <p className="mc-caption">{t("siteAuth.empty")}</p>
        ) : (
          <div className="mch-list">
            {Object.values(siteAuth.sites).map((entry) => (
              <div className="mch-list-row" key={entry.domain}>
                <div className="mch-list-row__main">
                  <span className="mch-list-row__title">
                    {entry.domain}{" "}
                    {entry.lastStatus && (
                      <StatusBadge
                        tone={
                          entry.lastStatus === "ok"
                            ? "positive"
                            : entry.lastStatus === "search_only"
                              ? "attention"
                              : "negative"
                        }
                      >
                        {entry.lastStatus}
                      </StatusBadge>
                    )}
                  </span>
                  <span className="mch-list-row__sub">
                    {entry.cookie ? "Cookie set" : "No cookie"}
                    {entry.userAgent ? " · Custom UA" : ""}
                    {entry.authorization ? " · Token set" : ""}
                  </span>
                </div>
                <div className="mc-row">
                  <Button
                    kind="ghost"
                    disabled={authBusy}
                    onClick={() => void testSiteAuth(entry.domain)}
                  >
                    {t("siteAuth.test")}
                  </Button>
                  <Button
                    kind="ghost"
                    disabled={authBusy}
                    onClick={() => loadSiteIntoForm(entry.domain)}
                  >
                    {t("siteAuth.edit")}
                  </Button>
                  <Button
                    kind="danger"
                    disabled={authBusy}
                    onClick={() => void removeSiteAuth(entry.domain)}
                  >
                    {t("siteAuth.remove")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </Box>
      )}

      <Modal
        open={importSourcesOpen}
        title={t("mc.importSourcesTitle")}
        onClose={() => {
          if (!mcBusy) setImportSourcesOpen(false);
        }}
        footer={
          <div className="mch-modal-footer-row">
            <div className="mc-row">
              <Button kind="ghost" disabled={mcBusy} onClick={() => void pasteSourcesFromClipboard()}>
                {t("mc.pasteClipboard")}
              </Button>
              <Button
                kind="ghost"
                disabled={mcBusy}
                onClick={() => sourcesFileInputRef.current?.click()}
              >
                {t("mc.loadJsonFile")}
              </Button>
            </div>
            <div className="mc-row">
              <Button
                kind="ghost"
                disabled={mcBusy}
                onClick={() => setImportSourcesOpen(false)}
              >
                {t("common.cancel")}
              </Button>
              <Button
                kind="accent"
                disabled={mcBusy || !importSourcesText.trim()}
                onClick={() => void importSourcesFromJson()}
              >
                {t("mc.importSourcesAction")}
              </Button>
            </div>
          </div>
        }
      >
        <div className="mch-field-col">
          <p className="mc-caption">{t("mc.importSourcesHint")}</p>
          <input
            ref={sourcesFileInputRef}
            type="file"
            accept=".json,application/json"
            style={{ display: "none" }}
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              void file.text().then(setImportSourcesText);
              e.target.value = "";
            }}
          />
          <Textarea
            rows={9}
            spellCheck={false}
            value={importSourcesText}
            onChange={setImportSourcesText}
            placeholder={t("mc.importSourcesPlaceholder")}
          />
        </div>
      </Modal>

      <Modal
        open={Boolean(scriptEditTarget)}
        title={
          scriptEditTarget
            ? t("mc.sourceEditScriptTitle", { name: scriptEditTarget.name })
            : ""
        }
        onClose={() => {
          if (!mcBusy) setScriptEditTarget(null);
        }}
        footer={
          <div className="mc-row">
            <Button kind="ghost" disabled={mcBusy} onClick={() => setScriptEditTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button kind="accent" disabled={mcBusy} onClick={() => void saveSourceScript()}>
              {t("common.save")}
            </Button>
          </div>
        }
      >
        <div className="mch-field-col">
          <p className="mc-caption">{t("mc.sourceEditScriptHint")}</p>
          <PathPicker
            mode="file"
            value={scriptEditValue}
            onChange={setScriptEditValue}
            placeholder={t("mc.sourceUpdateCmdPlaceholder")}
            title={t("mc.sourceUpdateCmdLabel")}
          />
        </div>
      </Modal>

      <Modal
        open={importAuthOpen}
        title={t("siteAuth.importTitle")}
        onClose={() => {
          if (!authBusy) setImportAuthOpen(false);
        }}
        footer={
          <div className="mch-modal-footer-row">
            <div className="mc-row">
              <Button kind="ghost" disabled={authBusy} onClick={() => void pasteAuthFromClipboard()}>
                {t("mc.pasteClipboard")}
              </Button>
              <Button
                kind="ghost"
                disabled={authBusy}
                onClick={() => authFileInputRef.current?.click()}
              >
                {t("mc.loadJsonFile")}
              </Button>
            </div>
            <div className="mc-row">
              <Button
                kind="ghost"
                disabled={authBusy}
                onClick={() => setImportAuthOpen(false)}
              >
                {t("common.cancel")}
              </Button>
              <Button
                kind="accent"
                disabled={authBusy || !importAuthText.trim()}
                onClick={() => void importSiteAuthFromJson()}
              >
                {t("mc.importSourcesAction")}
              </Button>
            </div>
          </div>
        }
      >
        <div className="mch-field-col">
          <p className="mc-caption">{t("siteAuth.importHint")}</p>
          <input
            ref={authFileInputRef}
            type="file"
            accept=".json,application/json"
            style={{ display: "none" }}
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              void file.text().then(setImportAuthText);
              e.target.value = "";
            }}
          />
          <Textarea
            rows={9}
            spellCheck={false}
            value={importAuthText}
            onChange={setImportAuthText}
            placeholder={t("siteAuth.importPlaceholder")}
          />
        </div>
      </Modal>
    </>
  );

  if (tvMode) {
    return (
      <TvTwoPane
        title={t("settings.title")}
        subtitle={isSteamOsGamingMode ? t("uiMode.steamosDetected") : undefined}
        items={settingsTabs.map((item) => ({
          id: item.key,
          label: item.label,
        }))}
        activeId={activeTab}
        onSelect={(id) => setActiveTab(id as SettingsTab)}
        railFooter={
          <Button kind="ghost" onClick={onBack}>
            {t("common.back")}
          </Button>
        }
      >
        {sectionsContent}
      </TvTwoPane>
    );
  }

  return sectionsContent;
}
