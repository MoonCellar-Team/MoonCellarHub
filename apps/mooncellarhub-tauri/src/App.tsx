import { useCallback, useEffect, useState } from "react";
import "./mooncellarhub.css";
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
import { EditorPage } from "./pages/EditorPage";
import { LaunchersPage } from "./pages/LaunchersPage";
import { LegendaryPage } from "./pages/LegendaryPage";
import { LogsPage } from "./pages/LogsPage";
import { PackagesPage } from "./pages/PackagesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SteamPage } from "./pages/SteamPage";
import { WinePage } from "./pages/WinePage";
import type {
  AppState,
  Launcher,
  LegendGame,
  LegendaryInstallResult,
  ProtonRelease,
  ReleaseAsset,
  TrayStatus,
} from "./types";

const BASE_TABS = ["Лаунчеры", "Редактор", "Пакеты", "Wine / UMU", "Legendary", "Steam"];

const EMPTY_STATE: AppState = {
  dataDir: "~/.local/share/MoonCellarHub",
  launchers: [],
  launcherIcons: {},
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
  legacyHlu: null,
};

function newLauncherDraft(): Launcher {
  return {
    name: "",
    info: { type: "wine", category: "Game" },
    settings: [],
  };
}

export function App() {
  const [tab, setTab] = useState(0);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [state, setState] = useState<AppState>(EMPTY_STATE);
  const [draft, setDraft] = useState<Launcher>(newLauncherDraft);
  const [editingName, setEditingName] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [logs, setLogs] = useState<string[]>([]);
  const [progress, setProgress] = useState<{ fraction: number; label: string } | null>(null);
  const [gamepadName, setGamepadName] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [tray, setTray] = useState<TrayStatus>({ available: false, closeToTray: true });

  const tabs = [...BASE_TABS, logs.length > 0 ? `Логи (${logs.length})` : "Логи"];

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
            pushToast("Буфер обмена", "Скопировано в буфер обмена", "check");
            return;
          } catch {
            // fall through to browser clipboard API
          }
        }
        await navigator.clipboard.writeText(text);
        pushToast("Буфер обмена", "Скопировано в буфер обмена", "check");
      } catch (err) {
        pushToast("Ошибка копирования", String(err), "bolt");
      }
    },
    [pushToast],
  );

  const reload = useCallback(async () => {
    try {
      const next = await invokeOrFallback<AppState>("load_state", undefined, () => EMPTY_STATE);
      setState(next);
    } catch (err) {
      pushToast("Ошибка загрузки", String(err));
    }
  }, [pushToast]);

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
          "Настройки",
          next.closeToTray
            ? "Закрытие окна сворачивает приложение в трей"
            : "Закрытие окна полностью завершает приложение",
          "check",
        );
      } catch (err) {
        pushToast("Настройки", String(err), "bolt");
      }
    },
    [pushToast, tray],
  );

  const quitApp = useCallback(async () => {
    try {
      await invokeOrFallback<void>("quit_app", undefined, () => undefined);
    } catch (err) {
      pushToast("Выход", String(err), "bolt");
    }
  }, [pushToast]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const unsubs: Array<() => void> = [];
    import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (disposed) return;
        const u1 = await listen<string>("mooncellarhub-log", (ev) => {
          setLogs((prev) => [...prev.slice(-300), ev.payload]);
        });
        const u2 = await listen<{ fraction: number; label: string }>("mooncellarhub-progress", (ev) => {
          setProgress(ev.payload);
        });
        if (disposed) {
          u1();
          u2();
        } else {
          unsubs.push(u1, u2);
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
      setSettingsOpen(false);
      setTab((t) => (t - 1 + tabs.length) % tabs.length);
    },
    onNextTab: () => {
      setSettingsOpen(false);
      setTab((t) => (t + 1) % tabs.length);
    },
    onBack: () => {
      if (settingsOpen) {
        setSettingsOpen(false);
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
  ) => {
    setBusy(true);
    setProgress(null);
    try {
      const msg = await invokeOrFallback<string>(cmd, args, () => `${title} (Web preview)`);
      pushToast(title, msg, icon);
      await reload();
    } catch (err) {
      setLogs((prev) => [...prev.slice(-300), `ERROR: ${String(err)}`]);
      pushToast("Ошибка", String(err), "bolt");
    } finally {
      setBusy(false);
      setProgress(null);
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
        pushToast("Legendary", `Установлен ${res.version} в ${res.installDir}`, "check");
      } else {
        pushToast(
          "Legendary установлен",
          `Скачан в ${res.installDir}. Добавьте этот каталог в PATH.`,
          "bolt",
        );
      }
      await reload();
      return res;
    } catch (err) {
      setLogs((prev) => [...prev.slice(-300), `ERROR: ${String(err)}`]);
      pushToast("Ошибка", String(err), "bolt");
      return null;
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  return (
    <main className="mc-shell">
      <header className="mc-header">
        <div className="mc-brand-bar">
          <BrandLogo variant="text" alt="MoonCellarHub" />
        </div>
        <div className="mch-header-actions">
          <StatusBadge tone={busy ? "attention" : "positive"}>
            {busy ? "Выполняется задача..." : state.dataDir}
          </StatusBadge>
          <Button
            kind={settingsOpen ? "accent" : "ghost"}
            onClick={() => setSettingsOpen((open) => !open)}
          >
            <Icon name="sliders" size={16} />
            Настройки
          </Button>
        </div>
      </header>

      <Segmented
        items={tabs}
        current={settingsOpen ? -1 : tab}
        onChange={(next) => {
          setSettingsOpen(false);
          setTab(next);
        }}
        showShoulders
        ariaLabel="Разделы MoonCellarHub"
      />

      {settingsOpen && (
        <SettingsPage
          dataDir={state.dataDir}
          gpu={state.system.gpu}
          tray={tray}
          isTauri={isTauriRuntime()}
          onSetCloseToTray={setCloseToTray}
          onQuit={quitApp}
          onCopy={copyText}
          onBack={() => setSettingsOpen(false)}
        />
      )}

      {!settingsOpen && tab === 0 && (
        <LaunchersPage
          launchers={state.launchers}
          launcherIcons={state.launcherIcons}
          faugusSources={state.faugusSources}
          legacyHlu={state.legacyHlu}
          busy={busy}
          onCreate={() => {
            setDraft(newLauncherDraft());
            setEditingName(null);
            setTab(1);
          }}
          onEdit={(launcher) => {
            setDraft(structuredClone(launcher));
            setEditingName(launcher.name);
            setTab(1);
          }}
          onRun={(name) => runTask("Запуск", "run_launcher", { name }, "play")}
          onGenerate={(kind, only) =>
            runTask("Генерация", "generate_launchers", { kind, only: only ?? null })
          }
          onDelete={(name, scripts, desktop) =>
            runTask("Удаление", "delete_launcher", { name, scripts, desktop })
          }
          onImportFaugus={(options) => runTask("Импорт Faugus", "faugus_import_games", { options })}
          onImportLegacy={(options) => runTask("Импорт HLU", "legacy_import_hlu", { options })}
          onNotify={(title, text) => pushToast(title, text)}
        />
      )}

      {!settingsOpen && tab === 1 && (
        <EditorPage
          draft={draft}
          previousName={editingName}
          iconSrc={state.launcherIcons[draft.name] ?? (editingName ? state.launcherIcons[editingName] : undefined)}
          catalog={state.settingsCatalog}
          prefixes={state.prefixes}
          runners={state.runners}
          protonTools={state.umu.protonTools}
          cores={state.system.retroCores}
          busy={busy}
          onChange={setDraft}
          onSave={async () => {
            await runTask("Сохранение", "save_launcher", {
              launcher: draft,
              previousName: editingName,
            });
            setTab(0);
          }}
          onCancel={() => setTab(0)}
          onCopy={copyText}
          onIconUpdated={(name, dataUrl) => {
            setState((prev) => ({
              ...prev,
              launcherIcons: { ...prev.launcherIcons, [name]: dataUrl },
            }));
          }}
          onNotify={(title, text) => pushToast(title, text)}
        />
      )}

      {!settingsOpen && tab === 2 && (
        <PackagesPage
          packages={state.packages}
          umu={state.umu}
          luxtorpeda={state.luxtorpeda}
          legendary={state.legendaryStatus}
          busy={busy}
          onUpdateSettings={() => runTask("Каталог", "update_settings_catalog")}
          onInstallGit={(name) => runTask("Git-пакет", "install_git_package", { name })}
          onInstallLatest={(name) => runTask("Релиз", "install_latest_package", { name })}
          onFetchReleases={(name) =>
            invokeOrFallback<ReleaseAsset[]>("fetch_package_releases", { name }, () => [])
          }
          onInstallRelease={(name, asset) =>
            runTask("Релиз", "install_release_package", { name, asset })
          }
          onUmuInstall={(force) => runTask("UMU", "umu_install", { force })}
          onUmuInstallComponents={(force) =>
            runTask("UMU Компоненты", "umu_install_components", { force })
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
          onCopy={copyText}
          onNotify={(title, text) => pushToast(title, text)}
        />
      )}

      {!settingsOpen && tab === 3 && (
        <WinePage
          prefixes={state.prefixes}
          runners={state.runners}
          umu={state.umu}
          busy={busy}
          onCreatePrefix={(kind, arch, name, prefix, runner) =>
            runTask("Префикс", "prefix_create", { kind, arch, name, prefix, runner })
          }
          onDeletePrefix={(kind, index, removeDir) =>
            runTask("Префикс", "prefix_delete", { kind, index, removeDir })
          }
          onPrefixRun={(kind, prefix, runner, command) =>
            runTask("Команда префикса", "prefix_run", { kind, prefix, runner, command })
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
            runTask("Раннер", "runner_add", { kind, name, path })
          }
          onDeleteRunner={(kind, index, removeDir) =>
            runTask("Раннер", "runner_delete", { kind, index, removeDir })
          }
          onOpenPackages={() => setTab(2)}
        />
      )}

      {!settingsOpen && tab === 4 && (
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
          onAction={(kind, appName, path) =>
            runTask("Legendary", "legendary_action", {
              kind,
              appName: appName ?? null,
              path: path ?? null,
            })
          }
          onOpenPackages={() => setTab(2)}
          onCopy={copyText}
        />
      )}

      {!settingsOpen && tab === 5 && (
        <SteamPage
          system={state.system}
          catalog={state.settingsCatalog}
          onCopy={copyText}
        />
      )}

      {!settingsOpen && tab === 6 && (
        <LogsPage
          logs={logs}
          progress={progress}
          onCopy={copyText}
          onClear={() => setLogs([])}
        />
      )}

      <ToastHost items={toasts} />
      <GamepadHints
        gamepadName={gamepadName}
        runtimeLabel={isTauriRuntime() ? "MoonCellarHub" : "Web режим"}
      />
    </main>
  );
}
