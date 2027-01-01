import {
  type CSSProperties,
  Suspense,
  lazy,
  memo,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
const ImportModal = lazy(() =>
  import("../components/ImportModal").then((m) => ({ default: m.ImportModal })),
);
const SteamBulkExportModal = lazy(() =>
  import("../components/SteamBulkExportModal").then((m) => ({ default: m.SteamBulkExportModal })),
);
const SteamExportModal = lazy(() =>
  import("../components/SteamExportModal").then((m) => ({ default: m.SteamExportModal })),
);
import { type MessageKey, useI18n } from "../lib/i18n";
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
  LauncherExportStatus,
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
const FAVORITES_COLLAPSED_STORAGE_KEY = "mooncellarhub.launchers.favoritesCollapsed";

function loadViewMode(): LaunchersViewMode {
  try {
    const raw = window.localStorage.getItem(VIEW_STORAGE_KEY);
    if (raw === "list" || raw === "posters" || raw === "banners") return raw;
  } catch {
    // ignore storage errors
  }
  return "list";
}

function loadFavoritesCollapsed(): boolean {
  try {
    return window.localStorage.getItem(FAVORITES_COLLAPSED_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function formatPlaytime(
  totalSeconds: number,
  isRunning: boolean,
  t: (key: MessageKey, vars?: Record<string, string | number>) => string,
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

const LivePlaytime = memo(function LivePlaytime({
  running,
  staticSeconds,
}: {
  running?: RunningLauncher;
  staticSeconds: number;
}) {
  const { t } = useI18n();
  const [nowUnix, setNowUnix] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    if (!running) return;
    setNowUnix(Math.floor(Date.now() / 1000));
    const timer = window.setInterval(() => {
      setNowUnix(Math.floor(Date.now() / 1000));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [running]);

  const totalSeconds = running
    ? running.basePlaytimeSeconds + Math.max(0, nowUnix - running.startedAtUnix)
    : staticSeconds;

  return <>{formatPlaytime(totalSeconds, Boolean(running), t)}</>;
});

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
      return "pc";
    case "linux":
      return "linux";
    case "pcsx2":
      return "ps2";
    case "rpcs3":
      return "ps3";
    case "duckstation":
      return "ps1";
    case "ppsspp":
      return "psp";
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

function HeartIcon({ size = 15, filled = false }: { size?: number; filled?: boolean }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill={filled ? "currentColor" : "none"}
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" />
    </svg>
  );
}

export function LaunchersPage({
  launchers,
  launcherIcons,
  launcherArtwork,
  launcherExports,
  artworkRev,
  artworkRevs,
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
  onToggleFavorite,
  onForceKillAll,
  onGenerate,
  onRemoveExport,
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
  launcherExports: Record<string, LauncherExportStatus>;
  artworkRev: number;
  artworkRevs?: Record<string, number>;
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
  onToggleFavorite: (name: string, favorite: boolean) => void;
  onForceKillAll: () => void;
  onGenerate: (kind: "scripts" | "desktop" | "all", only?: string) => void;
  onRemoveExport: (kind: "scripts" | "desktop" | "steam", name: string) => void;
  onDelete: (name: string, scripts: boolean, desktop: boolean, prefix: boolean) => void;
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
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [favoritesCollapsed, setFavoritesCollapsed] = useState<boolean>(loadFavoritesCollapsed);
  const [viewMode, setViewMode] = useState<LaunchersViewMode>(loadViewMode);
  const [cardZoom, setCardZoom] = useState<number>(loadCardZoom);
  const [deleteTarget, setDeleteTarget] = useState<Launcher | null>(null);
  const [steamTarget, setSteamTarget] = useState<Launcher | null>(null);
  const [steamBulkOpen, setSteamBulkOpen] = useState(false);
  const [delScripts, setDelScripts] = useState(true);
  const [delDesktop, setDelDesktop] = useState(true);
  const [delPrefix, setDelPrefix] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [importMode, setImportMode] = useState<0 | 1 | 2 | 3>(0);
  const [openMenu, setOpenMenu] = useState<"import" | "build" | null>(null);
  const [openInfoName, setOpenInfoName] = useState<string | null>(null);
  const [openExportName, setOpenExportName] = useState<string | null>(null);
  const [openMoreName, setOpenMoreName] = useState<string | null>(null);
  const toolbarRef = useRef<HTMLDivElement>(null);

  const revFor = (name: string) => artworkRev + (artworkRevs?.[name] ?? 0);

  const normalizePrefixPath = (value?: string | null) =>
    (value ?? "").trim().replace(/\/+$/, "");

  const isSharedDefaultPrefix = (normalized: string) =>
    /\/(\.umu|\.proton)$/.test(normalized) || /\/compatdata(\/|$)/.test(normalized);

  const countOtherLaunchersUsingPrefix = (launcher: Launcher) => {
    const norm = normalizePrefixPath(launcher.info.prefix);
    if (!norm) return 0;
    return launchers.filter(
      (other) => other.name !== launcher.name && normalizePrefixPath(other.info.prefix) === norm,
    ).length;
  };

  const openDeleteModal = (launcher: Launcher) => {
    const norm = normalizePrefixPath(launcher.info.prefix);
    const sharedCount = countOtherLaunchersUsingPrefix(launcher);
    setDeleteTarget(launcher);
    setDelScripts(true);
    setDelDesktop(true);
    setDelPrefix(Boolean(norm) && sharedCount === 0 && !isSharedDefaultPrefix(norm));
  };

  const deletePrefix = deleteTarget ? normalizePrefixPath(deleteTarget.info.prefix) : "";
  const sharedPrefixCount = deleteTarget ? countOtherLaunchersUsingPrefix(deleteTarget) : 0;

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

  const toggleFavoritesCollapsed = () => {
    setFavoritesCollapsed((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(FAVORITES_COLLAPSED_STORAGE_KEY, next ? "1" : "0");
      } catch {
        // ignore storage errors
      }
      return next;
    });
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

  const faugusCount = useMemo(
    () => faugusSources.reduce((acc, s) => acc + s.gamesCount, 0),
    [faugusSources],
  );
  const lutrisCount = useMemo(
    () => lutrisSources.reduce((acc, s) => acc + s.supportedCount, 0),
    [lutrisSources],
  );
  const wlibCount = useMemo(
    () => wlibSources.reduce((acc, s) => acc + s.installedCount, 0),
    [wlibSources],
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

  const totalFavoriteCount = useMemo(
    () => launchers.reduce((acc, l) => acc + (l.info.favorite ? 1 : 0), 0),
    [launchers],
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return launchers.filter((l) => {
      if (favoritesOnly && !l.info.favorite) return false;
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
  }, [launchers, query, selectedCategory, favoritesOnly]);

  const favoriteLaunchers = useMemo(
    () => filtered.filter((l) => Boolean(l.info.favorite)),
    [filtered],
  );

  const regularLaunchers = useMemo(
    () => filtered.filter((l) => !l.info.favorite),
    [filtered],
  );

  const showFavoritesSection = !favoritesOnly && favoriteLaunchers.length > 0;

  const openMooncellarPlaythrough = (launcher: Launcher, running?: RunningLauncher) => {
    const slug = launcher.info.mooncellarSlug?.trim();
    if (!slug) return;
    const totalSeconds = running
      ? running.basePlaytimeSeconds +
        Math.max(0, Math.floor(Date.now() / 1000) - running.startedAtUnix)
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

  const renderExportPopover = (launcher: Launcher) => {
    const status = launcherExports[launcher.name] ?? {
      steam: false,
      desktop: false,
      script: false,
    };
    const items: Array<{
      key: "steam" | "desktop" | "script";
      label: string;
      checked: boolean;
      onToggle: () => void;
    }> = [
      {
        key: "steam",
        label: t("launchers.exportSteam"),
        checked: status.steam,
        onToggle: () => {
          if (status.steam) {
            onRemoveExport("steam", launcher.name);
          } else {
            setOpenExportName(null);
            setSteamTarget(launcher);
          }
        },
      },
      {
        key: "desktop",
        label: t("launchers.exportDesktop"),
        checked: status.desktop,
        onToggle: () => {
          if (status.desktop) {
            onRemoveExport("desktop", launcher.name);
          } else {
            onGenerate("desktop", launcher.name);
          }
        },
      },
      {
        key: "script",
        label: t("launchers.exportScript"),
        checked: status.script,
        onToggle: () => {
          if (status.script) {
            onRemoveExport("scripts", launcher.name);
          } else {
            onGenerate("scripts", launcher.name);
          }
        },
      },
    ];

    return (
      <div className="mch-popover mch-popover--right mch-export-popover" role="menu">
        {items.map((item) => (
          <button
            key={item.key}
            type="button"
            role="menuitemcheckbox"
            aria-checked={item.checked}
            data-mc-focusable=""
            disabled={busy}
            className="mch-popover__item mch-popover__item--check"
            onClick={item.onToggle}
          >
            <span className="mch-popover__item-label">
              <span
                className={`mch-popover__checkbox${item.checked ? " mch-popover__checkbox--checked" : ""}`}
                aria-hidden="true"
              >
                {item.checked ? "✓" : ""}
              </span>
              <span>{item.label}</span>
            </span>
          </button>
        ))}
      </div>
    );
  };

  const renderLauncherActions = (
    launcher: Launcher,
    running: RunningLauncher | undefined,
  ) => {
    const exportOpen = openExportName === launcher.name;
    const isFav = Boolean(launcher.info.favorite);
    const favLabel = isFav ? t("launchers.removeFavorite") : t("launchers.addFavorite");
    return (
    <>
      <button
        type="button"
        data-mc-focusable=""
        className={`mc-btn mc-icon-btn mch-fav-btn${isFav ? " mch-fav-btn--active" : ""}`}
        aria-label={favLabel}
        aria-pressed={isFav}
        title={favLabel}
        disabled={busy}
        onClick={() => onToggleFavorite(launcher.name, !isFav)}
      >
        <HeartIcon size={15} filled={isFav} />
      </button>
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
        {exportOpen && renderExportPopover(launcher)}
      </div>
      <IconButton
        icon="trash"
        kind="danger"
        label={t("common.delete")}
        disabled={busy}
        onClick={() => openDeleteModal(launcher)}
      />
    </>
    );
  };

  const renderCardDockActions = (launcher: Launcher, running: RunningLauncher | undefined) => {
    const exportOpen = openExportName === launcher.name;
    const moreOpen = openMoreName === launcher.name;
    const isFav = Boolean(launcher.info.favorite);
    const favLabel = isFav ? t("launchers.removeFavorite") : t("launchers.addFavorite");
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
          {exportOpen && renderExportPopover(launcher)}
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
              <button
                type="button"
                role="menuitem"
                data-mc-focusable=""
                className={`mch-popover__item${isFav ? " mch-popover__item--favorite" : ""}`}
                onClick={() => {
                  setOpenMoreName(null);
                  onToggleFavorite(launcher.name, !isFav);
                }}
              >
                <span className="mch-popover__item-label">
                  <HeartIcon size={14} filled={isFav} />
                  {favLabel}
                </span>
              </button>
              <div className="mch-popover__divider" />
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
                  openDeleteModal(launcher);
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
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setImportMode(3);
                    setImportOpen(true);
                  }}
                >
                  <span>{t("launchers.importFromWlib")}</span>
                  {wlibCount > 0 && <span className="mch-popover__badge">{wlibCount}</span>}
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
          <div className="mch-launchers-bar__summary">
            <span className="mc-caption">
              {t("launchers.countLabel", { count: filtered.length })}
            </span>
            {launchers.length > 0 && (
              <button
                type="button"
                data-mc-focusable=""
                className={`mch-fav-chip${favoritesOnly ? " mch-fav-chip--active" : ""}`}
                aria-pressed={favoritesOnly}
                onClick={() => setFavoritesOnly((prev) => !prev)}
              >
                <HeartIcon size={13} filled={favoritesOnly || totalFavoriteCount > 0} />
                <span>{t("launchers.favoritesOnly")}</span>
                {totalFavoriteCount > 0 && (
                  <span className="mch-fav-chip__count">{totalFavoriteCount}</span>
                )}
              </button>
            )}
          </div>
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

        {(() => {
          const renderLaunchersCollection = (items: Launcher[]) => {
            if (viewMode === "posters") {
              return (
                <div className="mch-poster-grid" style={posterGridStyle}>
                  {items.map((launcher) => {
                    const art = launcherArtwork[launcher.name];
                    const rev = revFor(launcher.name);
                    const iconSrc = launcherIcons[launcher.name] || artworkSrc(art?.icon, rev);
                    const posterSrc =
                      artworkSrc(art?.poster, rev) || artworkSrc(art?.banner, rev);
                    const running = runningByName.get(launcher.name);
                    const isFav = Boolean(launcher.info.favorite);
                    const favLabel = isFav
                      ? t("launchers.removeFavorite")
                      : t("launchers.addFavorite");
                    const staticPlaytimeSeconds = launcherPlaytime[launcher.name] ?? 0;
                    const popoverOpen =
                      openExportName === launcher.name || openMoreName === launcher.name;
                    return (
                      <div
                        key={launcher.name}
                        className={`mch-poster-card${isFav ? " mch-poster-card--favorite" : ""}${running ? " mch-poster-card--running" : ""}${popoverOpen ? " mch-poster-card--popover-open" : ""}`}
                      >
                        <div className="mch-poster-card__media">
                          <div className="mch-poster-card__art">
                            {posterSrc ? (
                              <img
                                src={posterSrc}
                                alt=""
                                draggable={false}
                                loading="lazy"
                                decoding="async"
                              />
                            ) : iconSrc ? (
                              <div className="mch-poster-card__fallback">
                                <img
                                  className="mch-icon-thumb mch-icon-thumb--lg"
                                  src={iconSrc}
                                  alt=""
                                  draggable={false}
                                  loading="lazy"
                                  decoding="async"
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
                              <button
                                type="button"
                                data-mc-focusable=""
                                className={`mch-fav-badge-btn${isFav ? " mch-fav-badge-btn--active" : ""}`}
                                aria-label={favLabel}
                                aria-pressed={isFav}
                                title={favLabel}
                                disabled={busy}
                                onClick={() => onToggleFavorite(launcher.name, !isFav)}
                              >
                                <HeartIcon size={14} filled={isFav} />
                              </button>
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
                            title={`${launcher.info.type}${launcher.info.category ? ` · ${launcher.info.category}` : ""}`}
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
                              <LivePlaytime running={running} staticSeconds={staticPlaytimeSeconds} />
                            </span>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              );
            }

            if (viewMode === "banners") {
              return (
                <div className="mch-banner-grid" style={bannerGridStyle}>
                  {items.map((launcher) => {
                    const art = launcherArtwork[launcher.name];
                    const rev = revFor(launcher.name);
                    const iconSrc = launcherIcons[launcher.name] || artworkSrc(art?.icon, rev);
                    const bannerSrc =
                      artworkSrc(art?.banner, rev) ||
                      artworkSrc(art?.hero, rev) ||
                      artworkSrc(art?.poster, rev);
                    const running = runningByName.get(launcher.name);
                    const isFav = Boolean(launcher.info.favorite);
                    const favLabel = isFav
                      ? t("launchers.removeFavorite")
                      : t("launchers.addFavorite");
                    const staticPlaytimeSeconds = launcherPlaytime[launcher.name] ?? 0;
                    const popoverOpen =
                      openExportName === launcher.name || openMoreName === launcher.name;
                    return (
                      <div
                        key={launcher.name}
                        className={`mch-banner-card${isFav ? " mch-banner-card--favorite" : ""}${running ? " mch-banner-card--running" : ""}${popoverOpen ? " mch-banner-card--popover-open" : ""}`}
                      >
                        <div className="mch-banner-card__media">
                          {bannerSrc ? (
                            <img
                              src={bannerSrc}
                              alt=""
                              draggable={false}
                              loading="lazy"
                              decoding="async"
                            />
                          ) : (
                            <div className="mch-banner-card__fallback" />
                          )}
                          <div className="mch-banner-card__scrim" />
                          <div className="mch-banner-card__top">
                            {running && (
                              <StatusBadge tone={running.stopping ? "attention" : "positive"}>
                                <span
                                  className={`mch-banner-live-dot${running.stopping ? " mch-banner-live-dot--stopping" : ""}`}
                                />
                                {running.stopping ? t("launchers.stopping") : t("launchers.running")}
                              </StatusBadge>
                            )}
                            <button
                              type="button"
                              data-mc-focusable=""
                              className={`mch-fav-badge-btn${isFav ? " mch-fav-badge-btn--active" : ""}`}
                              aria-label={favLabel}
                              aria-pressed={isFav}
                              title={favLabel}
                              disabled={busy}
                              onClick={() => onToggleFavorite(launcher.name, !isFav)}
                            >
                              <HeartIcon size={14} filled={isFav} />
                            </button>
                          </div>
                          <div className="mch-banner-card__overlay">
                            {iconSrc ? (
                              <img
                                className="mch-icon-thumb"
                                src={iconSrc}
                                alt=""
                                draggable={false}
                                loading="lazy"
                                decoding="async"
                              />
                            ) : (
                              <div className="mch-icon-thumb">HUB</div>
                            )}
                            <div className="mch-list-row__main">
                              <span className="mch-list-row__title mch-launcher-title" title={launcher.name}>
                                {launcher.name}
                              </span>
                              <div className="mch-launcher-meta">
                                <StatusBadge tone="accent">{launcher.info.type}</StatusBadge>
                                {launcher.info.category && <StatusBadge>{launcher.info.category}</StatusBadge>}
                              </div>
                            </div>
                          </div>
                        </div>
                        <div className="mch-banner-card__footer">
                          <div className="mch-banner-card__actions mch-card-actions">
                            {renderCardDockActions(launcher, running)}
                          </div>
                          <span
                            className={`mch-playtime mch-banner-card__playtime${running ? " mch-playtime--active" : ""}`}
                            title={t("launchers.playtimeTitle")}
                          >
                            <Icon name="clock" size={12} />
                            <LivePlaytime running={running} staticSeconds={staticPlaytimeSeconds} />
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>
              );
            }

            return (
              <div className="mch-list">
                {items.map((launcher) => {
                  const art = launcherArtwork[launcher.name];
                  const rev = revFor(launcher.name);
                  const iconSrc = launcherIcons[launcher.name] || artworkSrc(art?.icon, rev);
                  const running = runningByName.get(launcher.name);
                  const isFav = Boolean(launcher.info.favorite);
                  const staticPlaytimeSeconds = launcherPlaytime[launcher.name] ?? 0;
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
                      className={`mch-list-row mch-list-row--launcher${isFav ? " mch-list-row--favorite" : ""}${running ? " mch-list-row--running" : ""}${popoverOpen ? " mch-list-row--popover-open" : ""}`}
                    >
                      {iconSrc ? (
                        <img
                          className="mch-icon-thumb"
                          src={iconSrc}
                          alt=""
                          draggable={false}
                          loading="lazy"
                          decoding="async"
                        />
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
                            <LivePlaytime running={running} staticSeconds={staticPlaytimeSeconds} />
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
            );
          };

          if (filtered.length === 0) {
            return (
              <p className="mc-caption">
                {launchers.length === 0
                  ? t("launchers.empty")
                  : favoritesOnly && totalFavoriteCount === 0
                    ? t("launchers.emptyFavorites")
                    : t("launchers.emptyFilter")}
              </p>
            );
          }

          if (showFavoritesSection) {
            return (
              <div className="mch-launchers-sections">
                <section className="mch-launchers-section" aria-label={t("launchers.favoritesSection")}>
                  <button
                    type="button"
                    data-mc-focusable=""
                    className="mch-section-header mch-section-header--favorite"
                    aria-expanded={!favoritesCollapsed}
                    onClick={toggleFavoritesCollapsed}
                  >
                    <span className="mch-section-header__left">
                      <HeartIcon size={15} filled />
                      <span>{t("launchers.favoritesSection")}</span>
                      <span className="mch-section-header__pill">{favoriteLaunchers.length}</span>
                    </span>
                    <span className="mch-section-header__toggle">
                      {favoritesCollapsed
                        ? `▸ ${t("launchers.favoritesExpand")}`
                        : `▾ ${t("launchers.favoritesCollapse")}`}
                    </span>
                  </button>
                  {!favoritesCollapsed && renderLaunchersCollection(favoriteLaunchers)}
                </section>

                {regularLaunchers.length > 0 && (
                  <>
                    <div className="mch-section-divider" />
                    <section
                      className="mch-launchers-section"
                      aria-label={t("launchers.allLaunchersSection")}
                    >
                      <div className="mch-section-header mch-section-header--static">
                        <span className="mch-section-header__left">
                          <span>{t("launchers.allLaunchersSection")}</span>
                          <span className="mch-section-header__pill">{regularLaunchers.length}</span>
                        </span>
                      </div>
                      {renderLaunchersCollection(regularLaunchers)}
                    </section>
                  </>
                )}
              </div>
            );
          }

          return renderLaunchersCollection(filtered);
        })()}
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
                onDelete(deleteTarget.name, delScripts, delDesktop, Boolean(deletePrefix) && delPrefix);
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
        {deletePrefix && (
          <>
            <ToggleSwitch
              label={t("launchers.deletePrefix")}
              checked={delPrefix}
              onChange={setDelPrefix}
            />
            <p className="mc-caption" style={{ marginTop: -4, wordBreak: "break-all" }}>
              {deletePrefix}
              {sharedPrefixCount > 0 && (
                <>
                  {" — "}
                  <strong style={{ color: "var(--color-danger, #ff6b6b)" }}>
                    {t("launchers.deletePrefixShared", { count: sharedPrefixCount })}
                  </strong>
                </>
              )}
            </p>
          </>
        )}
      </Modal>

      {importOpen && (
        <Suspense fallback={null}>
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
        </Suspense>
      )}

      {steamTarget && (
        <Suspense fallback={null}>
          <SteamExportModal
            open={Boolean(steamTarget)}
            launcher={steamTarget}
            artwork={launcherArtwork[steamTarget.name]}
            artworkRev={revFor(steamTarget.name)}
            steamAccounts={steamAccounts}
            onClose={() => setSteamTarget(null)}
            onArtworkUpdated={onArtworkUpdated}
            onSteamChanged={onRefreshState}
            onNotify={onNotify}
          />
        </Suspense>
      )}

      {steamBulkOpen && (
        <Suspense fallback={null}>
          <SteamBulkExportModal
            open={steamBulkOpen}
            launchers={launchers}
            steamAccounts={steamAccounts}
            onClose={() => setSteamBulkOpen(false)}
            onDone={onRefreshState}
            onNotify={onNotify}
          />
        </Suspense>
      )}
    </>
  );
}
