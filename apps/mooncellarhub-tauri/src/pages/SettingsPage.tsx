import { useEffect, useState } from "react";
import { DEFAULT_LAUNCHER_EXECUTABLE_SPECS } from "../lib/emulators";
import { LOCALE_OPTIONS, useI18n, type Locale } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  SectionTitle,
  Segmented,
  Select,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  CompatTool,
  DeviceCodeResponse,
  DeviceTokenPoll,
  MoonCellarConfig,
  PrefixLists,
  SiteAuthEntry,
  SiteAuthStore,
  SiteAuthTestResult,
  SourceKind,
  TorrentHandler,
  TrayStatus,
} from "../types";

export function SettingsPage({
  locale,
  dataDir,
  gpu,
  tray,
  isTauri,
  mooncellarConfig,
  defaultLauncherExecutables,
  runners,
  protonTools,
  onChangeLocale,
  onSetCloseToTray,
  onMooncellarConfigChanged,
  onSaveDefaultLauncherExecutables,
  onQuit,
  onCopy,
  onNotify,
  onBack,
}: {
  locale: Locale;
  dataDir: string;
  gpu: string;
  tray: TrayStatus;
  isTauri: boolean;
  mooncellarConfig: MoonCellarConfig;
  defaultLauncherExecutables: Record<string, string>;
  runners: PrefixLists;
  protonTools: CompatTool[];
  onChangeLocale: (next: Locale) => void;
  onSetCloseToTray: (closeToTray: boolean) => void;
  onMooncellarConfigChanged: (next: MoonCellarConfig) => void;
  onSaveDefaultLauncherExecutables: (
    next: Record<string, string>,
  ) => Promise<Record<string, string>>;
  onQuit: () => void;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
  onBack: () => void;
}) {
  const { t } = useI18n();
  const exitOnClose = !tray.closeToTray;

  const [mcBusy, setMcBusy] = useState(false);
  const [deviceAuth, setDeviceAuth] = useState<DeviceCodeResponse | null>(null);
  const [apiBaseUrl, setApiBaseUrl] = useState(mooncellarConfig.apiBaseUrl);
  const [webBaseUrl, setWebBaseUrl] = useState(mooncellarConfig.webBaseUrl);
  const [defaultDownloadDir, setDefaultDownloadDir] = useState(
    mooncellarConfig.defaultDownloadDir ?? "",
  );
  const [aria2cAvailable, setAria2cAvailable] = useState<boolean | null>(null);

  const [newSourceName, setNewSourceName] = useState("");
  const [newSourceLocation, setNewSourceLocation] = useState("");
  const [newSourceKindIdx, setNewSourceKindIdx] = useState(0); // 0 = url, 1 = file

  const [siteAuth, setSiteAuth] = useState<SiteAuthStore>({ sites: {} });
  const [authBusy, setAuthBusy] = useState(false);
  const [authDomain, setAuthDomain] = useState("f95zone.to");
  const [authCookie, setAuthCookie] = useState("");
  const [authUserAgent, setAuthUserAgent] = useState("");
  const [authToken, setAuthToken] = useState("");
  const [loginWindowOpenFor, setLoginWindowOpenFor] = useState<string | null>(null);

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

  const openLoginWindow = async (domain: string) => {
    const dom = domain.trim();
    if (!dom) return;
    setAuthBusy(true);
    try {
      await invokeOrFallback("site_auth_open_login_window", { domain: dom }, () => null);
      setLoginWindowOpenFor(dom);
      onNotify(t("siteAuth.title"), t("siteAuth.windowOpened", { domain: dom }));
    } catch (err) {
      onNotify(t("siteAuth.title"), String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const captureWindowCookies = async (domain: string) => {
    const dom = domain.trim();
    if (!dom) return;
    setAuthBusy(true);
    try {
      const updated = await invokeOrFallback<SiteAuthStore>(
        "site_auth_capture_window_cookies",
        { domain: dom },
        () => siteAuth,
      );
      setSiteAuth(updated);
      setLoginWindowOpenFor(null);
      const saved = updated.sites[dom.toLowerCase()];
      if (saved) {
        setAuthCookie(saved.cookie);
      }
      onNotify(t("siteAuth.title"), t("siteAuth.captured", { domain: dom }));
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
  }, [mooncellarConfig]);

  useEffect(() => {
    void invokeOrFallback<boolean>("mooncellar_has_aria2c", undefined, () => false).then(
      setAria2cAvailable,
    );
  }, []);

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
    const kind: SourceKind = newSourceKindIdx === 0 ? "url" : "file";
    setMcBusy(true);
    try {
      const next = await invokeOrFallback<MoonCellarConfig>(
        "mooncellar_add_source",
        { name: newSourceName.trim(), kind, location },
        () => mooncellarConfig,
      );
      onMooncellarConfigChanged(next);
      setNewSourceName("");
      setNewSourceLocation("");
      onNotify("MoonCellar", t("mc.configSaved"));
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

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>{t("settings.title")}</SectionTitle>
          <Button kind="ghost" onClick={onBack}>
            {t("common.back")}
          </Button>
        </div>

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

        <div className="mch-grid-2">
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
              <div className="mch-field-col" key={spec.key}>
                <span className="mch-field-label">
                  {spec.label}{" "}
                  <span className="mc-caption">({spec.sub})</span>
                </span>
                <Input
                  value={value}
                  placeholder={detected || spec.placeholder}
                  onChange={(nextVal) =>
                    setExecDraft((prev) => ({ ...prev, [spec.key]: nextVal }))
                  }
                />
                {detected && !value.trim() && (
                  <span className="mc-caption">
                    {t("settings.defaultExecDetectedHint", { value: detected })}
                  </span>
                )}
                {quickOptions.length > 0 && (
                  <div className="mc-row" style={{ flexWrap: "wrap" }}>
                    {quickOptions.map((opt) => (
                      <Button
                        key={opt.value}
                        kind="ghost"
                        onClick={() =>
                          setExecDraft((prev) => ({ ...prev, [spec.key]: opt.value }))
                        }
                      >
                        {opt.label}
                      </Button>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </Box>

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

      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("mc.sourcesTitle")}</SectionTitle>
            <p className="mc-caption">{t("mc.sourcesCaption")}</p>
          </div>
          {mooncellarConfig.sources.length > 0 && (
            <Button kind="ghost" disabled={mcBusy} onClick={() => void syncAllSources()}>
              {t("mc.syncAllSources")}
            </Button>
          )}
        </div>

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">{t("mc.defaultDownloadDir")}</span>
            <Input
              value={defaultDownloadDir}
              onChange={setDefaultDownloadDir}
              placeholder={t("mc.defaultDownloadDirPlaceholder")}
            />
          </div>
          <div className="mch-field-col">
            <div className="mc-row mc-row--between">
              <span className="mch-field-label">{t("mc.torrentHandlerLabel")}</span>
              {aria2cAvailable !== null && (
                <StatusBadge tone={aria2cAvailable ? "positive" : "attention"}>
                  {aria2cAvailable ? t("mc.aria2cAvailable") : t("mc.aria2cMissing")}
                </StatusBadge>
              )}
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

        <Segmented
          items={[t("mc.sourceKindUrl"), t("mc.sourceKindFile")]}
          current={newSourceKindIdx}
          onChange={setNewSourceKindIdx}
        />

        <div className="mc-row">
          <Input
            value={newSourceName}
            onChange={setNewSourceName}
            placeholder={t("mc.sourceNamePlaceholder")}
          />
          <Input
            value={newSourceLocation}
            onChange={setNewSourceLocation}
            placeholder={t("mc.sourceLocationPlaceholder")}
            onKeyDown={(e) => {
              if (e.key === "Enter") void addSource();
            }}
          />
          <Button
            kind="accent"
            disabled={mcBusy || !newSourceLocation.trim()}
            onClick={() => void addSource()}
          >
            {t("mc.addSource")}
          </Button>
        </div>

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
                      ({t("mc.sourceItems", { count: src.itemCount })})
                    </span>
                  </span>
                  <span className="mch-list-row__sub">
                    [{src.kind}] {src.location}
                  </span>
                </div>
                <div className="mc-row">
                  <ToggleSwitch
                    label=""
                    checked={src.enabled}
                    onChange={(en) => void toggleSource(src.id, en)}
                  />
                  <Button
                    kind="ghost"
                    disabled={mcBusy}
                    onClick={() => void syncSource(src.id)}
                  >
                    {t("mc.syncSource")}
                  </Button>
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
            <SectionTitle>{t("siteAuth.title")}</SectionTitle>
            <p className="mc-caption">{t("siteAuth.caption")}</p>
          </div>
          <div className="mc-row">
            <Button kind="ghost" onClick={() => loadSiteIntoForm("f95zone.to")}>
              F95Zone
            </Button>
            <Button kind="ghost" onClick={() => loadSiteIntoForm("dl.rpdl.net")}>
              RPDL
            </Button>
          </div>
        </div>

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
          <textarea
            className="mc-input"
            rows={3}
            style={{ width: "100%", fontFamily: "monospace", fontSize: 12, resize: "vertical" }}
            value={authCookie}
            onChange={(e) => setAuthCookie(e.target.value)}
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
          {isTauri && (
            <>
              <Button
                kind="ghost"
                disabled={authBusy || !authDomain.trim()}
                onClick={() => void openLoginWindow(authDomain)}
              >
                {t("siteAuth.signInWindow")}
              </Button>
              {loginWindowOpenFor && (
                <Button
                  kind="accent"
                  disabled={authBusy}
                  onClick={() => void captureWindowCookies(loginWindowOpenFor)}
                >
                  {t("siteAuth.captureCookies")}
                </Button>
              )}
            </>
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
  );
}
