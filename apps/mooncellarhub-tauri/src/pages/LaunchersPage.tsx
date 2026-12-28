import { useEffect, useMemo, useRef, useState } from "react";
import { ImportModal } from "../components/ImportModal";
import { useI18n } from "../lib/i18n";
import {
  Box,
  Button,
  Icon,
  Input,
  Modal,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  FaugusImportOptions,
  FaugusSource,
  Launcher,
  LegacyHluSource,
  LegacyImportOptions,
  LutrisImportOptions,
  LutrisSource,
  RunningLauncher,
} from "../types";

function formatPlaytime(
  totalSeconds: number,
  isRunning: boolean,
  t: (key: any, vars?: Record<string, string | number>) => string,
): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const seconds = safe % 60;

  if (hours > 0) {
    return t("launchers.playtimeHoursMinutes", { hours, minutes });
  }
  if (isRunning) {
    if (minutes > 0) {
      return t("launchers.playtimeMinutesSeconds", { minutes, seconds });
    }
    return t("launchers.playtimeSeconds", { seconds });
  }
  if (minutes > 0) {
    return t("launchers.playtimeMinutes", { minutes });
  }
  if (safe > 0) {
    return t("launchers.playtimeSeconds", { seconds: safe });
  }
  return t("launchers.playtimeMinutes", { minutes: 0 });
}

export function LaunchersPage({
  launchers,
  launcherIcons,
  launcherPlaytime,
  runningLaunchers,
  faugusSources,
  lutrisSources,
  legacyHlu,
  busy,
  onCreate,
  onEdit,
  onRun,
  onStop,
  onForceKillAll,
  onGenerate,
  onDelete,
  onImportFaugus,
  onImportLutris,
  onImportLegacy,
  onCopy,
  onNotify,
}: {
  launchers: Launcher[];
  launcherIcons: Record<string, string>;
  launcherPlaytime: Record<string, number>;
  runningLaunchers: RunningLauncher[];
  faugusSources: FaugusSource[];
  lutrisSources: LutrisSource[];
  legacyHlu: LegacyHluSource | null;
  busy: boolean;
  onCreate: () => void;
  onEdit: (launcher: Launcher) => void;
  onRun: (name: string) => void;
  onStop: (name: string) => void;
  onForceKillAll: () => void;
  onGenerate: (kind: "scripts" | "desktop" | "all", only?: string) => void;
  onDelete: (name: string, scripts: boolean, desktop: boolean) => void;
  onImportFaugus: (options: FaugusImportOptions) => Promise<void>;
  onImportLutris: (options: LutrisImportOptions) => Promise<void>;
  onImportLegacy: (options: LegacyImportOptions) => Promise<void>;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<Launcher | null>(null);
  const [delScripts, setDelScripts] = useState(true);
  const [delDesktop, setDelDesktop] = useState(true);
  const [importOpen, setImportOpen] = useState(false);
  const [importMode, setImportMode] = useState<0 | 1 | 2>(0);
  const [openMenu, setOpenMenu] = useState<"import" | "build" | null>(null);
  const [openInfoName, setOpenInfoName] = useState<string | null>(null);
  const [nowUnix, setNowUnix] = useState(() => Math.floor(Date.now() / 1000));
  const toolbarRef = useRef<HTMLDivElement>(null);

  const runningByName = useMemo(() => {
    const map = new Map<string, RunningLauncher>();
    for (const item of runningLaunchers) {
      map.set(item.name, item);
    }
    return map;
  }, [runningLaunchers]);

  useEffect(() => {
    if (runningLaunchers.length === 0) return;
    setNowUnix(Math.floor(Date.now() / 1000));
    const timer = window.setInterval(() => {
      setNowUnix(Math.floor(Date.now() / 1000));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [runningLaunchers.length]);

  const faugusCount = useMemo(
    () => faugusSources.reduce((acc, s) => acc + s.gamesCount, 0),
    [faugusSources],
  );
  const lutrisCount = useMemo(
    () => lutrisSources.reduce((acc, s) => acc + s.supportedCount, 0),
    [lutrisSources],
  );
  const legacyCount = legacyHlu?.launchersCount ?? 0;

  useEffect(() => {
    if (!openMenu && !openInfoName) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as HTMLElement | null;
      if (openMenu && toolbarRef.current && !toolbarRef.current.contains(target)) {
        setOpenMenu(null);
      }
      if (openInfoName && !target?.closest(".mch-info-popover-anchor")) {
        setOpenInfoName(null);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpenMenu(null);
        setOpenInfoName(null);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu, openInfoName]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return launchers;
    return launchers.filter(
      (l) =>
        l.name.toLowerCase().includes(q) ||
        l.info.type.toLowerCase().includes(q) ||
        (l.info.category ?? "").toLowerCase().includes(q),
    );
  }, [launchers, query]);

  return (
    <>
      <Box>
        <div className="mc-row" ref={toolbarRef}>
          <Button kind="accent" onClick={onCreate} disabled={busy}>
            {t("launchers.new")}
          </Button>

          <div className="mch-popover-anchor">
            <Button
              onClick={() => setOpenMenu((m) => (m === "import" ? null : "import"))}
              disabled={busy}
            >
              {t("launchers.import")} ▾
            </Button>
            {openMenu === "import" && (
              <div className="mch-popover" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setImportMode(0);
                    setImportOpen(true);
                  }}
                >
                  <span>{t("launchers.importFromFaugus")}</span>
                  {faugusCount > 0 && <span className="mch-popover__badge">{faugusCount}</span>}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setImportMode(1);
                    setImportOpen(true);
                  }}
                >
                  <span>{t("launchers.importFromLutris")}</span>
                  {lutrisCount > 0 && <span className="mch-popover__badge">{lutrisCount}</span>}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setImportMode(2);
                    setImportOpen(true);
                  }}
                >
                  <span>{t("launchers.importFromHlu")}</span>
                  {legacyCount > 0 && <span className="mch-popover__badge">{legacyCount}</span>}
                </button>
              </div>
            )}
          </div>

          <div className="mch-popover-anchor">
            <Button
              onClick={() => setOpenMenu((m) => (m === "build" ? null : "build"))}
              disabled={busy}
            >
              {t("launchers.build")} ▾
            </Button>
            {openMenu === "build" && (
              <div className="mch-popover" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    onGenerate("all");
                  }}
                >
                  <span>{t("launchers.buildAll")}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    onGenerate("scripts");
                  }}
                >
                  <span>{t("launchers.scriptsAll")}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    onGenerate("desktop");
                  }}
                >
                  <span>{t("launchers.desktopAll")}</span>
                </button>
              </div>
            )}
          </div>

          <div className="mch-toolbar-spacer" />

          <Button
            kind="danger"
            onClick={onForceKillAll}
            title={t("launchers.forceKillAllHint")}
          >
            <Icon name="power" size={14} />
            {runningLaunchers.length > 0
              ? t("launchers.forceKillAllCount", { count: runningLaunchers.length })
              : t("launchers.forceKillAll")}
          </Button>
        </div>

        <Input
          value={query}
          onChange={setQuery}
          placeholder={t("launchers.searchPlaceholder")}
        />

        {filtered.length === 0 ? (
          <p className="mc-caption">
            {launchers.length === 0
              ? t("launchers.empty")
              : t("launchers.emptyFilter")}
          </p>
        ) : (
          <div className="mch-list">
            {filtered.map((launcher) => {
              const iconSrc = launcherIcons[launcher.name];
              const running = runningByName.get(launcher.name);
              const totalPlaytimeSeconds = running
                ? running.basePlaytimeSeconds + Math.max(0, nowUnix - running.startedAtUnix)
                : (launcherPlaytime[launcher.name] ?? 0);
              const targetPath =
                launcher.info.exec ||
                launcher.info.rom ||
                launcher.info.id ||
                launcher.info.executable ||
                "";
              const infoOpen = openInfoName === launcher.name;
              return (
                <div
                  key={launcher.name}
                  className={`mch-list-row mch-list-row--launcher${running ? " mch-list-row--running" : ""}${infoOpen ? " mch-list-row--popover-open" : ""}`}
                >
                  {iconSrc ? (
                    <img className="mch-icon-thumb" src={iconSrc} alt="" draggable={false} />
                  ) : (
                    <div className="mch-icon-thumb">HUB</div>
                  )}
                  <div className="mch-list-row__main">
                    <span className="mch-list-row__title mch-launcher-title" title={launcher.name}>
                      {launcher.name}
                    </span>
                    <div className="mch-launcher-meta">
                      <div className="mch-popover-anchor mch-info-popover-anchor">
                        <button
                          type="button"
                          data-mc-focusable=""
                          className={`mch-info-btn${infoOpen ? " mch-info-btn--open" : ""}`}
                          title={t("launchers.infoTitle")}
                          aria-label={t("launchers.infoTitle")}
                          aria-expanded={infoOpen}
                          onClick={() =>
                            setOpenInfoName((prev) =>
                              prev === launcher.name ? null : launcher.name,
                            )
                          }
                        >
                          <Icon name="info" size={14} />
                        </button>
                        {infoOpen && (
                          <div className="mch-popover mch-info-popover" role="dialog">
                            <div className="mch-info-popover__header">
                              <span className="mch-info-popover__label">
                                {t("launchers.pathLabel")}
                              </span>
                              {targetPath && (
                                <button
                                  type="button"
                                  data-mc-focusable=""
                                  className="mch-info-popover__copy"
                                  onClick={() => onCopy(targetPath)}
                                >
                                  {t("common.copy")}
                                </button>
                              )}
                            </div>
                            <div className="mch-info-popover__path">
                              {targetPath || "—"}
                            </div>
                          </div>
                        )}
                      </div>
                      {running && (
                        <StatusBadge tone={running.stopping ? "attention" : "positive"}>
                          {running.stopping ? t("launchers.stopping") : t("launchers.running")}
                        </StatusBadge>
                      )}
                      <StatusBadge tone="accent">{launcher.info.type}</StatusBadge>
                      {launcher.info.category && <StatusBadge>{launcher.info.category}</StatusBadge>}
                      {launcher.settings.length > 0 && (
                        <StatusBadge tone="positive">
                          {t("launchers.settingsCount", { count: launcher.settings.length })}
                        </StatusBadge>
                      )}
                      <span
                        className={`mch-playtime${running ? " mch-playtime--active" : ""}`}
                        title={t("launchers.playtimeTitle")}
                      >
                        <Icon name="clock" size={12} />
                        {formatPlaytime(totalPlaytimeSeconds, Boolean(running), t)}
                      </span>
                    </div>
                  </div>
                  <div className="mch-launcher-actions">
                    {running ? (
                      <Button
                        kind="danger"
                        onClick={() => onStop(launcher.name)}
                        title={running.stopping ? t("launchers.stoppingHint") : undefined}
                      >
                        <Icon name="stop" size={14} />
                        {running.stopping ? t("launchers.stopping") : t("launchers.stop")}
                      </Button>
                    ) : (
                      <Button kind="accent" onClick={() => onRun(launcher.name)} disabled={busy}>
                        <Icon name="play" size={14} />
                        {t("launchers.run")}
                      </Button>
                    )}
                    <Button onClick={() => onEdit(launcher)} disabled={busy}>
                      {t("launchers.edit")}
                    </Button>
                    <Button onClick={() => onGenerate("all", launcher.name)} disabled={busy}>
                      {t("launchers.build")}
                    </Button>
                    <Button
                      kind="danger"
                      onClick={() => {
                        setDeleteTarget(launcher);
                        setDelScripts(true);
                        setDelDesktop(true);
                      }}
                      disabled={busy}
                    >
                      {t("common.delete")}
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Box>

      <Modal
        open={Boolean(deleteTarget)}
        title={t("launchers.deleteTitle", { name: deleteTarget?.name ?? "" })}
        onClose={() => setDeleteTarget(null)}
        footer={
          <>
            <Button
              kind="danger"
              onClick={() => {
                if (!deleteTarget) return;
                onDelete(deleteTarget.name, delScripts, delDesktop);
                setDeleteTarget(null);
              }}
            >
              {t("common.delete")}
            </Button>
            <Button kind="ghost" onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
          </>
        }
      >
        <p className="mc-caption">
          {t("launchers.deleteDesc")}
        </p>
        <ToggleSwitch
          label={t("launchers.deleteScript")}
          checked={delScripts}
          onChange={setDelScripts}
        />
        <ToggleSwitch
          label={t("launchers.deleteDesktop")}
          checked={delDesktop}
          onChange={setDelDesktop}
        />
      </Modal>

      <ImportModal
        open={importOpen}
        initialMode={importMode}
        faugusSources={faugusSources}
        lutrisSources={lutrisSources}
        legacyHlu={legacyHlu}
        busy={busy}
        onClose={() => setImportOpen(false)}
        onImportFaugus={onImportFaugus}
        onImportLutris={onImportLutris}
        onImportLegacy={onImportLegacy}
        onNotify={onNotify}
      />
    </>
  );
}
