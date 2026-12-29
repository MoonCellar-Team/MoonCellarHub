import { useCallback, useEffect, useState } from "react";
import { formatSpeed, isActiveDownload } from "./lib/downloads";
import {
  LOCALE_OPTIONS,
  normalizeLocale,
  translate,
  useI18n,
  type Locale,
} from "./lib/i18n";
import { invokeOrFallback, isTauriRuntime } from "./lib/tauri";
import {
  BrandLogo,
  Button,
  GamepadHints,
  Icon,
  Segmented,
  StatusBadge,
  ToastHost,
  useGamepadNav,
  type IconName,
  type ToastItem,
} from "./mooncellar-ui";
import "./mooncellarhub.css";
import { EditorPage } from "./pages/EditorPage";
import { DownloadsPage } from "./pages/DownloadsPage";
import { LaunchersPage } from "./pages/LaunchersPage";
import { LegendaryPage } from "./pages/LegendaryPage";
import { LogsPage } from "./pages/LogsPage";
import { MoonCellarPage } from "./pages/MoonCellarPage";
import { PackagesPage } from "./pages/PackagesPage";
import { SettingsPage, type SettingsTab } from "./pages/SettingsPage";
// import { SteamPage } from "./pages/SteamPage";
import { WinePage } from "./pages/WinePage";
import type {
  AppState,
  DownloadTask,
  ForceKillSummary,
  Launcher,
  LauncherArtwork,
  LegendGame,
  LegendaryInstallResult,
  LegendaryUpdateInfo,
  MoonCellarConfig,
  MoonCellarGame,
  PlaytimeUpdatedEvent,
  ProtonRelease,
  ReleaseAsset,
  RunningLauncher,
  TrayStatus,
  WinetricksInstallResult,
} from "./types";

const EMPTY_STATE: AppState = {
  dataDir: "~/.local/share/MoonCellarHub",
  language: "en",
  launchers: [],
  launcherIcons: {},
  launcherArtwork: {},
  launcherPlaytime: {},
  defaultLauncherExecutables: {},
  runningLaunchers: [],
  settingsCatalog: [],
  packages: { git: {}, release: {} },
  prefixes: { wine: [], proton: [] },
  runners: { wine: [], proton: [] },
  system: {
    gpu: "Web preview",
    tools: {
      steam: false,
      gamemoderun: false,
      mangohud: false,
      strangle: false,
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

function newLauncherDraft(defaultExecs?: Record<string, string>): Launcher {
  return {
    name: "",
    info: {
      type: "wine",
      category: "Game",
      runner: defaultExecs?.wine?.trim() || undefined,
    },
    settings: [],
  };
}

export function App() {
  const { locale, setLocale, t } = useI18n();
  const [tab, setTab] = useState(0);
  const [headerView, setHeaderView] = useState<
    "settings" | "logs" | "downloads" | "editor" | null
  >(null);
  const [settingsInitialTab, setSettingsInitialTab] = useState<SettingsTab>("general");
  const [packagesInitialSection, setPackagesInitialSection] = useState(0);
  const [state, setState] = useState<AppState>(EMPTY_STATE);
  const [draft, setDraft] = useState<Launcher>(newLauncherDraft);
  const [editingName, setEditingName] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<{ fraction: number; label: string } | null>(null);
  const [downloads, setDownloads] = useState<DownloadTask[]>([]);
  const [gamepadName, setGamepadName] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [tray, setTray] = useState<TrayStatus>({ available: false, closeToTray: true });
  const [artworkRev, setArtworkRev] = useState(0);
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
      setDownloads,
    );
  }, []);

  const handleArtworkUpdated = useCallback(
    (
      name: string,
      artwork: LauncherArtwork,
      iconDataUrl?: string | null,
      sgdbGameId?: number | null,
    ) => {
      setArtworkRev((r) => r + 1);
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

  const tabs = [
    t("tab.launchers"),
    t("tab.mooncellar"),
    t("tab.legendary"),
    // t("tab.steam"),
    t("tab.wineUmu"),
    t("tab.packages"),
  ];

  const pushToast = useCallback((title: string, text: string, icon: IconName = "bolt") => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, title, text, icon }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 4500);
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

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const unsubs: Array<() => void> = [];
    import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (disposed) return;
        const u2 = await listen<{ fraction: number; label: string }>("mooncellarhub-progress", (ev) => {
          setProgress(ev.payload);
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
          setDownloads(ev.payload);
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

  useGamepadNav({
    onPrevTab: () => {
      setHeaderView(null);
      setTab((t) => (t - 1 + tabs.length) % tabs.length);
    },
    onNextTab: () => {
      setHeaderView(null);
      setTab((t) => (t + 1) % tabs.length);
    },
    onBack: () => {
      if (headerView) {
        setHeaderView(null);
      } else {
        setTab(0);
      }
    },
    onGamepadChange: (_connected, name) => setGamepadName(name),
  });

  const runTask = async (
    title: string,
    cmd: string,
    args?: Record<string, unknown>,
    icon: IconName = "check",
  ): Promise<boolean> => {
    setBusy(true);
    setProgress(null);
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
      setProgress(null);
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

  const installLegendary = async (): Promise<LegendaryInstallResult | null> => {
    setBusy(true);
    setProgress(null);
    try {
      const res = await invokeOrFallback<LegendaryInstallResult>(
        "legendary_install",
        undefined,
        () => ({
          version: "preview",
          binaryPath: "~/.local/bin/legendary",
          installDir: "~/.local/bin",
          inPath: false,
          pathHint: 'export PATH="$HOME/.local/bin:$PATH"',
        }),
      );
      if (res.inPath) {
        pushToast(
          "Legendary",
          t("packages.legendaryToastInstalled", {
            version: res.version,
            dir: res.installDir,
          }),
          "check",
        );
      } else {
        pushToast(
          t("packages.legendaryToastTitle"),
          t("packages.legendaryToastAddPath", { dir: res.installDir }),
          "bolt",
        );
      }
      await reload();
      return res;
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
      return null;
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  const installWinetricks = async (): Promise<WinetricksInstallResult | null> => {
    setBusy(true);
    setProgress(null);
    try {
      const res = await invokeOrFallback<WinetricksInstallResult>(
        "winetricks_install",
        undefined,
        () => ({
          version: "preview",
          binaryPath: "~/.local/bin/winetricks",
          installDir: "~/.local/bin",
          inPath: false,
          pathHint: 'export PATH="$HOME/.local/bin:$PATH"',
        }),
      );
      if (res.inPath) {
        pushToast(
          "Winetricks",
          t("packages.legendaryToastInstalled", {
            version: res.version,
            dir: res.installDir,
          }),
          "check",
        );
      } else {
        pushToast(
          t("packages.winetricksToastTitle"),
          t("packages.legendaryToastAddPath", { dir: res.installDir }),
          "bolt",
        );
      }
      await reload();
      return res;
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
      return null;
    } finally {
      setBusy(false);
      setProgress(null);
    }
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
        () => downloads.filter((d) => d.id !== id),
      );
      setDownloads(next);
    } catch (err) {
      pushToast(t("common.error"), String(err), "bolt");
    }
  };

  const clearFinishedDownloads = async () => {
    try {
      const next = await invokeOrFallback<DownloadTask[]>(
        "mooncellar_clear_finished_downloads",
        undefined,
        () => downloads.filter(isActiveDownload),
      );
      setDownloads(next);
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

  const activeDownloads = downloads.filter(isActiveDownload);
  const activeDownloadSpeed = activeDownloads.reduce((sum, d) => sum + (d.speedBps || 0), 0);

  return (
    <main className="mc-shell">
      <header className="mc-header">
        <div className="mc-brand-bar">
          <BrandLogo brand="mooncellarhub" variant="text" />
        </div>
        <div className="mch-header-actions">
          {busy && <StatusBadge tone="attention">{t("shell.busy")}</StatusBadge>}
          <span
            className={`mch-logs-btn${headerView === "downloads" ? " mch-logs-btn--active" : ""}`}
          >
            <Button
              kind={headerView === "downloads" ? "accent" : "ghost"}
              onClick={() => setHeaderView((view) => (view === "downloads" ? null : "downloads"))}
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
              {activeDownloads.length > 0 && activeDownloadSpeed > 0
                ? formatSpeed(activeDownloadSpeed)
                : t("downloads.navLabel")}
            </Button>
            {activeDownloads.length > 0 && (
              <span className="mch-logs-btn__badge" aria-hidden="true">
                {activeDownloads.length > 99 ? "99+" : activeDownloads.length}
              </span>
            )}
          </span>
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
          showShoulders
          ariaLabel={t("shell.sectionsAria")}
        />
      </div>

      {headerView === "settings" && (
        <SettingsPage
          locale={locale}
          dataDir={state.dataDir}
          gpu={state.system.gpu}
          tray={tray}
          isTauri={isTauriRuntime()}
          mooncellarConfig={mooncellarConfig}
          defaultLauncherExecutables={state.defaultLauncherExecutables}
          runners={state.runners}
          protonTools={state.umu.protonTools}
          initialTab={settingsInitialTab}
          onChangeLocale={changeLanguage}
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
          onBack={() => setHeaderView(null)}
        />
      )}

      {headerView === "logs" && (
        <LogsPage
          progress={progress}
          onCopy={copyText}
          onBack={() => setHeaderView(null)}
        />
      )}

      {headerView === "downloads" && (
        <DownloadsPage
          downloads={downloads}
          defaultLauncherExecutables={state.defaultLauncherExecutables}
          onCancel={cancelDownload}
          onRemove={removeDownload}
          onClearFinished={clearFinishedDownloads}
          onRescan={rescanDownload}
          onSaveLauncher={async (launcher: Launcher) => {
            await runTask(t("task.save"), "save_launcher", {
              launcher,
              previousName: null,
            });
          }}
          onCreateLegendaryLauncher={(task) => {
            const defaultUmu = state.defaultLauncherExecutables.umu?.trim();
            const defaultProton = state.defaultLauncherExecutables.proton?.trim();
            const defaultWine = state.defaultLauncherExecutables.wine?.trim();
            const runnerType =
              defaultUmu || state.system.tools.umuRun
                ? "umu"
                : defaultProton
                  ? "proton"
                  : "wine";
            const runner =
              runnerType === "umu"
                ? defaultUmu || undefined
                : runnerType === "proton"
                  ? defaultProton || undefined
                  : defaultWine || undefined;
            setDraft({
              name: task.gameName,
              info: {
                type: "legendary",
                id: task.gameId ?? task.gameSlug,
                runnerType,
                runner,
                category: "Games",
              },
              settings: [],
            });
            setEditingName(null);
            setHeaderView("editor");
          }}
          onReload={reload}
          onNotify={(title, text) => pushToast(title, text)}
          onBack={() => setHeaderView(null)}
        />
      )}

      {!headerView && tab === 0 && (
        <LaunchersPage
          launchers={state.launchers}
          launcherIcons={state.launcherIcons}
          launcherArtwork={state.launcherArtwork}
          artworkRev={artworkRev}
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
            setDraft(newLauncherDraft(state.defaultLauncherExecutables));
            setEditingName(null);
            setHeaderView("editor");
          }}
          onEdit={(launcher) => {
            setDraft(structuredClone(launcher));
            setEditingName(launcher.name);
            setHeaderView("editor");
          }}
          onRun={runLauncher}
          onStop={stopLauncher}
          onForceKillAll={forceKillAll}
          onGenerate={(kind, only) =>
            runTask(t("task.generate"), "generate_launchers", { kind, only: only ?? null })
          }
          onDelete={(name, scripts, desktop) =>
            runTask(t("task.delete"), "delete_launcher", { name, scripts, desktop })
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
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
        />
      )}

      {headerView === "editor" && (
        <EditorPage
          draft={draft}
          previousName={editingName}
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
          artworkRev={artworkRev}
          steamAccounts={state.steamAccounts}
          catalog={state.settingsCatalog}
          prefixes={state.prefixes}
          runners={state.runners}
          protonTools={state.umu.protonTools}
          cores={state.system.retroCores}
          categories={Array.from(
            new Set(
              state.launchers
                .map((l) => (l.info.category ?? "").trim())
                .filter(Boolean),
            ),
          ).sort((a, b) => a.localeCompare(b))}
          defaultLauncherExecutables={state.defaultLauncherExecutables}
          busy={busy}
          onChange={setDraft}
          onSave={async () => {
            await runTask(t("task.save"), "save_launcher", {
              launcher: draft,
              previousName: editingName,
            });
            setHeaderView(null);
            setTab(0);
          }}
          onCancel={() => setHeaderView(null)}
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
        />
      )}

      {!headerView && tab === 4 && (
        <PackagesPage
          packages={state.packages}
          umu={state.umu}
          luxtorpeda={state.luxtorpeda}
          legendary={state.legendaryStatus}
          winetricks={state.winetricksStatus}
          busy={busy}
          initialSection={packagesInitialSection}
          onUpdateSettings={() => runTask(t("task.catalog"), "update_settings_catalog")}
          onInstallGit={(name) => runTask(t("task.gitPackage"), "install_git_package", { name })}
          onInstallLatest={(name) => runTask(t("task.release"), "install_latest_package", { name })}
          onFetchReleases={(name) =>
            invokeOrFallback<ReleaseAsset[]>("fetch_package_releases", { name }, () => [])
          }
          onInstallRelease={(name, asset) =>
            runTask(t("task.release"), "install_release_package", { name, asset })
          }
          onUmuInstall={(force) => runTask("UMU", "umu_install", { force })}
          onUmuInstallComponents={(force) =>
            runTask(t("task.umuComponents"), "umu_install_components", { force })
          }
          onUmuSetupAll={(force) => runTask("UMU Setup", "umu_setup_all", { force })}
          onUmuFetchProtonReleases={(source) =>
            invokeOrFallback<ProtonRelease[]>("umu_fetch_proton_releases", { source }, () => [])
          }
          onUmuInstallProtonLatest={(source) =>
            runTask("Proton Latest", "umu_install_proton_latest", { source })
          }
          onUmuInstallProtonRelease={(source, release, asLatest) =>
            runTask("Proton", "umu_install_proton_release", { source, release, asLatest })
          }
          onUmuRemoveProton={(path) => runTask("Proton", "umu_remove_proton", { path })}
          onLuxtorpedaFetchReleases={() =>
            invokeOrFallback<ReleaseAsset[]>("luxtorpeda_fetch_releases", undefined, () => [])
          }
          onLuxtorpedaInstallLatest={() => runTask("Luxtorpeda", "luxtorpeda_install_latest")}
          onLuxtorpedaInstallRelease={(asset) =>
            runTask("Luxtorpeda", "luxtorpeda_install_release", { asset })
          }
          onLegendaryInstall={installLegendary}
          onWinetricksInstall={installWinetricks}
          onReload={reload}
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
        />
      )}

      {!headerView && tab === 3 && (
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
            runTask("DXVK", "install_dxvk", { prefix, runner, git })
          }
          onInstallVkd3d={(prefix, runner, git) =>
            runTask("VKD3D", "install_vkd3d", { prefix, runner, git })
          }
          onAddRunner={(kind, name, path) =>
            runTask(t("task.runner"), "runner_add", { kind, name, path })
          }
          onDeleteRunner={(kind, index, removeDir) =>
            runTask(t("task.runner"), "runner_delete", { kind, index, removeDir })
          }
          onOpenPackages={() => setTab(4)}
        />
      )}

      {!headerView && tab === 2 && (
        <LegendaryPage
          available={state.system.tools.legendary}
          status={state.legendaryStatus}
          signedIn={state.legendarySignedIn}
          accountId={state.legendaryAccountId}
          defaultDir={state.legendaryDefaultDir}
          busy={busy}
          downloads={downloads}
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
            const defaultUmu = state.defaultLauncherExecutables.umu?.trim();
            const defaultProton = state.defaultLauncherExecutables.proton?.trim();
            const defaultWine = state.defaultLauncherExecutables.wine?.trim();
            const runnerType =
              defaultUmu || state.system.tools.umuRun
                ? "umu"
                : defaultProton
                  ? "proton"
                  : "wine";
            const runner =
              runnerType === "umu"
                ? defaultUmu || undefined
                : runnerType === "proton"
                  ? defaultProton || undefined
                  : defaultWine || undefined;
            setDraft({
              name: game.appTitle,
              info: {
                type: "legendary",
                id: game.appName,
                runnerType,
                runner,
                category: "Games",
              },
              settings: [],
            });
            setEditingName(null);
            setHeaderView("editor");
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
        />
      )}

      {/* Steam tab temporarily disabled; keep SteamPage for future use
      {!headerView && tab === -1 && (
        <SteamPage
          system={state.system}
          catalog={state.settingsCatalog}
          onCopy={copyText}
        />
      )}
      */}

      {!headerView && tab === 1 && (
        <MoonCellarPage
          config={mooncellarConfig}
          downloads={downloads}
          defaultLauncherExecutables={state.defaultLauncherExecutables}
          retroCores={state.system.retroCores}
          busy={busy}
          onOpenSettings={() => {
            setSettingsInitialTab("mooncellar");
            setHeaderView("settings");
          }}
          onOpenDownloads={() => setHeaderView("downloads")}
          onCancelDownload={cancelDownload}
          onRescanDownload={rescanDownload}
          onCreateInEditor={(game: MoonCellarGame) => {
            setDraft({
              name: game.name,
              info: {
                type: "umu",
                runner: state.defaultLauncherExecutables.umu?.trim() || undefined,
                category: "Game",
                mooncellarId: game.id,
                mooncellarSlug: game.slug,
                mooncellarName: game.name,
                mooncellarPrivate: false,
              },
              settings: [],
            });
            setEditingName(null);
            setHeaderView("editor");
          }}
          onSaveLauncher={async (launcher: Launcher) => {
            await runTask(t("task.save"), "save_launcher", {
              launcher,
              previousName: null,
            });
          }}
          onReload={async () => {
            await reload();
            setArtworkRev((r) => r + 1);
          }}
          onNotify={(title, text) => pushToast(title, text)}
        />
      )}

      <ToastHost items={toasts} />
      <GamepadHints
        gamepadName={gamepadName}
        runtimeLabel={isTauriRuntime() ? "MoonCellarHub" : t("shell.webMode")}
        labels={{
          navKeys: t("gamepad.navKeys"),
          navAction: t("gamepad.navAction"),
          selectKeys: t("gamepad.selectKeys"),
          selectAction: t("gamepad.selectAction"),
          tabsKeys: t("gamepad.tabsKeys"),
          tabsAction: t("gamepad.tabsAction"),
          connected: (name) => t("gamepad.connected", { name }),
        }}
      />
    </main>
  );
}
