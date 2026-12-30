import { type CSSProperties, useEffect, useMemo, useRef, useState } from "react";
import { ImportModal } from "../components/ImportModal";
import { SteamBulkExportModal } from "../components/SteamBulkExportModal";
import { SteamExportModal } from "../components/SteamExportModal";
import { useI18n } from "../lib/i18n";
import { artworkSrc, invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Icon,
  IconButton,
  Input,
  Modal,
  Segmented,
  StatusBadge,
  SubTabs,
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

const ZOOM_STORAGE_KEY = "mooncellarhub.launchers.zoom";
const ZOOM_MIN = 65;
const ZOOM_MAX = 160;
const ZOOM_DEFAULT = 100;

function loadCardZoom(): number {
  try {
    const raw = window.localStorage.getItem(ZOOM_STORAGE_KEY);
    const parsed = raw ? Number(raw) : NaN;
    if (Number.isFinite(parsed)) {
      return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(parsed)));
    }
  } catch {
    // ignore storage errors
  }
  return ZOOM_DEFAULT;
}

function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function inferMooncellarPlatformHint(launcher: Launcher): string | null {
  const type = launcher.info.type;
  const romLower = (launcher.info.rom ?? "").toLowerCase();
  switch (type) {
    case "wine":
    case "proton":
    case "umu":
    case "legendary":
    case "steam":
      return "pc";
    case "linux":
      return "linux";
    case "pcsx2":
      return "ps2";
    case "rpcs3":
      return "ps3";
    case "eden":
      return "switch";
    case "dolphin":
      if (romLower.includes("gamecube") || romLower.endsWith(".gcm") || romLower.endsWith(".gcz")) {
        return "gamecube";
      }
      if (romLower.includes("wii") || romLower.endsWith(".wbfs")) {
        return "wii";
      }
      return "dolphin";
    case "retroarch": {
      if (romLower.endsWith(".gba")) return "gba";
      if (romLower.endsWith(".gbc")) return "gbc";
      if (romLower.endsWith(".gb")) return "gb";
      if (romLower.endsWith(".nds")) return "nds";
      if (romLower.endsWith(".3ds") || romLower.endsWith(".cia")) return "3ds";
      if (romLower.endsWith(".sfc") || romLower.endsWith(".smc")) return "snes";
      if (romLower.endsWith(".nes")) return "nes";
      if (romLower.endsWith(".n64") || romLower.endsWith(".z64") || romLower.endsWith(".v64")) {
        return "n64";
      }
      if (romLower.endsWith(".md") || romLower.endsWith(".gen")) return "megadrive";
      if (romLower.endsWith(".pbp")) return "psp";
      return null;
    }
    default:
      return null;
  }
}

function buildMooncellarPlaythroughUrl(
  webBaseUrl: string,
  slug: string,
  playtimeSeconds: number,
  platformHint?: string | null,
): string {
  const base = (webBaseUrl || "https://mooncellar.space").replace(/\/+$/, "");
  const params = new URLSearchParams({
    playthrough: "new",
    category: "completed",
    date: todayIsoDate(),
  });
  if (playtimeSeconds > 0) {
    const hours = Math.max(0.1, Math.round((playtimeSeconds / 3600) * 10) / 10);
    params.set("time", String(hours));
  }
  if (platformHint) {
    params.set("platform", platformHint);
  }
  return `${base}/games/${encodeURIComponent(slug)}?${params.toString()}`;
}

function MoreDotsIcon({ size = 16 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
    >
      <circle cx="5" cy="12" r="1.8" />
      <circle cx="12" cy="12" r="1.8" />
      <circle cx="19" cy="12" r="1.8" />
    </svg>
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
  mooncellarWebUrl,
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
  onRefreshState,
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
  mooncellarWebUrl?: string;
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
  onRefreshState: () => void;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [selectedCategory, setSelectedCategory] = useState<string>("__all__");
  const [viewMode, setViewMode] = useState<LaunchersViewMode>(loadViewMode);
  const [cardZoom, setCardZoom] = useState<number>(loadCardZoom);
  const [deleteTarget, setDeleteTarget] = useState<Launcher | null>(null);
  const [steamTarget, setSteamTarget] = useState<Launcher | null>(null);
  const [steamBulkOpen, setSteamBulkOpen] = useState(false);
  const [delScripts, setDelScripts] = useState(true);
  const [delDesktop, setDelDesktop] = useState(true);
  const [importOpen, setImportOpen] = useState(false);
  const [importMode, setImportMode] = useState<0 | 1 | 2>(0);
  const [openMenu, setOpenMenu] = useState<"import" | "build" | null>(null);
  const [openInfoName, setOpenInfoName] = useState<string | null>(null);
  const [openExportName, setOpenExportName] = useState<string | null>(null);
  const [openMoreName, setOpenMoreName] = useState<string | null>(null);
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

  const changeCardZoom = (next: number) => {
    const clamped = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(next)));
    setCardZoom(clamped);
    try {
      window.localStorage.setItem(ZOOM_STORAGE_KEY, String(clamped));
    } catch {
      // ignore storage errors
    }
  };

  const posterGridStyle = useMemo(
    () =>
      ({
        "--mch-poster-min": `${Math.round(190 * (cardZoom / 100))}px`,
      }) as CSSProperties,
    [cardZoom],
  );

  const bannerGridStyle = useMemo(
    () =>
      ({
        "--mch-banner-min": `${Math.round(340 * (cardZoom / 100))}px`,
      }) as CSSProperties,
    [cardZoom],
  );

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
    if (!openMenu && !openInfoName && !openExportName && !openMoreName) return;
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
      if (openMoreName && !target?.closest(".mch-more-popover-anchor")) {
        setOpenMoreName(null);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpenMenu(null);
        setOpenInfoName(null);
        setOpenExportName(null);
        setOpenMoreName(null);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu, openInfoName, openExportName, openMoreName]);

  const categoryTabs = useMemo(() => {
    const counts = new Map<string, number>();
    let uncategorizedCount = 0;
    for (const l of launchers) {
      const cat = (l.info.category ?? "").trim();
      if (!cat) {
        uncategorizedCount += 1;
      } else {
        counts.set(cat, (counts.get(cat) ?? 0) + 1);
      }
    }
    const sorted = Array.from(counts.entries()).sort((a, b) => a[0].localeCompare(b[0]));
    const tabs: Array<{ key: string; label: string }> = [
      { key: "__all__", label: `${t("launchers.categoryAll")} (${launchers.length})` },
      ...sorted.map(([cat, count]) => ({ key: cat, label: `${cat} (${count})` })),
    ];
    if (uncategorizedCount > 0) {
      tabs.push({
        key: "__uncategorized__",
        label: `${t("launchers.categoryUncategorized")} (${uncategorizedCount})`,
      });
    }
    return tabs;
  }, [launchers, t]);

  useEffect(() => {
    if (
      selectedCategory !== "__all__" &&
      !categoryTabs.some((tabItem) => tabItem.key === selectedCategory)
    ) {
      setSelectedCategory("__all__");
    }
  }, [categoryTabs, selectedCategory]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return launchers.filter((l) => {
      const cat = (l.info.category ?? "").trim();
      if (selectedCategory === "__uncategorized__") {
        if (cat) return false;
      } else if (selectedCategory !== "__all__") {
        if (cat !== selectedCategory) return false;
      }
      if (!q) return true;
      return (
        l.name.toLowerCase().includes(q) ||
        l.info.type.toLowerCase().includes(q) ||
        cat.toLowerCase().includes(q)
      );
    });
  }, [launchers, query, selectedCategory]);

  const openMooncellarPlaythrough = (launcher: Launcher, running?: RunningLauncher) => {
    const slug = launcher.info.mooncellarSlug?.trim();
    if (!slug) return;
    const totalSeconds = running
      ? running.basePlaytimeSeconds + Math.max(0, nowUnix - running.startedAtUnix)
      : (launcherPlaytime[launcher.name] ?? 0);
    const url = buildMooncellarPlaythroughUrl(
      mooncellarWebUrl || "https://mooncellar.space",
      slug,
      totalSeconds,
      inferMooncellarPlatformHint(launcher),
    );
    void invokeOrFallback("open_external_url", { url }, () => {
      window.open(url, "_blank", "noopener,noreferrer");
    });
  };

  const renderLauncherActions = (
    launcher: Launcher,
    running: RunningLauncher | undefined,
  ) => {
    const exportOpen = openExportName === launcher.name;
    return (
    <>
      {running ? (
        <IconButton
          key="stop"
          icon="stop"
          kind="danger"
          label={running.stopping ? t("launchers.stoppingHint") : t("launchers.stop")}
          onClick={() => onStop(launcher.name)}
        />
      ) : (
        <IconButton
          key="play"
          icon="play"
          kind="accent"
          label={t("launchers.run")}
          disabled={busy}
          onClick={() => onRun(launcher.name)}
        />
      )}
      <IconButton
        icon="edit"
        label={t("launchers.edit")}
        disabled={busy}
        onClick={() => onEdit(launcher)}
      />
      {launcher.info.mooncellarSlug && (
        <IconButton
          icon="check-square"
          label={t("launchers.logPlaythrough")}
          disabled={busy}
          onClick={() => openMooncellarPlaythrough(launcher, running)}
        />
      )}
      <div className="mch-popover-anchor mch-export-popover-anchor">
        <IconButton
          icon="export"
          label={t("launchers.build")}
          active={exportOpen}
          ariaExpanded={exportOpen || undefined}
          disabled={busy}
          onClick={() => {
            setOpenMenu(null);
            setOpenInfoName(null);
            setOpenMoreName(null);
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
      <IconButton
        icon="trash"
        kind="danger"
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

  const renderCardDockActions = (launcher: Launcher, running: RunningLauncher | undefined) => {
    const exportOpen = openExportName === launcher.name;
    const moreOpen = openMoreName === launcher.name;
    return (
      <>
        {running ? (
          <IconButton
            key="stop"
            icon="stop"
            kind="danger"
            label={running.stopping ? t("launchers.stoppingHint") : t("launchers.stop")}
            onClick={() => onStop(launcher.name)}
          />
        ) : (
          <IconButton
            key="play"
            icon="play"
            kind="accent"
            label={t("launchers.run")}
            disabled={busy}
            onClick={() => onRun(launcher.name)}
          />
        )}
        <IconButton
          icon="edit"
          kind="ghost"
          label={t("launchers.edit")}
          disabled={busy}
          onClick={() => onEdit(launcher)}
        />
        <div className="mch-popover-anchor mch-export-popover-anchor">
          <IconButton
            icon="export"
            kind="ghost"
            label={t("launchers.build")}
            active={exportOpen}
            ariaExpanded={exportOpen || undefined}
            disabled={busy}
            onClick={() => {
              setOpenMenu(null);
              setOpenInfoName(null);
              setOpenMoreName(null);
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
        <div className="mch-popover-anchor mch-more-popover-anchor">
          <button
            type="button"
            data-mc-focusable=""
            className={`mc-btn mc-icon-btn mc-btn--ghost${moreOpen ? " mc-btn--active" : ""}`}
            aria-label={t("launchers.moreActions")}
            title={t("launchers.moreActions")}
            aria-expanded={moreOpen || undefined}
            disabled={busy}
            onClick={() => {
              setOpenMenu(null);
              setOpenInfoName(null);
              setOpenExportName(null);
              setOpenMoreName((prev) => (prev === launcher.name ? null : launcher.name));
            }}
          >
            <MoreDotsIcon size={15} />
          </button>
          {moreOpen && (
            <div className="mch-popover mch-popover--right mch-more-popover" role="menu">
              {launcher.info.mooncellarSlug && (
                <>
                  <button
                    type="button"
                    role="menuitem"
                    data-mc-focusable=""
                    className="mch-popover__item"
                    onClick={() => {
                      setOpenMoreName(null);
                      openMooncellarPlaythrough(launcher, running);
                    }}
                  >
                    <span className="mch-popover__item-label">
                      <Icon name="check-square" size={14} />
                      {t("launchers.logPlaythrough")}
                    </span>
                  </button>
                  <div className="mch-popover__divider" />
                </>
              )}
              <button
                type="button"
                role="menuitem"
                data-mc-focusable=""
                className="mch-popover__item mch-popover__item--danger"
                onClick={() => {
                  setOpenMoreName(null);
                  setDeleteTarget(launcher);
                  setDelScripts(true);
                  setDelDesktop(true);
                }}
              >
                <span className="mch-popover__item-label">
                  <Icon name="trash" size={14} />
                  {t("common.delete")}
                </span>
              </button>
            </div>
          )}
        </div>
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
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setSteamBulkOpen(true);
                  }}
                >
                  <span>{t("launchers.steamAll")}</span>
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

        {categoryTabs.length > 2 && (
          <SubTabs
            items={categoryTabs.map((item) => item.label)}
            current={Math.max(
              0,
              categoryTabs.findIndex((item) => item.key === selectedCategory),
            )}
            onChange={(idx) => {
              const next = categoryTabs[idx];
              if (next) setSelectedCategory(next.key);
            }}
            ariaLabel={t("editor.categoryLabel")}
          />
        )}

        <div className="mch-launchers-bar">
          <span className="mc-caption">
            {t("launchers.countLabel", { count: filtered.length })}
          </span>
          <div className="mch-launchers-bar__controls">
            {viewMode !== "list" && (
              <div className="mch-zoom-control" title={t("launchers.zoom")}>
                <Icon name="zoom-in" size={14} className="mch-zoom-icon" />
                <input
                  type="range"
                  className="mch-zoom-slider"
                  min={ZOOM_MIN}
                  max={ZOOM_MAX}
                  step={5}
                  value={cardZoom}
                  aria-label={t("launchers.zoom")}
                  onChange={(e) => changeCardZoom(Number(e.target.value))}
                />
                <button
                  type="button"
                  className="mch-zoom-value"
                  title={t("launchers.zoomReset")}
                  onClick={() => changeCardZoom(ZOOM_DEFAULT)}
                >
                  {cardZoom}%
                </button>
              </div>
            )}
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
        </div>

        {filtered.length === 0 ? (
          <p className="mc-caption">
            {launchers.length === 0
              ? t("launchers.empty")
              : t("launchers.emptyFilter")}
          </p>
        ) : viewMode === "posters" ? (
          <div className="mch-poster-grid" style={posterGridStyle}>
            {filtered.map((launcher) => {
              const art = launcherArtwork[launcher.name];
              const iconSrc = launcherIcons[launcher.name] || artworkSrc(art?.icon, artworkRev);
              const posterSrc =
                artworkSrc(art?.poster, artworkRev) || artworkSrc(art?.banner, artworkRev);
              const running = runningByName.get(launcher.name);
              const totalPlaytimeSeconds = running
                ? running.basePlaytimeSeconds + Math.max(0, nowUnix - running.startedAtUnix)
                : (launcherPlaytime[launcher.name] ?? 0);
              const popoverOpen =
                openExportName === launcher.name || openMoreName === launcher.name;
              const playtimeLabel = formatPlaytime(totalPlaytimeSeconds, Boolean(running), t);
              return (
                <div
                  key={launcher.name}
                  className={`mch-poster-card${running ? " mch-poster-card--running" : ""}${popoverOpen ? " mch-poster-card--popover-open" : ""}`}
                >
                  <div className="mch-poster-card__media">
                    <div className="mch-poster-card__art">
                      {posterSrc ? (
                        <img src={posterSrc} alt="" draggable={false} />
                      ) : iconSrc ? (
                        <div className="mch-poster-card__fallback">
                          <img
                            className="mch-icon-thumb mch-icon-thumb--lg"
                            src={iconSrc}
                            alt=""
                            draggable={false}
                          />
                        </div>
                      ) : (
                        <div className="mch-poster-card__fallback">
                          <div className="mch-icon-thumb mch-icon-thumb--lg">HUB</div>
                        </div>
                      )}
                    </div>
                    <div className="mch-poster-card__badges">
                      <span className="mch-runner-pill">{launcher.info.type}</span>
                      <div className="mch-poster-card__badges-right">
                        {running && (
                          <StatusBadge tone={running.stopping ? "attention" : "positive"}>
                            {running.stopping ? t("launchers.stopping") : t("launchers.running")}
                          </StatusBadge>
                        )}
                        {launcher.info.mooncellarPrivate && (
                          <StatusBadge tone="attention">{t("mc.privateBadge")}</StatusBadge>
                        )}
                      </div>
                    </div>
                    <div className="mch-poster-dock mch-card-actions">
                      {renderCardDockActions(launcher, running)}
                    </div>
                  </div>
                  <div className="mch-poster-card__body">
                    <span className="mch-list-row__title mch-launcher-title" title={launcher.name}>
                      {launcher.name}
                    </span>
                    <div
                      className="mch-poster-card__meta"
                      title={`${launcher.info.type}${launcher.info.category ? ` · ${launcher.info.category}` : ""} · ${playtimeLabel}`}
                    >
                      <span>{launcher.info.type}</span>
                      {launcher.info.category && (
                        <>
                          <span className="mch-meta-dot">·</span>
                          <span>{launcher.info.category}</span>
                        </>
                      )}
                      <span className="mch-meta-dot">·</span>
                      <span className={running ? "mch-playtime--active" : undefined}>
                        {playtimeLabel}
                      </span>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        ) : viewMode === "banners" ? (
          <div className="mch-banner-grid" style={bannerGridStyle}>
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
              const popoverOpen =
                openExportName === launcher.name || openMoreName === launcher.name;
              return (
                <div
                  key={launcher.name}
                  className={`mch-banner-card${running ? " mch-banner-card--running" : ""}${popoverOpen ? " mch-banner-card--popover-open" : ""}`}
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
                  <div className="mch-banner-card__footer mch-card-actions">
                    {renderCardDockActions(launcher, running)}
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

      <SteamBulkExportModal
        open={steamBulkOpen}
        launchers={launchers}
        steamAccounts={steamAccounts}
        onClose={() => setSteamBulkOpen(false)}
        onDone={onRefreshState}
        onNotify={onNotify}
      />
    </>
  );
}
