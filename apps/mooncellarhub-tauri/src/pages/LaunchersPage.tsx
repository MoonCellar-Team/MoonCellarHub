import { useEffect, useMemo, useRef, useState } from "react";
import { ImportModal } from "../components/ImportModal";
import { SteamExportModal } from "../components/SteamExportModal";
import { useI18n } from "../lib/i18n";
import { artworkSrc } from "../lib/tauri";
import {
  Box,
  Button,
  Icon,
  Input,
  Modal,
  Segmented,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  FaugusImportOptions,
  FaugusSource,
  Launcher,
  LauncherArtwork,
  LegacyHluSource,
  LegacyImportOptions,
  LutrisImportOptions,
  LutrisSource,
  RunningLauncher,
  SteamAccount,
  WlibImportOptions,
  WlibSource,
} from "../types";

type LaunchersViewMode = "list" | "posters" | "banners";
const VIEW_MODES: LaunchersViewMode[] = ["list", "posters", "banners"];
const VIEW_STORAGE_KEY = "mooncellarhub.launchersView";

function loadViewMode(): LaunchersViewMode {
  try {
    const raw = window.localStorage.getItem(VIEW_STORAGE_KEY);
    if (raw === "list" || raw === "posters" || raw === "banners") return raw;
  } catch {
    // ignore storage errors
  }
  return "list";
}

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

function ActionGlyph({
  kind,
  size = 15,
}: {
  kind: "play" | "stop" | "edit" | "export" | "delete";
  size?: number;
}) {
  if (kind === "play") {
    return <Icon name="play" size={size} />;
  }
  if (kind === "stop") {
    return <Icon name="stop" size={size} />;
  }
  const path =
    kind === "edit"
      ? "M12 20h9M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"
      : kind === "export"
        ? "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12"
        : "M3 6h18M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6M10 11v6M14 11v6";
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={path} />
    </svg>
  );
}

function IconActionButton({
  icon,
  label,
  tone = "default",
  active = false,
  disabled,
  onClick,
}: {
  icon: "play" | "stop" | "edit" | "export" | "delete";
  label: string;
  tone?: "default" | "accent" | "danger";
  active?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  const cls = [
    "mc-btn",
    tone !== "default" ? `mc-btn--${tone}` : "",
    "mch-icon-btn",
    active ? "mch-icon-btn--active" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <button
      type="button"
      data-mc-focusable=""
      className={cls}
      title={label}
      aria-label={label}
      aria-expanded={active || undefined}
      disabled={disabled}
      onClick={onClick}
    >
      <ActionGlyph kind={icon} size={15} />
    </button>
  );
}

export function LaunchersPage({
  launchers,
  launcherIcons,
  launcherArtwork,
  artworkRev,
  launcherPlaytime,
  runningLaunchers,
  steamAccounts,
  faugusSources,
  lutrisSources,
  wlibSources,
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
  onImportWlib,
  onImportLegacy,
  onArtworkUpdated,
  onCopy,
  onNotify,
}: {
  launchers: Launcher[];
  launcherIcons: Record<string, string>;
  launcherArtwork: Record<string, LauncherArtwork>;
  artworkRev: number;
  launcherPlaytime: Record<string, number>;
  runningLaunchers: RunningLauncher[];
  steamAccounts: SteamAccount[];
  faugusSources: FaugusSource[];
  lutrisSources: LutrisSource[];
  wlibSources: WlibSource[];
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
  onImportWlib: (options: WlibImportOptions) => Promise<void>;
  onImportLegacy: (options: LegacyImportOptions) => Promise<void>;
  onArtworkUpdated: (
    name: string,
    artwork: LauncherArtwork,
    iconDataUrl?: string | null,
    sgdbGameId?: number | null,
  ) => void;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [viewMode, setViewMode] = useState<LaunchersViewMode>(loadViewMode);
  const [deleteTarget, setDeleteTarget] = useState<Launcher | null>(null);
  const [steamTarget, setSteamTarget] = useState<Launcher | null>(null);
  const [delScripts, setDelScripts] = useState(true);
  const [delDesktop, setDelDesktop] = useState(true);
  const [importOpen, setImportOpen] = useState(false);
  const [importMode, setImportMode] = useState<0 | 1 | 2>(0);
  const [openMenu, setOpenMenu] = useState<"import" | "build" | null>(null);
  const [openInfoName, setOpenInfoName] = useState<string | null>(null);
  const [openExportName, setOpenExportName] = useState<string | null>(null);
  const [nowUnix, setNowUnix] = useState(() => Math.floor(Date.now() / 1000));
  const toolbarRef = useRef<HTMLDivElement>(null);

  const changeViewMode = (idx: number) => {
    const next = VIEW_MODES[idx] ?? "list";
    setViewMode(next);
    try {
      window.localStorage.setItem(VIEW_STORAGE_KEY, next);
    } catch {
      // ignore storage errors
    }
  };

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
    if (!openMenu && !openInfoName && !openExportName) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as HTMLElement | null;
      if (openMenu && toolbarRef.current && !toolbarRef.current.contains(target)) {
        setOpenMenu(null);
      }
      if (openInfoName && !target?.closest(".mch-info-popover-anchor")) {
        setOpenInfoName(null);
      }
      if (openExportName && !target?.closest(".mch-export-popover-anchor")) {
        setOpenExportName(null);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpenMenu(null);
        setOpenInfoName(null);
        setOpenExportName(null);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu, openInfoName, openExportName]);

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

  const renderLauncherActions = (
    launcher: Launcher,
    running: RunningLauncher | undefined,
  ) => {
    const exportOpen = openExportName === launcher.name;
    return (
    <>
      {running ? (
        <IconActionButton
          key="stop"
          icon="stop"
          tone="danger"
          label={running.stopping ? t("launchers.stoppingHint") : t("launchers.stop")}
          onClick={() => onStop(launcher.name)}
        />
      ) : (
        <IconActionButton
          key="play"
          icon="play"
          tone="accent"
          label={t("launchers.run")}
          disabled={busy}
          onClick={() => onRun(launcher.name)}
        />
      )}
      <IconActionButton
        icon="edit"
        label={t("launchers.edit")}
        disabled={busy}
        onClick={() => onEdit(launcher)}
      />
      <div className="mch-popover-anchor mch-export-popover-anchor">
        <IconActionButton
          icon="export"
          label={t("launchers.build")}
          active={exportOpen}
          disabled={busy}
          onClick={() => {
            setOpenMenu(null);
            setOpenInfoName(null);
            setOpenExportName((prev) => (prev === launcher.name ? null : launcher.name));
          }}
        />
        {exportOpen && (
          <div className="mch-popover mch-popover--right mch-export-popover" role="menu">
            <button
              type="button"
              role="menuitem"
              data-mc-focusable=""
              className="mch-popover__item"
              onClick={() => {
                setOpenExportName(null);
                setSteamTarget(launcher);
              }}
            >
              <span>{t("launchers.exportSteam")}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              data-mc-focusable=""
              className="mch-popover__item"
              onClick={() => {
                setOpenExportName(null);
                onGenerate("scripts", launcher.name);
              }}
            >
              <span>{t("launchers.exportScript")}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              data-mc-focusable=""
              className="mch-popover__item"
              onClick={() => {
                setOpenExportName(null);
                onGenerate("desktop", launcher.name);
              }}
            >
              <span>{t("launchers.exportDesktop")}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              data-mc-focusable=""
              className="mch-popover__item"
              onClick={() => {
                setOpenExportName(null);
                onGenerate("all", launcher.name);
              }}
            >
              <span>{t("launchers.exportScriptDesktop")}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              data-mc-focusable=""
              className="mch-popover__item"
              onClick={() => {
                setOpenExportName(null);
                onGenerate("all", launcher.name);
                setSteamTarget(launcher);
              }}
            >
              <span>{t("launchers.exportAll")}</span>
            </button>
          </div>
        )}
      </div>
      <IconActionButton
        icon="delete"
        tone="danger"
        label={t("common.delete")}
        disabled={busy}
        onClick={() => {
          setDeleteTarget(launcher);
          setDelScripts(true);
          setDelDesktop(true);
        }}
      />
    </>
    );
  };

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

        <div className="mc-row mc-row--between">
          <span className="mc-caption">
            {t("launchers.countLabel", { count: filtered.length })}
          </span>
          <Segmented
            items={[
              t("launchers.viewList"),
              t("launchers.viewPosters"),
              t("launchers.viewBanners"),
            ]}
            current={Math.max(0, VIEW_MODES.indexOf(viewMode))}
            onChange={changeViewMode}
          />
        </div>

        {filtered.length === 0 ? (
          <p className="mc-caption">
            {launchers.length === 0
              ? t("launchers.empty")
              : t("launchers.emptyFilter")}
          </p>
        ) : viewMode === "posters" ? (
          <div className="mch-poster-grid">
            {filtered.map((launcher) => {
              const art = launcherArtwork[launcher.name];
              const iconSrc = launcherIcons[launcher.name] || artworkSrc(art?.icon, artworkRev);
              const posterSrc =
                artworkSrc(art?.poster, artworkRev) || artworkSrc(art?.banner, artworkRev);
              const running = runningByName.get(launcher.name);
              const totalPlaytimeSeconds = running
                ? running.basePlaytimeSeconds + Math.max(0, nowUnix - running.startedAtUnix)
                : (launcherPlaytime[launcher.name] ?? 0);
              const exportOpen = openExportName === launcher.name;
              return (
                <div
                  key={launcher.name}
                  className={`mch-poster-card${running ? " mch-poster-card--running" : ""}${exportOpen ? " mch-poster-card--popover-open" : ""}`}
                >
                  <div className="mch-poster-card__media">
                    {posterSrc ? (
                      <img src={posterSrc} alt="" draggable={false} />
                    ) : iconSrc ? (
                      <div className="mch-poster-card__fallback">
                        <img className="mch-icon-thumb mch-icon-thumb--lg" src={iconSrc} alt="" draggable={false} />
                      </div>
                    ) : (
                      <div className="mch-poster-card__fallback">
                        <div className="mch-icon-thumb mch-icon-thumb--lg">HUB</div>
                      </div>
                    )}
                    <div className="mch-poster-card__badges">
                      {running && (
                        <StatusBadge tone={running.stopping ? "attention" : "positive"}>
                          {running.stopping ? t("launchers.stopping") : t("launchers.running")}
                        </StatusBadge>
                      )}
                      {launcher.info.mooncellarPrivate && (
                        <StatusBadge tone="attention">{t("mc.privateBadge")}</StatusBadge>
                      )}
                      <StatusBadge tone="accent">{launcher.info.type}</StatusBadge>
                    </div>
                  </div>
                  <div className="mch-poster-card__body">
                    <span className="mch-list-row__title mch-launcher-title" title={launcher.name}>
                      {launcher.name}
                    </span>
                    <div className="mch-launcher-meta">
                      {launcher.info.category && <StatusBadge>{launcher.info.category}</StatusBadge>}
                      <span
                        className={`mch-playtime${running ? " mch-playtime--active" : ""}`}
                        title={t("launchers.playtimeTitle")}
                      >
                        <Icon name="clock" size={12} />
                        {formatPlaytime(totalPlaytimeSeconds, Boolean(running), t)}
                      </span>
                    </div>
                    <div className="mch-card-actions">
                      {renderLauncherActions(launcher, running)}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        ) : viewMode === "banners" ? (
          <div className="mch-banner-grid">
            {filtered.map((launcher) => {
              const art = launcherArtwork[launcher.name];
              const iconSrc = launcherIcons[launcher.name] || artworkSrc(art?.icon, artworkRev);
              const bannerSrc =
                artworkSrc(art?.banner, artworkRev) ||
                artworkSrc(art?.hero, artworkRev) ||
                artworkSrc(art?.poster, artworkRev);
              const running = runningByName.get(launcher.name);
              const totalPlaytimeSeconds = running
                ? running.basePlaytimeSeconds + Math.max(0, nowUnix - running.startedAtUnix)
                : (launcherPlaytime[launcher.name] ?? 0);
              const exportOpen = openExportName === launcher.name;
              return (
                <div
                  key={launcher.name}
                  className={`mch-banner-card${running ? " mch-banner-card--running" : ""}${exportOpen ? " mch-banner-card--popover-open" : ""}`}
                >
                  <div className="mch-banner-card__media">
                    {bannerSrc ? (
                      <img src={bannerSrc} alt="" draggable={false} />
                    ) : (
                      <div className="mch-banner-card__fallback" />
                    )}
                    <div className="mch-banner-card__scrim" />
                    <div className="mch-banner-card__overlay">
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
                          {running && (
                            <StatusBadge tone={running.stopping ? "attention" : "positive"}>
                              {running.stopping ? t("launchers.stopping") : t("launchers.running")}
                            </StatusBadge>
                          )}
                          <StatusBadge tone="accent">{launcher.info.type}</StatusBadge>
                          {launcher.info.category && <StatusBadge>{launcher.info.category}</StatusBadge>}
                          <span
                            className={`mch-playtime${running ? " mch-playtime--active" : ""}`}
                            title={t("launchers.playtimeTitle")}
                          >
                            <Icon name="clock" size={12} />
                            {formatPlaytime(totalPlaytimeSeconds, Boolean(running), t)}
                          </span>
                        </div>
                      </div>
                    </div>
                  </div>
                  <div className="mch-banner-card__footer">
                    {renderLauncherActions(launcher, running)}
                  </div>
                </div>
              );
            })}
          </div>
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
              const popoverOpen = infoOpen || openExportName === launcher.name;
              return (
                <div
                  key={launcher.name}
                  className={`mch-list-row mch-list-row--launcher${running ? " mch-list-row--running" : ""}${popoverOpen ? " mch-list-row--popover-open" : ""}`}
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
                    {renderLauncherActions(launcher, running)}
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
        wlibSources={wlibSources}
        legacyHlu={legacyHlu}
        busy={busy}
        onClose={() => setImportOpen(false)}
        onImportFaugus={onImportFaugus}
        onImportLutris={onImportLutris}
        onImportWlib={onImportWlib}
        onImportLegacy={onImportLegacy}
        onNotify={onNotify}
      />

      <SteamExportModal
        open={Boolean(steamTarget)}
        launcher={steamTarget}
        artwork={steamTarget ? launcherArtwork[steamTarget.name] : undefined}
        artworkRev={artworkRev}
        steamAccounts={steamAccounts}
        onClose={() => setSteamTarget(null)}
        onArtworkUpdated={onArtworkUpdated}
        onNotify={onNotify}
      />
    </>
  );
}
