import { Suspense, lazy, memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatSpeed, isActiveDownload } from "./lib/downloads";
import {
  getDownloadsSnapshot,
  setDownloadsSnapshot,
  setProgressSnapshot,
  useDownloadsSummary,
} from "./lib/liveStore";
import {
  buildLauncherDraft,
  inputFromDownloadTask,
  inputFromLegendaryGame,
  inputFromMoonCellarGame,
  type LauncherCreationInput,
  type LauncherEditorContext,
} from "./lib/launcherCreation";
import {
  LOCALE_OPTIONS,
  normalizeLocale,
  translate,
  useI18n,
  type Locale,
} from "./lib/i18n";
import { invokeOrFallback, isTauriRuntime } from "./lib/tauri";
import { useTvLibraryView, useUiMode } from "./lib/uiMode";
import { AppUpdateBanner } from "./components/AppUpdateBanner";
import { TvDownloadsView } from "./components/tv/TvDownloadsView";
import { TvLibraryView } from "./components/tv/TvLibraryView";
import { TvLogsView } from "./components/tv/TvLogsView";
import { TvShell, type TvNavItem } from "./components/tv/TvShell";
import {
  BrandLogo,
  Button,
  Icon,
  Segmented,
  StatusBadge,
  ToastHost,
  useGamepadActions,
  useGamepadNav,
  type IconName,
  type ToastItem,
  type TvHudPrompt,
} from "./mooncellar-ui";
import "./mooncellarhub.css";
import { LaunchersPage } from "./pages/LaunchersPage";
import type { SettingsTab } from "./pages/SettingsPage";

const EditorPage = lazy(() =>
  import("./pages/EditorPage").then((m) => ({ default: m.EditorPage })),
);
const DownloadsPage = lazy(() =>
  import("./pages/DownloadsPage").then((m) => ({ default: m.DownloadsPage })),
);
const LegendaryPage = lazy(() =>
  import("./pages/LegendaryPage").then((m) => ({ default: m.LegendaryPage })),
);
const LogsPage = lazy(() => import("./pages/LogsPage").then((m) => ({ default: m.LogsPage })));
const MoonCellarPage = lazy(() =>
  import("./pages/MoonCellarPage").then((m) => ({ default: m.MoonCellarPage })),
);
const PackagesPage = lazy(() =>
  import("./pages/PackagesPage").then((m) => ({ default: m.PackagesPage })),
);
const SettingsPage = lazy(() =>
  import("./pages/SettingsPage").then((m) => ({ default: m.SettingsPage })),
);
const WinePage = lazy(() => import("./pages/WinePage").then((m) => ({ default: m.WinePage })));

const HeaderDownloadsButton = memo(function HeaderDownloadsButton({
  active,
  onClick,
}: {
  active: boolean;
  onClick: () => void;
}) {
  const { t } = useI18n();
  const { activeCount, activeSpeed } = useDownloadsSummary();

  return (
    <span className={`mch-logs-btn${active ? " mch-logs-btn--active" : ""}`}>
      <Button
        kind={active ? "accent" : "ghost"}
        onClick={onClick}
        title={t("downloads.title")}
      >
        <svg
          xmlns="http://www.w3.org/2000/svg"
          viewBox="0 0 24 24"
          width={16}
          height={16}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.8"
          strokeLinecap="round"
          strokeLinejoin="round"
          aria-hidden="true"
        >
          <path d="M12 3v12m0 0l-4-4m4 4l4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
        </svg>
        {activeCount > 0 && activeSpeed > 0
          ? formatSpeed(activeSpeed)
          : t("downloads.navLabel")}
      </Button>
      {activeCount > 0 && (
        <span className="mch-logs-btn__badge" aria-hidden="true">
          {activeCount > 99 ? "99+" : activeCount}
        </span>
      )}
    </span>
  );
});
import type {
  AppReleaseInfo,
  AppState,
  AppUpdateConfig,
  AppUpdateStatus,
  ArtworkSyncResult,
  DownloadTask,
  ForceKillSummary,
  Launcher,
  LauncherArtwork,
  LegendGame,
  LegendaryUpdateInfo,
  MoonCellarConfig,
  MoonCellarGame,
  PackageUpdatesReport,
  PlaytimeUpdatedEvent,
  ProtonRelease,
  ReleaseAsset,
  RetroCoreCatalog,
  RunningLauncher,
  TrayStatus,
} from "./types";

const EMPTY_STATE: AppState = {
  dataDir: "~/.local/share/MoonCellarHub",
  language: "en",
  launchers: [],
  launcherIcons: {},
  launcherArtwork: {},
  launcherExports: {},
  launcherPlaytime: {},
  defaultLauncherExecutables: {},
  runningLaunchers: [],
  settingsCatalog: [],
  packages: { git: {}, release: {} },
  prefixes: { wine: [], proton: [], umu: [] },
  runners: { wine: [], proton: [], umu: [] },
  system: {
    gpu: "Web preview",
    tools: {
      steam: false,
      gamemoderun: false,
      mangohud: false,
      vkbasalt: false,
      strangle: false,
      gamescope: false,
      obsGamecapture: false,
      winetricks: false,
      legendary: false,
      retroarch: false,
      flatpak: false,
      umuRun: false,
    },
    steamWine: [],
    steamNative: [],
    protonBuilds: [],
    retroCores: [],
  },
  legendarySignedIn: false,
  legendaryAccountId: null,
  legendaryDefaultDir: "~/Games",
  legendaryStatus: {
    installed: false,
    binaryPath: null,
    version: null,
    inPath: false,
    installDir: "~/.local/bin",
    installDirInPath: false,
    pathHint: 'export PATH="$HOME/.local/bin:$PATH"',
  },
  winetricksStatus: {
    installed: false,
    binaryPath: null,
    version: null,
    inPath: false,
    installDir: "~/.local/bin",
    installDirInPath: false,
    pathHint: 'export PATH="$HOME/.local/bin:$PATH"',
  },
  aria2cStatus: {
    installed: false,
    binaryPath: null,
    version: null,
    inPath: false,
    installDir: "~/.local/bin",
    installDirInPath: false,
    pathHint: 'export PATH="$HOME/.local/bin:$PATH"',
  },
  luxtorpeda: {
    installed: false,
    path: null,
    compatibilityDir: "~/.local/share/Steam/compatibilitytools.d",
  },
  umu: {
    installed: false,
    managed: false,
    umuPath: null,
    umuVersion: null,
    eacInstalled: false,
    beInstalled: false,
    componentsVersion: null,
    compatibilityDir: "~/.local/share/Steam/compatibilitytools.d",
    protonTools: [],
  },
  faugusSources: [],
  lutrisSources: [],
  wlibSources: [],
  legacyHlu: null,
  steamAccounts: [],
};

export function App() {
  const { locale, setLocale, t } = useI18n();
  const [tab, setTab] = useState(0);
  const [headerView, setHeaderView] = useState<
    "settings" | "logs" | "downloads" | "editor" | null
  >(null);
  const [settingsInitialTab, setSettingsInitialTab] = useState<SettingsTab>("general");
  const [packagesInitialSection, setPackagesInitialSection] = useState(0);
  const [state, setState] = useState<AppState>(EMPTY_STATE);
  const [draft, setDraft] = useState<Launcher>(
    () => buildLauncherDraft(undefined, { defaultLauncherExecutables: {} }).draft,
  );
  const [editingName, setEditingName] = useState<string | null>(null);
  const [editorContext, setEditorContext] = useState<LauncherEditorContext | null>(null);
  const [editorReturnView, setEditorReturnView] = useState<
    "settings" | "logs" | "downloads" | null
  >(null);
  const [detectedEmulators, setDetectedEmulators] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [retroCatalogRev, setRetroCatalogRev] = useState(0);
  const [packageUpdates, setPackageUpdates] = useState<PackageUpdatesReport | null>(null);
  const [checkingPackageUpdates, setCheckingPackageUpdates] = useState(false);
  const [appUpdateStatus, setAppUpdateStatus] = useState<AppUpdateStatus | null>(null);
  const [appUpdateChecking, setAppUpdateChecking] = useState(false);
  const [appUpdateInstalling, setAppUpdateInstalling] = useState(false);
  const [appUpdateDismissed, setAppUpdateDismissed] = useState(false);
  const autoDownloadTriggeredTagRef = useRef<string | null>(null);
  const [retroUpdatesCount, setRetroUpdatesCount] = useState(0);
  const retroUpdatesCountRef = useRef(0);
  retroUpdatesCountRef.current = retroUpdatesCount;
  const [gamepadName, setGamepadName] = useState<string | null>(null);
  useEffect(() => {
    void invokeOrFallback<string | null>("get_connected_gamepad", undefined, () => null).then(
      (name) => {
        if (name) setGamepadName(name);
      },
    );
  }, []);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [tray, setTray] = useState<TrayStatus>({ available: false, closeToTray: true });
  const [artworkRev, setArtworkRev] = useState(0);
  const [artworkRevs, setArtworkRevs] = useState<Record<string, number>>({});
  const [mooncellarConfig, setMooncellarConfig] = useState<MoonCellarConfig>({
    apiBaseUrl: "https://api.mooncellar.space",
    webBaseUrl: "https://mooncellar.space",
    scrobblingEnabled: true,
    adultConsent: false,
    torrentHandler: "system",
    sources: [],
  });

  useEffect(() => {
    void invokeOrFallback<MoonCellarConfig>(
      "get_mooncellar_config",
      undefined,
      () => ({
        apiBaseUrl: "https://api.mooncellar.space",
        webBaseUrl: "https://mooncellar.space",
        scrobblingEnabled: true,
        adultConsent: false,
        torrentHandler: "system",
        sources: [],
      }),
    ).then(setMooncellarConfig);
    void invokeOrFallback<DownloadTask[]>("mooncellar_list_downloads", undefined, () => []).then(
      setDownloadsSnapshot,
    );
    void invokeOrFallback<Record<string, string>>("detect_emulators", {}, () => ({})).then(
      setDetectedEmulators,
    );
  }, []);

  const openLauncherCreator = useCallback(
    (
      input?: LauncherCreationInput,
      returnView: "settings" | "logs" | "downloads" | null = null,
    ) => {
      const { draft: nextDraft, context } = buildLauncherDraft(input, {
        defaultLauncherExecutables: state.defaultLauncherExecutables,
        detectedEmulators,
        hasUmuRun: state.system.tools.umuRun,
      });
      setDraft(nextDraft);
      setEditingName(null);
      setEditorContext(context);
      setEditorReturnView(returnView);
      setHeaderView("editor");
    },
    [detectedEmulators, state.defaultLauncherExecutables, state.system.tools.umuRun],
  );

  const openLauncherEditor = useCallback((launcher: Launcher) => {
    setDraft(structuredClone(launcher));
    setEditingName(launcher.name);
    setEditorContext(null);
    setEditorReturnView(null);
    setHeaderView("editor");
  }, []);

  const handleArtworkUpdated = useCallback(
    (
      name: string,
      artwork: LauncherArtwork,
      iconDataUrl?: string | null,
      sgdbGameId?: number | null,
    ) => {
      setArtworkRevs((prev) => ({ ...prev, [name]: (prev[name] ?? 0) + 1 }));
      setState((prev) => {
        const nextIcons = { ...prev.launcherIcons };
        if (iconDataUrl === "") {
          delete nextIcons[name];
        } else if (iconDataUrl) {
          nextIcons[name] = iconDataUrl;
        }
        const nextLaunchers =
          typeof sgdbGameId === "number"
            ? prev.launchers.map((l) =>
                l.name === name ? { ...l, info: { ...l.info, sgdbId: sgdbGameId } } : l,
              )
            : prev.launchers;
        return {
          ...prev,
          launchers: nextLaunchers,
          launcherIcons: nextIcons,
          launcherArtwork: { ...prev.launcherArtwork, [name]: artwork },
        };
      });
      if (typeof sgdbGameId === "number") {
        setDraft((prev) =>
          prev.name.trim() === name ? { ...prev, info: { ...prev.info, sgdbId: sgdbGameId } } : prev,
        );
      }
    },
    [],
  );

  const totalPackageUpdates = (packageUpdates?.totalUpdatesCount ?? 0) + retroUpdatesCount;

  const tabs = [
    t("tab.launchers"),
    t("tab.mooncellar"),
    t("tab.legendary"),
    t("tab.wineUmu"),
    totalPackageUpdates > 0
      ? `${t("tab.packages")} (${totalPackageUpdates})`
      : t("tab.packages"),
  ];

  const toastTimersRef = useRef<Set<number>>(new Set());

  useEffect(() => {
    const timers = toastTimersRef.current;
    return () => {
      for (const timer of timers) {
        window.clearTimeout(timer);
      }
      timers.clear();
    };
  }, []);

  const pushToast = useCallback((title: string, text: string, icon: IconName = "bolt") => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, title, text, icon }]);
    const timer = window.setTimeout(() => {
      toastTimersRef.current.delete(timer);
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 4500);
    toastTimersRef.current.add(timer);
  }, []);

  const copyText = useCallback(
    async (text: string) => {
      if (!text) return;
      try {
        if (isTauriRuntime()) {
          try {
            await invokeOrFallback<void>("copy_to_clipboard", { text }, () => undefined);
            pushToast(t("toast.clipboard"), t("toast.copied"), "check");
            return;
          } catch {
            // fall through to browser clipboard API
          }
        }
        await navigator.clipboard.writeText(text);
        pushToast(t("toast.clipboard"), t("toast.copied"), "check");
      } catch (err) {
        pushToast(t("toast.copyError"), String(err), "bolt");
      }
    },
    [pushToast, t],
  );

  const reload = useCallback(async () => {
    try {
      const next = await invokeOrFallback<AppState>("load_state", undefined, () => EMPTY_STATE);
      setState(next);
      if (isTauriRuntime() && next.language) {
        setLocale(normalizeLocale(next.language));
      }
    } catch (err) {
      pushToast(t("toast.loadError"), String(err));
    }
  }, [pushToast, setLocale, t]);

  useEffect(() => {
    reload();
  }, [reload]);

  const checkPackageUpdates = useCallback(
    async (refresh = false, notify = false) => {
      if (!isTauriRuntime()) return;
      setCheckingPackageUpdates(true);
      try {
        const report = await invokeOrFallback<PackageUpdatesReport | null>(
          "check_package_updates",
          { refresh },
          () => null,
        );
        if (report) {
          setPackageUpdates(report);
          if (notify) {
            const total = report.totalUpdatesCount + retroUpdatesCountRef.current;
            if (total > 0) {
              pushToast(
                t("tab.packages"),
                t("packages.updatesAvailable", { count: total }),
                "bolt",
              );
            } else {
              pushToast(t("tab.packages"), t("packages.allUpToDate"), "check");
            }
          }
        }
      } catch (err) {
        if (notify) {
          pushToast(t("tab.packages"), String(err), "bolt");
        }
      } finally {
        setCheckingPackageUpdates(false);
      }
    },
    [pushToast, t],
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void checkPackageUpdates(false, false);
  }, [checkPackageUpdates]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    if (!state.system.tools.retroarch && state.system.retroCores.length === 0) return;
    void invokeOrFallback<RetroCoreCatalog | null>(
      "retroarch_list_cores_catalog",
      { refresh: false },
      () => null,
    )
      .then((catalog) => {
        if (catalog) {
          setRetroUpdatesCount(catalog.updatesAvailableCount);
        }
      })
      .catch(() => {});
  }, [state.system.tools.retroarch, state.system.retroCores.length]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    invokeOrFallback<TrayStatus>("tray_status", undefined, () => ({
      available: false,
      closeToTray: false,
    }))
      .then(setTray)
      .catch(() => {});
  }, []);

  const setCloseToTray = useCallback(
    async (enabled: boolean) => {
      try {
        const next = await invokeOrFallback<TrayStatus>(
          "set_close_to_tray",
          { enabled },
          () => ({ ...tray, closeToTray: enabled }),
        );
        setTray(next);
        pushToast(
          t("toast.settings"),
          next.closeToTray
            ? t("toast.closeToTrayOn")
            : t("toast.closeToTrayOff"),
          "check",
        );
      } catch (err) {
        pushToast(t("toast.settings"), String(err), "bolt");
      }
    },
    [pushToast, t, tray],
  );

  const changeLanguage = useCallback(
    async (next: Locale) => {
      const normalized = normalizeLocale(next);
      try {
        const saved = await invokeOrFallback<string>(
          "set_language",
          { language: normalized },
          () => normalized,
        );
        const finalLocale = normalizeLocale(saved);
        setLocale(finalLocale);
        const label =
          LOCALE_OPTIONS.find((opt) => opt.value === finalLocale)?.label ?? finalLocale;
        pushToast(
          translate(finalLocale, "toast.settings"),
          translate(finalLocale, "toast.languageUpdated", { language: label }),
          "check",
        );
      } catch (err) {
        pushToast(t("toast.settings"), String(err), "bolt");
      }
    },
    [pushToast, setLocale, t],
  );

  const quitApp = useCallback(async () => {
    try {
      await invokeOrFallback<void>("quit_app", undefined, () => undefined);
    } catch (err) {
      pushToast(t("toast.quit"), String(err), "bolt");
    }
  }, [pushToast, t]);

  const openExternalUrl = useCallback((url: string) => {
    if (!url) return;
    void invokeOrFallback("open_external_url", { url }, () => window.open(url, "_blank"));
  }, []);

  const refreshAppUpdateLocal = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const local = await invokeOrFallback<AppUpdateStatus | null>(
        "app_update_get_status",
        undefined,
        () => null,
      );
      if (!local) return;
      setAppUpdateStatus((prev) => {
        if (!prev) return local;
        return {
          ...local,
          latestRelease: prev.latestRelease ?? local.latestRelease,
          checkedAt: prev.checkedAt ?? local.checkedAt,
          updateAvailable: local.updateAvailable || prev.updateAvailable,
        };
      });
    } catch {
      // Ignore transient errors when refreshing local status.
    }
  }, []);

  const startAppUpdateDownload = useCallback(
    async (release: AppReleaseInfo) => {
      setAppUpdateDismissed(false);
      try {
        await invokeOrFallback<DownloadTask>("app_update_download", { release }, () => ({
          id: "preview",
          gameSlug: "mooncellarhub-app-update",
          gameName: `MoonCellarHub ${release.tag}`,
          releaseTitle: release.assetName,
          uri: release.assetUrl,
          kind: "app-update",
          status: "downloading",
          installDir: "",
          executables: [],
          progress: 0,
          downloadedBytes: 0,
          totalBytes: release.assetSize,
          speedBps: 0,
          startedAt: Date.now(),
        }));
      } catch (err) {
        pushToast(
          t("appUpdate.toastTitle"),
          t("appUpdate.toastError", { error: String(err) }),
          "bolt",
        );
      }
    },
    [pushToast, t],
  );

  const checkAppUpdate = useCallback(
    async (manual: boolean) => {
      if (!isTauriRuntime()) return;
      setAppUpdateChecking(true);
      try {
        const res = await invokeOrFallback<AppUpdateStatus | null>(
          "app_update_check",
          undefined,
          () => null,
        );
        if (!res) return;
        setAppUpdateStatus(res);
        if (res.error) {
          if (manual) {
            pushToast(
              t("appUpdate.toastTitle"),
              t("appUpdate.toastError", { error: res.error }),
              "bolt",
            );
          }
          return;
        }
        if (res.updateAvailable && res.latestRelease) {
          setAppUpdateDismissed(false);
          const alreadyActive = getDownloadsSnapshot().some(
            (d) =>
              d.kind === "app-update" &&
              (d.status === "queued" || d.status === "downloading" || d.status === "extracting"),
          );
          if (
            !manual &&
            res.config.autoDownload &&
            res.canSelfUpdate &&
            !res.staged &&
            !alreadyActive &&
            autoDownloadTriggeredTagRef.current !== res.latestRelease.tag
          ) {
            autoDownloadTriggeredTagRef.current = res.latestRelease.tag;
            void startAppUpdateDownload(res.latestRelease);
          }
        } else if (manual) {
          pushToast(
            t("appUpdate.toastTitle"),
            t("appUpdate.toastUpToDate", { version: res.currentVersion }),
            "check",
          );
        }
      } catch (err) {
        if (manual) {
          pushToast(
            t("appUpdate.toastTitle"),
            t("appUpdate.toastError", { error: String(err) }),
            "bolt",
          );
        }
      } finally {
        setAppUpdateChecking(false);
      }
    },
    [pushToast, startAppUpdateDownload, t],
  );

  const updateAppUpdateConfig = useCallback(
    async (next: AppUpdateConfig) => {
      try {
        const updated = await invokeOrFallback<AppUpdateStatus | null>(
          "app_update_set_config",
          { config: next },
          () => null,
        );
        if (updated) {
          setAppUpdateStatus((prev) =>
            prev
              ? {
                  ...updated,
                  latestRelease: prev.latestRelease ?? updated.latestRelease,
                  checkedAt: prev.checkedAt ?? updated.checkedAt,
                  updateAvailable: updated.updateAvailable || prev.updateAvailable,
                }
              : updated,
          );
        }
      } catch (err) {
        pushToast(t("appUpdate.toastTitle"), String(err), "bolt");
      }
    },
    [pushToast, t],
  );

  const installAppUpdateAndRestart = useCallback(async () => {
    setAppUpdateInstalling(true);
    try {
      await invokeOrFallback<void>("app_update_install_and_restart", undefined, () => undefined);
    } catch (err) {
      setAppUpdateInstalling(false);
      pushToast(
        t("appUpdate.toastTitle"),
        t("appUpdate.toastInstallError", { error: String(err) }),
        "bolt",
      );
    }
  }, [pushToast, t]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    let timer: number | null = null;
    void invokeOrFallback<AppUpdateStatus | null>("app_update_get_status", undefined, () => null)
      .then((local) => {
        if (cancelled || !local) return;
        setAppUpdateStatus(local);
        if (local.config.autoCheck) {
          timer = window.setTimeout(() => {
            if (!cancelled) void checkAppUpdate(false);
          }, 2500);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [checkAppUpdate]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const unsubs: Array<() => void> = [];
    import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (disposed) return;
        const u2 = await listen<{ fraction: number; label: string }>("mooncellarhub-progress", (ev) => {
          setProgressSnapshot(ev.payload);
        });
        const u3 = await listen<RunningLauncher[]>("mooncellarhub-running-launchers", (ev) => {
          setState((prev) => ({ ...prev, runningLaunchers: ev.payload }));
        });
        const u4 = await listen<PlaytimeUpdatedEvent>("mooncellarhub-playtime-updated", (ev) => {
          setState((prev) => ({
            ...prev,
            launcherPlaytime: {
              ...prev.launcherPlaytime,
              [ev.payload.name]: ev.payload.totalSeconds,
            },
          }));
        });
        const u5 = await listen<DownloadTask[]>("mooncellarhub-downloads", (ev) => {
          setDownloadsSnapshot(ev.payload);
        });
        if (disposed) {
          u2();
          u3();
          u4();
          u5();
        } else {
          unsubs.push(u2, u3, u4, u5);
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unsubs.forEach((u) => u());
    };
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unsub: (() => void) | null = null;
    let reloadTimer: number | null = null;
    import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (disposed) return;
        const u = await listen<string>("mooncellarhub-state-changed", (ev) => {
          if (ev.payload === "retroarch") {
            setRetroCatalogRev((r) => r + 1);
          }
          if (ev.payload === "app-update") {
            void refreshAppUpdateLocal();
          }
          if (reloadTimer !== null) {
            window.clearTimeout(reloadTimer);
          }
          reloadTimer = window.setTimeout(() => {
            reloadTimer = null;
            void reload();
            void checkPackageUpdates(false, false);
          }, 180);
        });
        if (disposed) {
          u();
        } else {
          unsub = u;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      if (unsub) unsub();
      if (reloadTimer !== null) {
        window.clearTimeout(reloadTimer);
      }
    };
  }, [reload, checkPackageUpdates]);

  const {
    preference: uiModePreference,
    setPreference: setUiModePreference,
    isTvMode,
    isSteamOsGamingMode,
    toggleActiveMode,
  } = useUiMode();
  const { viewMode: tvLibraryView, cycleViewMode: cycleTvLibraryView } = useTvLibraryView();
  const [tvQuickOpen, setTvQuickOpen] = useState(false);
  const tvActionSeqRef = useRef(0);
  const [tvActionSignal, setTvActionSignal] = useState<{ type: string; seq: number } | null>(null);
  const [tvHudPrompts, setTvHudPrompts] = useState<TvHudPrompt[]>([
    { key: "A", label: t("tv.hudSelect") },
    { key: "B", label: t("tv.hudBack") },
    { key: "VIEW", label: t("tv.hudQuickMenu") },
  ]);
  const updateTvHudPrompts = useCallback((next: TvHudPrompt[]) => {
    setTvHudPrompts((prev) => {
      if (
        prev.length === next.length &&
        prev.every((p, i) => p.key === next[i]?.key && p.label === next[i]?.label)
      ) {
        return prev;
      }
      return next;
    });
  }, []);
  const emitTvAction = useCallback((type: string) => {
    tvActionSeqRef.current += 1;
    setTvActionSignal({ type, seq: tvActionSeqRef.current });
  }, []);

  // Consume one-shot TV action signals immediately after child effects run,
  // so newly mounted pages (e.g. EditorPage) never replay a stale signal.
  useEffect(() => {
    if (tvActionSignal) setTvActionSignal(null);
  }, [tvActionSignal]);

  const tvNavItems: TvNavItem[] = useMemo(
    () => [
      { id: "launchers", label: t("tab.launchers") },
      { id: "mooncellar", label: t("tab.mooncellar") },
      { id: "legendary", label: t("tab.legendary") },
      { id: "wine", label: t("tab.wineUmu") },
      { id: "packages", label: t("tab.packages"), badge: totalPackageUpdates || undefined },
    ],
    [t, totalPackageUpdates],
  );

  const activeTvNavId = useMemo(() => {
    if (headerView === "downloads" || headerView === "settings" || headerView === "logs") {
      return "";
    }
    if (headerView === "editor") return "launchers";
    return ["launchers", "mooncellar", "legendary", "wine", "packages"][tab] ?? "launchers";
  }, [headerView, tab]);

  const selectTvNav = useCallback((id: string) => {
    setTvQuickOpen(false);
    const idx = ["launchers", "mooncellar", "legendary", "wine", "packages"].indexOf(id);
    if (idx !== -1) {
      setHeaderView(null);
      if (idx === 4) setPackagesInitialSection(0);
      setTab(idx);
    }
  }, []);

  useGamepadNav({
    onPrevTab: () => {
      if (isTvMode) {
        if (tvQuickOpen || document.querySelector(".mc-modal")) return;
        const cur = tvNavItems.findIndex((i) => i.id === activeTvNavId);
        const nextIdx =
          cur < 0 ? tvNavItems.length - 1 : (cur - 1 + tvNavItems.length) % tvNavItems.length;
        const next = tvNavItems[nextIdx];
        if (next) selectTvNav(next.id);
        return;
      }
      setHeaderView(null);
      setTab((t) => (t - 1 + tabs.length) % tabs.length);
    },
    onNextTab: () => {
      if (isTvMode) {
        if (tvQuickOpen || document.querySelector(".mc-modal")) return;
        const cur = tvNavItems.findIndex((i) => i.id === activeTvNavId);
        const nextIdx = cur < 0 ? 0 : (cur + 1) % tvNavItems.length;
        const next = tvNavItems[nextIdx];
        if (next) selectTvNav(next.id);
        return;
      }
      setHeaderView(null);
      setTab((t) => (t + 1) % tabs.length);
    },
    onBack: () => {
      if (isTvMode && tvQuickOpen) {
        setTvQuickOpen(false);
        return;
      }
      if (isTvMode) {
        if (
          document.activeElement instanceof HTMLInputElement &&
          document.activeElement.classList.contains("mch-tv-search-pill__input")
        ) {
          document.activeElement.blur();
          return;
        }
        if (document.querySelector(".mc-modal")) {
          emitTvAction("back");
          return;
        }
      }
      if (isTvMode && !headerView && tab === 0) {
        emitTvAction("back");
        return;
      }
      if (
        isTvMode &&
        (headerView === "downloads" || headerView === "editor" || headerView === "logs")
      ) {
        emitTvAction("back");
        return;
      }
      if (headerView) {
        setHeaderView(null);
      } else {
        setTab(0);
      }
    },
    onGamepadChange: (_connected, name) => setGamepadName(name),
  });

  useGamepadActions({
    enabled: isTvMode,
    onActionX: () => {
      if (!tvQuickOpen) emitTvAction("action_x");
    },
    onActionY: () => {
      if (!tvQuickOpen) emitTvAction("action_y");
    },
    onPrevSubtab: () => {
      if (!tvQuickOpen) emitTvAction("prev_subtab");
    },
    onNextSubtab: () => {
      if (!tvQuickOpen) emitTvAction("next_subtab");
    },
    onMenu: () => {
      if (tvQuickOpen) setTvQuickOpen(false);
      else emitTvAction("menu");
    },
    onView: () => setTvQuickOpen((open) => !open),
    onCycleView: () => {
      if (!headerView && tab === 0 && !tvQuickOpen) {
        cycleTvLibraryView(1);
      }
    },
  });

  const runTask = async (
    title: string,
    cmd: string,
    args?: Record<string, unknown>,
    icon: IconName = "check",
  ): Promise<boolean> => {
    setBusy(true);
    setProgressSnapshot(null);
    try {
      const msg = await invokeOrFallback<string>(cmd, args, () => `${title} (Web preview)`);
      pushToast(title, msg, icon);
      await reload();
      return true;
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
      return false;
    } finally {
      setBusy(false);
      setProgressSnapshot(null);
    }
  };

  const runLauncher = async (name: string) => {
    try {
      const msg = await invokeOrFallback<string>(
        "run_launcher",
        { name },
        () => {
          const startedAtUnix = Math.floor(Date.now() / 1000);
          setState((prev) => ({
            ...prev,
            runningLaunchers: prev.runningLaunchers.some((r) => r.name === name)
              ? prev.runningLaunchers
              : [
                  ...prev.runningLaunchers,
                  {
                    name,
                    pid: 0,
                    startedAtUnix,
                    basePlaytimeSeconds: prev.launcherPlaytime[name] ?? 0,
                    stopping: false,
                  },
                ],
          }));
          return `${t("task.launch")} (Web preview)`;
        },
      );
      pushToast(t("task.launch"), msg, "play");
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const stopLauncher = async (name: string) => {
    try {
      const msg = await invokeOrFallback<string>(
        "stop_launcher",
        { name },
        () => {
          setState((prev) => ({
            ...prev,
            runningLaunchers: prev.runningLaunchers.filter((r) => r.name !== name),
          }));
          return `${t("task.stop")} (Web preview)`;
        },
      );
      pushToast(t("task.stop"), msg, "stop");
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const toggleLauncherFavorite = async (name: string, nextFavorite: boolean) => {
    setState((prev) => ({
      ...prev,
      launchers: prev.launchers.map((launcher) =>
        launcher.name === name
          ? { ...launcher, info: { ...launcher.info, favorite: nextFavorite } }
          : launcher,
      ),
    }));
    try {
      await invokeOrFallback<boolean>(
        "set_launcher_favorite",
        { name, favorite: nextFavorite },
        () => nextFavorite,
      );
    } catch (err) {
      setState((prev) => ({
        ...prev,
        launchers: prev.launchers.map((launcher) =>
          launcher.name === name
            ? { ...launcher, info: { ...launcher.info, favorite: !nextFavorite } }
            : launcher,
        ),
      }));
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const forceKillAll = async () => {
    try {
      const summary = await invokeOrFallback<ForceKillSummary>(
        "force_kill_launchers",
        undefined,
        () => {
          const count = state.runningLaunchers.length;
          setState((prev) => ({ ...prev, runningLaunchers: [] }));
          return { launchersKilled: count, processesSignaled: count };
        },
      );
      if (summary.launchersKilled > 0 || summary.processesSignaled > 0) {
        pushToast(
          t("task.forceKill"),
          t("launchers.forceKillResult", {
            launchers: summary.launchersKilled,
            processes: summary.processesSignaled,
          }),
          "power",
        );
      } else {
        pushToast(t("task.forceKill"), t("launchers.forceKillNone"), "check");
      }
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const queueDownload = async (
    title: string,
    cmd: string,
    args?: Record<string, unknown>,
  ): Promise<DownloadTask | null> => {
    try {
      const task = await invokeOrFallback<DownloadTask | null>(cmd, args, () => null);
      pushToast(t("downloads.title"), t("downloads.queued", { name: task?.gameName || title }), "check");
      return task;
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
      return null;
    }
  };

  const installLegendary = async () => {
    await queueDownload("Legendary CLI", "legendary_install");
  };

  const installWinetricks = async () => {
    await queueDownload("Winetricks", "winetricks_install");
  };

  const installAria2c = async () => {
    await queueDownload("aria2c", "aria2c_install");
  };

  const cancelDownload = async (id: string) => {
    try {
      await invokeOrFallback("mooncellar_cancel_download", { id }, () => {});
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const removeDownload = async (id: string) => {
    try {
      const next = await invokeOrFallback<DownloadTask[]>(
        "mooncellar_remove_download",
        { id },
        () => getDownloadsSnapshot().filter((d) => d.id !== id),
      );
      setDownloadsSnapshot(next);
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const deleteDownloadFiles = async (task: DownloadTask) => {
    try {
      const next = await invokeOrFallback<DownloadTask[]>(
        "mooncellar_delete_download_files",
        { id: task.id },
        () => getDownloadsSnapshot().filter((d) => d.id !== task.id),
      );
      setDownloadsSnapshot(next);
      pushToast(
        t("downloads.title"),
        t("downloads.deleteFilesDeleted", { name: task.gameName }),
        "check",
      );
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const clearFinishedDownloads = async () => {
    try {
      const next = await invokeOrFallback<DownloadTask[]>(
        "mooncellar_clear_finished_downloads",
        undefined,
        () => getDownloadsSnapshot().filter(isActiveDownload),
      );
      setDownloadsSnapshot(next);
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const rescanDownload = async (id: string): Promise<DownloadTask | null> => {
    try {
      return await invokeOrFallback<DownloadTask | null>(
        "mooncellar_rescan_download",
        { id },
        () => null,
      );
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
      return null;
    }
  };

  const launcherCategories = useMemo(
    () =>
      Array.from(
        new Set(
          state.launchers.map((l) => (l.info.category ?? "").trim()).filter(Boolean),
        ),
      ).sort((a, b) => a.localeCompare(b)),
    [state.launchers],
  );

  const toggleDownloadsView = useCallback(() => {
    setHeaderView((view) => (view === "downloads" ? null : "downloads"));
  }, []);

  const pageContent = (
    <>
      {headerView === "settings" && (
        <Suspense fallback={null}>
          <SettingsPage
          locale={locale}
          dataDir={state.dataDir}
          gpu={state.system.gpu}
          tray={tray}
          steamAccounts={state.steamAccounts}
          isTauri={isTauriRuntime()}
          mooncellarConfig={mooncellarConfig}
          aria2cStatus={state.aria2cStatus}
          defaultLauncherExecutables={state.defaultLauncherExecutables}
          runners={state.runners}
          protonTools={state.umu.protonTools}
          initialTab={settingsInitialTab}
          uiMode={uiModePreference}
          isSteamOsGamingMode={isSteamOsGamingMode}
          onChangeLocale={changeLanguage}
          onChangeUiMode={setUiModePreference}
          onSetCloseToTray={setCloseToTray}
          onMooncellarConfigChanged={setMooncellarConfig}
          onSaveDefaultLauncherExecutables={async (next) => {
            const saved = await invokeOrFallback<Record<string, string>>(
              "save_default_launcher_executables",
              { executables: next },
              () => next,
            );
            setState((prev) => ({ ...prev, defaultLauncherExecutables: saved }));
            return saved;
          }}
          onQuit={quitApp}
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
          onOpenPackagesTools={() => {
            setPackagesInitialSection(2);
            setHeaderView(null);
            setTab(4);
          }}
          onBack={() => setHeaderView(null)}
          appUpdateStatus={appUpdateStatus}
          appUpdateChecking={appUpdateChecking}
          appUpdateInstalling={appUpdateInstalling}
          onCheckAppUpdate={() => void checkAppUpdate(true)}
          onUpdateAppUpdateConfig={(next) => void updateAppUpdateConfig(next)}
          onDownloadAppUpdate={(release) => void startAppUpdateDownload(release)}
          onInstallAppUpdate={() => void installAppUpdateAndRestart()}
          onOpenExternalUrl={openExternalUrl}
          tvMode={isTvMode}
          tvActionSignal={tvActionSignal}
          onTvHudChange={updateTvHudPrompts}
        />
        </Suspense>
      )}

      {headerView === "logs" &&
        (isTvMode ? (
          <TvLogsView
            onCopy={copyText}
            onBack={() => setHeaderView(null)}
            onHudChange={updateTvHudPrompts}
            actionSignal={tvActionSignal}
          />
        ) : (
          <Suspense fallback={null}>
            <LogsPage
              onCopy={copyText}
              onBack={() => setHeaderView(null)}
            />
          </Suspense>
        ))}

      {headerView === "downloads" &&
        (isTvMode ? (
          <TvDownloadsView
            onCancel={cancelDownload}
            onRemove={removeDownload}
            onDeleteFiles={deleteDownloadFiles}
            onClearFinished={clearFinishedDownloads}
            onRescan={rescanDownload}
            onCreateLauncher={(task) =>
              openLauncherCreator(inputFromDownloadTask(task), "downloads")
            }
            onHudChange={updateTvHudPrompts}
            actionSignal={tvActionSignal}
          />
        ) : (
          <Suspense fallback={null}>
            <DownloadsPage
              onCancel={cancelDownload}
              onRemove={removeDownload}
              onDeleteFiles={deleteDownloadFiles}
              onClearFinished={clearFinishedDownloads}
              onRescan={rescanDownload}
              onCreateLauncher={(task) =>
                openLauncherCreator(inputFromDownloadTask(task), "downloads")
              }
              onBack={() => setHeaderView(null)}
            />
          </Suspense>
        ))}

      {!headerView &&
        tab === 0 &&
        (isTvMode ? (
          <TvLibraryView
            launchers={state.launchers}
            launcherArtwork={state.launcherArtwork}
            launcherExports={state.launcherExports ?? {}}
            artworkRev={artworkRev}
            artworkRevs={artworkRevs}
            launcherPlaytime={state.launcherPlaytime}
            runningLaunchers={state.runningLaunchers}
            viewMode={tvLibraryView}
            onCycleViewMode={cycleTvLibraryView}
            onCreate={() => openLauncherCreator()}
            onEdit={(launcher) => openLauncherEditor(launcher)}
            onRun={runLauncher}
            onStop={stopLauncher}
            onToggleFavorite={(name, favorite) => {
              void toggleLauncherFavorite(name, favorite);
            }}
            onGenerate={(kind, only) =>
              void runTask(t("task.generate"), "generate_launchers", { kind, only: only ?? null })
            }
            onDelete={(name, scripts, desktop, prefix) =>
              void runTask(t("task.delete"), "delete_launcher", { name, scripts, desktop, prefix })
            }
            onHudChange={updateTvHudPrompts}
            actionSignal={tvActionSignal}
          />
        ) : (
          <LaunchersPage
          launchers={state.launchers}
          launcherIcons={state.launcherIcons}
          launcherArtwork={state.launcherArtwork}
          launcherExports={state.launcherExports ?? {}}
          artworkRev={artworkRev}
          artworkRevs={artworkRevs}
          launcherPlaytime={state.launcherPlaytime}
          runningLaunchers={state.runningLaunchers}
          steamAccounts={state.steamAccounts}
          faugusSources={state.faugusSources}
          lutrisSources={state.lutrisSources}
          wlibSources={state.wlibSources}
          legacyHlu={state.legacyHlu}
          mooncellarWebUrl={mooncellarConfig.webBaseUrl}
          busy={busy}
          onCreate={() => {
            openLauncherCreator();
          }}
          onEdit={(launcher) => {
            openLauncherEditor(launcher);
          }}
          onRun={runLauncher}
          onStop={stopLauncher}
          onToggleFavorite={(name, favorite) => {
            void toggleLauncherFavorite(name, favorite);
          }}
          onForceKillAll={forceKillAll}
          onGenerate={(kind, only) =>
            runTask(t("task.generate"), "generate_launchers", { kind, only: only ?? null })
          }
          onRemoveExport={(kind, name) =>
            runTask(t("task.generate"), "remove_launcher_export", { kind, name })
          }
          onDelete={(name, scripts, desktop, prefix) =>
            runTask(t("task.delete"), "delete_launcher", { name, scripts, desktop, prefix })
          }
          onImportFaugus={async (options) => {
            await runTask(t("task.importFaugus"), "faugus_import_games", { options });
          }}
          onImportLutris={async (options) => {
            await runTask(t("task.importLutris"), "lutris_import_games", { options });
          }}
          onImportWlib={async (options) => {
            await runTask(t("task.importWlib"), "wlib_import_games", { options });
          }}
          onImportLegacy={async (options) => {
            await runTask(t("task.importLegacy"), "legacy_import_hlu", { options });
          }}
          onArtworkUpdated={handleArtworkUpdated}
          onRefreshState={() => void reload()}
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
        />
        ))}

      {headerView === "editor" && (
        <Suspense fallback={null}>
          <EditorPage
          draft={draft}
          previousName={editingName}
          editorContext={editorContext}
          detectedEmulators={detectedEmulators}
          iconSrc={
            state.launcherIcons[draft.name] ??
            state.launcherIcons[draft.name.trim()] ??
            (editingName ? state.launcherIcons[editingName] : undefined)
          }
          artwork={
            state.launcherArtwork[draft.name] ??
            state.launcherArtwork[draft.name.trim()] ??
            (editingName ? state.launcherArtwork[editingName] : undefined)
          }
          artworkRev={
            artworkRev +
            (artworkRevs[draft.name] ??
              artworkRevs[draft.name.trim()] ??
              (editingName ? artworkRevs[editingName] : 0) ??
              0)
          }
          steamAccounts={state.steamAccounts}
          catalog={state.settingsCatalog}
          prefixes={state.prefixes}
          runners={state.runners}
          protonTools={state.umu.protonTools}
          cores={state.system.retroCores}
          gpu={state.system.gpu}
          tools={state.system.tools}
          categories={launcherCategories}
          defaultLauncherExecutables={state.defaultLauncherExecutables}
          busy={busy}
          onChange={setDraft}
          onSave={async () => {
            const saved = await runTask(t("task.save"), "save_launcher", {
              launcher: draft,
              previousName: editingName,
            });
            if (!saved) return;
            const finalName = draft.name.trim();
            if (
              !editingName &&
              editorContext?.autoSyncArtwork &&
              draft.info.mooncellarSlug &&
              finalName
            ) {
              setBusy(true);
              try {
                const syncRes = await invokeOrFallback<ArtworkSyncResult>(
                  "mooncellar_sync_artwork",
                  {
                    launcherName: finalName,
                    gameInput: draft.info.mooncellarSlug,
                    existingSgdbId: draft.info.sgdbId ?? null,
                    overwrite: true,
                    fallbackSgdb: true,
                  },
                  () => ({ fromMooncellar: [], fromSgdb: [] }),
                );
                if (syncRes.sgdbId && syncRes.sgdbId !== draft.info.sgdbId) {
                  await invokeOrFallback(
                    "save_launcher",
                    {
                      launcher: {
                        ...draft,
                        info: { ...draft.info, sgdbId: syncRes.sgdbId },
                      },
                      previousName: null,
                    },
                    () => "",
                  );
                }
                await reload();
                setArtworkRevs((prev) => ({ ...prev, [finalName]: (prev[finalName] ?? 0) + 1 }));
              } catch {
                // Artwork sync failure should not fail launcher creation.
              } finally {
                setBusy(false);
              }
            }
            setEditorContext(null);
            setEditorReturnView(null);
            setHeaderView(null);
            setTab(0);
          }}
          onCancel={() => {
            setEditorContext(null);
            setHeaderView(editorReturnView);
            setEditorReturnView(null);
          }}
          onCopy={copyText}
          onArtworkUpdated={handleArtworkUpdated}
          onNotify={(title, text) => pushToast(title, text)}
          mooncellarWebUrl={mooncellarConfig.webBaseUrl}
          onOpenRetroCores={() => {
            setHeaderView(null);
            setPackagesInitialSection(4);
            setTab(4);
          }}
          onReload={async () => {
            await reload();
            setArtworkRev((r) => r + 1);
          }}
          tvMode={isTvMode}
          tvActionSignal={tvActionSignal}
          onTvHudChange={updateTvHudPrompts}
        />
        </Suspense>
      )}

      {!headerView && tab === 4 && (
        <Suspense fallback={null}>
          <PackagesPage
          packages={state.packages}
          umu={state.umu}
          luxtorpeda={state.luxtorpeda}
          legendary={state.legendaryStatus}
          winetricks={state.winetricksStatus}
          aria2c={state.aria2cStatus}
          busy={busy}
          retroCatalogRev={retroCatalogRev}
          packageUpdates={packageUpdates}
          checkingPackageUpdates={checkingPackageUpdates}
          retroUpdatesCount={retroUpdatesCount}
          onCheckPackageUpdates={(refresh) => checkPackageUpdates(refresh, refresh)}
          onRetroUpdatesCountChange={setRetroUpdatesCount}
          initialSection={packagesInitialSection}
          onUpdateSettings={() =>
            void queueDownload(t("task.catalog"), "update_settings_catalog")
          }
          onInstallGit={(name) => void queueDownload(name, "install_git_package", { name })}
          onInstallLatest={(name) => void queueDownload(name, "install_latest_package", { name })}
          onFetchReleases={(name) =>
            invokeOrFallback<ReleaseAsset[]>("fetch_package_releases", { name }, () => [])
          }
          onInstallRelease={(name, asset) =>
            void queueDownload(`${name} (${asset.name})`, "install_release_package", { name, asset })
          }
          onUmuInstall={(force) => void queueDownload("umu-launcher", "umu_install", { force })}
          onUmuInstallComponents={(force) =>
            void queueDownload(t("task.umuComponents"), "umu_install_components", { force })
          }
          onUmuSetupAll={(force) => void queueDownload("UMU Setup", "umu_setup_all", { force })}
          onUmuFetchProtonReleases={(source) =>
            invokeOrFallback<ProtonRelease[]>("umu_fetch_proton_releases", { source }, () => [])
          }
          onUmuInstallProtonLatest={(source) =>
            void queueDownload("Proton Latest", "umu_install_proton_latest", { source })
          }
          onUmuInstallProtonRelease={(source, release, asLatest) =>
            void queueDownload(release.tag, "umu_install_proton_release", {
              source,
              release,
              asLatest,
            })
          }
          onUmuRemoveProton={(path) => runTask("Proton", "umu_remove_proton", { path })}
          onLuxtorpedaFetchReleases={() =>
            invokeOrFallback<ReleaseAsset[]>("luxtorpeda_fetch_releases", undefined, () => [])
          }
          onLuxtorpedaInstallLatest={() =>
            void queueDownload("Luxtorpeda", "luxtorpeda_install_latest")
          }
          onLuxtorpedaInstallRelease={(asset) =>
            void queueDownload(`Luxtorpeda (${asset.name})`, "luxtorpeda_install_release", {
              asset,
            })
          }
          onLegendaryInstall={installLegendary}
          onWinetricksInstall={installWinetricks}
          onAria2cInstall={installAria2c}
          onCancelDownload={cancelDownload}
          onOpenDownloads={() => setHeaderView("downloads")}
          onReload={reload}
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
          tvMode={isTvMode}
          tvActionSignal={tvActionSignal}
          onTvHudChange={updateTvHudPrompts}
        />
        </Suspense>
      )}

      {!headerView && tab === 3 && (
        <Suspense fallback={null}>
          <WinePage
          prefixes={state.prefixes}
          runners={state.runners}
          umu={state.umu}
          winetricksAvailable={state.system.tools.winetricks}
          busy={busy}
          onCreatePrefix={(kind, arch, name, prefix, runner) =>
            runTask(t("task.prefix"), "prefix_create", { kind, arch, name, prefix, runner })
          }
          onDeletePrefix={(kind, index, removeDir) =>
            runTask(t("task.prefix"), "prefix_delete", { kind, index, removeDir })
          }
          onPrefixRun={(kind, prefix, runner, command) =>
            runTask(t("task.prefixCommand"), "prefix_run", { kind, prefix, runner, command })
          }
          onWinetricks={(kind, prefix, runner, args) =>
            runTask("Winetricks", "run_winetricks", { kind, prefix, runner, args })
          }
          onInstallDxvk={(prefix, runner, git) =>
            void queueDownload(git ? "DXVK (git)" : "DXVK", "install_dxvk", {
              prefix,
              runner,
              git,
            })
          }
          onInstallVkd3d={(prefix, runner, git) =>
            void queueDownload(git ? "VKD3D (git)" : "VKD3D", "install_vkd3d", {
              prefix,
              runner,
              git,
            })
          }
          onAddRunner={(kind, name, path) =>
            runTask(t("task.runner"), "runner_add", { kind, name, path })
          }
          onDeleteRunner={(kind, index, removeDir) =>
            runTask(t("task.runner"), "runner_delete", { kind, index, removeDir })
          }
          onOpenPackages={() => setTab(4)}
          tvMode={isTvMode}
          tvActionSignal={tvActionSignal}
          onTvHudChange={updateTvHudPrompts}
        />
        </Suspense>
      )}

      {!headerView && tab === 2 && (
        <Suspense fallback={null}>
          <LegendaryPage
          available={state.system.tools.legendary}
          status={state.legendaryStatus}
          signedIn={state.legendarySignedIn}
          accountId={state.legendaryAccountId}
          defaultDir={state.legendaryDefaultDir}
          busy={busy}
          onFetchGames={(installed) =>
            invokeOrFallback<LegendGame[]>("legendary_list", { installed }, () => [])
          }
          onFetchInfo={(appName) =>
            invokeOrFallback<unknown>("legendary_info", { appName }, () => ({}))
          }
          onCheckUpdates={() =>
            invokeOrFallback<LegendaryUpdateInfo[]>("legendary_check_updates", undefined, () => [])
          }
          onStartDownload={async (action, game, basePath) => {
            try {
              const task = await invokeOrFallback<DownloadTask | null>(
                "legendary_start_download",
                {
                  action,
                  appName: game.appName,
                  appTitle: game.appTitle,
                  cover: game.bannerUrl ?? game.posterUrl ?? null,
                  basePath: basePath ?? null,
                },
                () => null,
              );
              if (task) {
                pushToast("Legendary", t("legendary.downloadQueued", { title: game.appTitle }), "check");
              }
              return task;
            } catch (err) {
              pushToast(t("common.error"), String(err), "bolt");
              return null;
            }
          }}
          onCancelDownload={cancelDownload}
          onOpenDownloads={() => setHeaderView("downloads")}
          onCreateLauncher={(game) => {
            openLauncherCreator(inputFromLegendaryGame(game));
          }}
          onAction={(kind, appName, path) =>
            runTask("Legendary", "legendary_action", {
              kind,
              appName: appName ?? null,
              path: path ?? null,
            })
          }
          onOpenPackages={() => setTab(4)}
          onOpenAuthUrl={async () => {
            try {
              const url = await invokeOrFallback<string>(
                "legendary_open_auth_url",
                undefined,
                () => {
                  window.open("https://legendary.gl/epiclogin", "_blank", "noopener,noreferrer");
                  return "https://legendary.gl/epiclogin";
                },
              );
              pushToast("Legendary", t("legendary.authPageOpened", { url }), "check");
            } catch (err) {
              pushToast(t("common.error"), String(err), "bolt");
            }
          }}
          onSignInWithCode={(code) => runTask("Legendary", "legendary_auth_code", { code })}
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
          tvMode={isTvMode}
          tvActionSignal={tvActionSignal}
          onTvHudChange={updateTvHudPrompts}
        />
        </Suspense>
      )}

      {!headerView && tab === 1 && (
        <Suspense fallback={null}>
          <MoonCellarPage
          config={mooncellarConfig}
          busy={busy}
          onOpenSettings={() => {
            setSettingsInitialTab("mooncellar");
            setHeaderView("settings");
          }}
          onOpenDownloads={() => setHeaderView("downloads")}
          onCancelDownload={cancelDownload}
          onRescanDownload={rescanDownload}
          onCreateLauncher={(game: MoonCellarGame, installDir: string) => {
            openLauncherCreator(inputFromMoonCellarGame(game, installDir));
          }}
          onNotify={(title, text) => pushToast(title, text)}
          tvMode={isTvMode}
          tvActionSignal={tvActionSignal}
          onTvHudChange={updateTvHudPrompts}
        />
        </Suspense>
      )}
    </>
  );

  if (isTvMode) {
    return (
      <>
        <TvShell
          navItems={tvNavItems}
          activeNavId={activeTvNavId}
          onSelectNav={selectTvNav}
          quickOpen={tvQuickOpen}
          onToggleQuick={() => setTvQuickOpen((open) => !open)}
          onCloseQuick={() => setTvQuickOpen(false)}
          onOpenDownloads={() => setHeaderView("downloads")}
          onOpenLogs={() => setHeaderView("logs")}
          onOpenSettings={() => {
            setSettingsInitialTab("general");
            setHeaderView("settings");
          }}
          onOpenPackages={() => {
            setHeaderView(null);
            setPackagesInitialSection(0);
            setTab(4);
          }}
          onSwitchToDesktop={() => setUiModePreference("desktop")}
          onForceKillAll={() => void forceKillAll()}
          runningCount={state.runningLaunchers.length}
          packageUpdatesCount={totalPackageUpdates}
          hudPrompts={tvHudPrompts}
          gamepadName={gamepadName}
          runtimeLabel={isTauriRuntime() ? "MoonCellarHub" : t("shell.webMode")}
        >
          <AppUpdateBanner
            status={appUpdateStatus}
            tvMode
            dismissed={appUpdateDismissed}
            installing={appUpdateInstalling}
            onDismiss={() => setAppUpdateDismissed(true)}
            onDownload={(release) => void startAppUpdateDownload(release)}
            onCancelDownload={(id) => void cancelDownload(id)}
            onInstallAndRestart={() => void installAppUpdateAndRestart()}
            onOpenReleaseUrl={openExternalUrl}
          />
          {pageContent}
        </TvShell>
        <ToastHost items={toasts} />
      </>
    );
  }

  return (
    <main className="mc-shell">
      <header className="mc-header">
        <div className="mc-brand-bar">
          <BrandLogo brand="mooncellarhub" variant="text" />
        </div>
        <div className="mch-header-actions">
          {busy && <StatusBadge tone="attention">{t("shell.busy")}</StatusBadge>}
          <HeaderDownloadsButton
            active={headerView === "downloads"}
            onClick={toggleDownloadsView}
          />
          <Button
            kind={headerView === "logs" ? "accent" : "ghost"}
            onClick={() => setHeaderView((view) => (view === "logs" ? null : "logs"))}
            title={t("tab.logs")}
          >
            <Icon name="bolt" size={16} />
            {t("tab.logs")}
          </Button>
          <Button
            kind={headerView === "settings" ? "accent" : "ghost"}
            onClick={() => {
              setSettingsInitialTab("general");
              setHeaderView((view) => (view === "settings" ? null : "settings"));
            }}
          >
            <Icon name="sliders" size={16} />
            {t("shell.settings")}
          </Button>
          <Button
            kind="ghost"
            onClick={toggleActiveMode}
            title={t("uiMode.title")}
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 24 24"
              width={16}
              height={16}
              fill="none"
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <rect x="2" y="6" width="20" height="12" rx="4" />
              <path d="M6 12h4M8 10v4M15 11h.01M18 13h.01" />
            </svg>
            {t("uiMode.switchToTv")}
          </Button>
        </div>
      </header>

      <div className="mch-tabs-center">
        <Segmented
          items={tabs}
          current={headerView ? -1 : tab}
          onChange={(next) => {
            setHeaderView(null);
            if (next === 4) setPackagesInitialSection(0);
            setTab(next);
          }}
          ariaLabel={t("shell.sectionsAria")}
        />
      </div>

      <AppUpdateBanner
        status={appUpdateStatus}
        dismissed={appUpdateDismissed}
        installing={appUpdateInstalling}
        onDismiss={() => setAppUpdateDismissed(true)}
        onDownload={(release) => void startAppUpdateDownload(release)}
        onCancelDownload={(id) => void cancelDownload(id)}
        onInstallAndRestart={() => void installAppUpdateAndRestart()}
        onOpenReleaseUrl={openExternalUrl}
      />

      {pageContent}

      <ToastHost items={toasts} />
    </main>
  );
}
