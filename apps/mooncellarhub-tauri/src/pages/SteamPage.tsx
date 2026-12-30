import {
  memo,
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  LoadingState,
  Modal,
  ProgressBar,
  Select,
  StatusBadge,
  SubTabs,
  type SelectOption,
} from "../mooncellar-ui";
import {
  type DownloadTask,
  type Launcher,
  type SteamLibraryGame,
  type SteamLibrarySnapshot,
  type SystemInfo,
} from "../types";

type SteamSubTab = 0 | 1;

type SteamSortKey =
  | "default"
  | "name"
  | "lastPlayed"
  | "playtime"
  | "size"
  | "rating"
  | "releaseYear"
  | "achievements";

type SortDirection = "asc" | "desc";

const VALID_SORT_KEYS: ReadonlySet<SteamSortKey> = new Set([
  "default",
  "name",
  "lastPlayed",
  "playtime",
  "size",
  "rating",
  "releaseYear",
  "achievements",
]);

const DEFAULT_SORT_DIR: Record<SteamSortKey, SortDirection> = {
  default: "desc",
  name: "asc",
  lastPlayed: "desc",
  playtime: "desc",
  size: "desc",
  rating: "desc",
  releaseYear: "desc",
  achievements: "desc",
};

const SORT_KEY_STORAGE = "mch.steam.sortBy";
const SORT_DIR_STORAGE = "mch.steam.sortDir";

function readStoredSortKey(): SteamSortKey {
  try {
    const raw = window.localStorage.getItem(SORT_KEY_STORAGE);
    if (raw && VALID_SORT_KEYS.has(raw as SteamSortKey)) {
      return raw as SteamSortKey;
    }
  } catch {
    // ignore storage errors
  }
  return "default";
}

function readStoredSortDir(fallbackKey: SteamSortKey): SortDirection {
  try {
    const raw = window.localStorage.getItem(SORT_DIR_STORAGE);
    if (raw === "asc" || raw === "desc") {
      return raw;
    }
  } catch {
    // ignore storage errors
  }
  return DEFAULT_SORT_DIR[fallbackKey];
}

function compareNullableNumber(
  aVal: number | null | undefined,
  bVal: number | null | undefined,
  dir: SortDirection,
  treatZeroAsMissing = false,
): number {
  const aMissing = aVal == null || !Number.isFinite(aVal) || (treatZeroAsMissing && aVal <= 0);
  const bMissing = bVal == null || !Number.isFinite(bVal) || (treatZeroAsMissing && bVal <= 0);
  if (aMissing && bMissing) return 0;
  if (aMissing) return 1;
  if (bMissing) return -1;
  return dir === "asc" ? aVal - bVal : bVal - aVal;
}

function compareSteamGames(
  a: SteamLibraryGame,
  b: SteamLibraryGame,
  sortBy: SteamSortKey,
  sortDir: SortDirection,
): number {
  const byName = () => a.name.localeCompare(b.name, undefined, { sensitivity: "base" });

  switch (sortBy) {
    case "name":
      return sortDir === "asc" ? byName() : -byName();
    case "lastPlayed":
      return (
        compareNullableNumber(a.lastPlayed, b.lastPlayed, sortDir, true) || byName()
      );
    case "playtime":
      return (
        compareNullableNumber(a.playtimeMinutes, b.playtimeMinutes, sortDir, true) || byName()
      );
    case "size":
      return (
        compareNullableNumber(a.sizeOnDisk, b.sizeOnDisk, sortDir, true) || byName()
      );
    case "rating":
      return compareNullableNumber(a.rating, b.rating, sortDir, true) || byName();
    case "releaseYear":
      return (
        compareNullableNumber(a.releaseYear, b.releaseYear, sortDir, true) || byName()
      );
    case "achievements": {
      const aHas = a.totalAchievements != null && a.totalAchievements > 0;
      const bHas = b.totalAchievements != null && b.totalAchievements > 0;
      if (!aHas && !bHas) return byName();
      if (!aHas) return 1;
      if (!bHas) return -1;
      const aRatio = (a.unlockedAchievements ?? 0) / a.totalAchievements!;
      const bRatio = (b.unlockedAchievements ?? 0) / b.totalAchievements!;
      const cmp = sortDir === "asc" ? aRatio - bRatio : bRatio - aRatio;
      if (cmp !== 0) return cmp;
      const aUnlocked = a.unlockedAchievements ?? 0;
      const bUnlocked = b.unlockedAchievements ?? 0;
      const unlockedCmp = sortDir === "asc" ? aUnlocked - bUnlocked : bUnlocked - aUnlocked;
      return unlockedCmp || byName();
    }
    case "default":
    default:
      return 0;
  }
}

const PAGE_SIZE = 48;

const SteamGameCard = memo(function SteamGameCard({
  game,
  dl,
  hasLauncher,
  isCreating,
  onSelect,
  onOpenDownloads,
  onOpenLaunchers,
  onCreateLauncher,
  onInstall,
}: {
  game: SteamLibraryGame;
  dl: DownloadTask | undefined;
  hasLauncher: boolean;
  isCreating: boolean;
  onSelect: (game: SteamLibraryGame) => void;
  onOpenDownloads: () => void;
  onOpenLaunchers: () => void;
  onCreateLauncher: (game: SteamLibraryGame) => void;
  onInstall: (game: SteamLibraryGame) => void;
}) {
  const { t } = useI18n();
  const pct = dl ? Math.round(Math.max(0, Math.min(1, dl.progress)) * 100) : 0;
  const isStaging = dl?.status === "extracting";
  const isPaused = dl?.status === "queued";

  return (
    <div
      role="button"
      tabIndex={0}
      className={`mch-mc-card${!game.installed && !dl ? " mch-steam-card--dim" : ""}${dl ? " mch-steam-card--downloading" : ""}`}
      onClick={() => onSelect(game)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect(game);
        }
      }}
    >
      <div className="mch-mc-card__cover">
        {game.cover ? (
          <img src={game.cover} alt={game.name} loading="lazy" decoding="async" />
        ) : (
          <span className="mc-caption mch-mc-card__fallback">{game.name}</span>
        )}
        <div className="mch-mc-card__scrim" />

        <div className="mch-mc-card__top">
          <div>
            {dl ? (
              <span
                className={`mch-mc-chip ${isStaging ? "mch-steam-chip--patching" : "mch-steam-chip--downloading"}`}
              >
                {isPaused
                  ? `${t("steam.statusPaused")} · ${pct}%`
                  : isStaging
                    ? `${t("steam.statusPatching")} ${pct}%`
                    : `↓ ${pct}%`}
              </span>
            ) : hasLauncher ? (
              <span className="mch-mc-chip mch-steam-chip--launcher">
                ✓ {t("steam.statusInLaunchers")}
              </span>
            ) : game.installed ? (
              <span className="mch-mc-chip mch-steam-chip--installed">
                {t("steam.statusInstalled")}
              </span>
            ) : (
              <span className="mch-mc-chip">{t("steam.statusNotInstalled")}</span>
            )}
          </div>
          {game.mooncellarId && (
            <span className="mch-mc-chip mch-steam-chip--mc">MC</span>
          )}
        </div>

        <div className="mch-mc-card__bottom" style={{ flexDirection: "column", gap: "6px" }}>
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              width: "100%",
              gap: "6px",
            }}
          >
            <div>
              {game.rating != null && (
                <span className="mch-mc-chip">★ {game.rating.toFixed(1)}</span>
              )}
            </div>
            <div>
              {dl && dl.speedBps > 0 ? (
                <span className="mch-mc-chip">{formatSpeed(dl.speedBps)}</span>
              ) : game.totalAchievements != null && game.totalAchievements > 0 ? (
                <span className="mch-mc-chip">
                  🏆 {game.unlockedAchievements ?? 0}/{game.totalAchievements}
                </span>
              ) : null}
            </div>
          </div>
          {dl && (
            <div className="mch-steam-mini-bar">
              <div
                className={`mch-steam-mini-bar__fill${isStaging ? " mch-steam-mini-bar__fill--patching" : ""}`}
                style={{ width: `${pct}%` }}
              />
            </div>
          )}
        </div>
      </div>

      <div className="mch-mc-card__body">
        <div className="mch-list-row__title mch-mc-card__title" title={game.name}>
          {game.name}
        </div>
        <div className="mch-list-row__sub mch-mc-card__sub mch-steam-card__meta">
          <span>
            {game.releaseYear ? `${game.releaseYear}` : `AppID ${game.appId}`}
            {game.genres.length > 0 ? ` · ${game.genres[0]}` : ""}
          </span>
          {game.sizeOnDisk > 0 && <span>{formatBytes(game.sizeOnDisk)}</span>}
        </div>

        {dl && (
          <div
            className={`mch-steam-short-status${isStaging ? " mch-steam-short-status--patching" : ""}`}
          >
            <span>
              {isPaused
                ? t("steam.statusPaused")
                : isStaging
                  ? `${t("steam.statusPatching")} · ${pct}%`
                  : `${t("steam.statusDownloading")} · ${pct}%`}
            </span>
            <span>
              {dl.etaSecs != null && dl.etaSecs > 0
                ? formatEta(dl.etaSecs)
                : isStaging
                  ? "Disk"
                  : ""}
            </span>
          </div>
        )}

        <div
          className="mch-mc-card__actions"
          onClick={(e) => e.stopPropagation()}
          onKeyDown={(e) => e.stopPropagation()}
        >
          {dl ? (
            <Button kind="ghost" onClick={onOpenDownloads}>
              {t("steam.viewInDownloads")}
            </Button>
          ) : game.installed ? (
            hasLauncher ? (
              <Button kind="ghost" onClick={onOpenLaunchers}>
                {t("steam.statusInLaunchers")}
              </Button>
            ) : (
              <Button
                kind="accent"
                disabled={isCreating}
                onClick={() => onCreateLauncher(game)}
              >
                {t("steam.createLauncherBtn")}
              </Button>
            )
          ) : (
            <Button kind="ghost" onClick={() => onInstall(game)}>
              ↓ {t("steam.downloadBtn")}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
});

export function SteamPage({
  system,
  launchers,
  downloads,
  mooncellarWebUrl,
  onOpenDownloads,
  onOpenLaunchers,
  onRefreshState,
  onNotify,
}: {
  system: SystemInfo;
  launchers: Launcher[];
  downloads: DownloadTask[];
  mooncellarWebUrl: string;
  onOpenDownloads: () => void;
  onOpenLaunchers: () => void;
  onRefreshState: () => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [subTab, setSubTab] = useState<SteamSubTab>(0);
  const [snapshot, setSnapshot] = useState<SteamLibrarySnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [sortBy, setSortBy] = useState<SteamSortKey>(readStoredSortKey);
  const [sortDir, setSortDir] = useState<SortDirection>(() => readStoredSortDir(readStoredSortKey()));
  const [page, setPage] = useState(1);
  const [selectedGame, setSelectedGame] = useState<SteamLibraryGame | null>(null);
  const [creatingAppId, setCreatingAppId] = useState<number | null>(null);
  const gridTopRef = useRef<HTMLDivElement | null>(null);

  // Keep callback refs stable so inline callbacks from App don't re-trigger
  // library fetches or bust SteamGameCard memoization.
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;
  const onOpenDownloadsRef = useRef(onOpenDownloads);
  onOpenDownloadsRef.current = onOpenDownloads;
  const onOpenLaunchersRef = useRef(onOpenLaunchers);
  onOpenLaunchersRef.current = onOpenLaunchers;
  const onRefreshStateRef = useRef(onRefreshState);
  onRefreshStateRef.current = onRefreshState;

  const loadLibrary = useCallback(async (forceRefresh = false) => {
    setLoading(true);
    try {
      const res = await invokeOrFallback<SteamLibrarySnapshot>(
        "steam_get_library",
        { forceRefresh },
        () => ({
          steamAvailable: system.tools.steam,
          isFlatpak: false,
          mooncellarLinked: false,
          games: [],
        }),
      );
      setSnapshot(res);
    } catch (err) {
      onNotifyRef.current(t("common.error"), String(err));
    } finally {
      setLoading(false);
    }
  }, [system.tools.steam, t]);

  useEffect(() => {
    void loadLibrary();
  }, [loadLibrary]);

  // Refresh Steam library automatically whenever an active Steam download finishes.
  const activeSteamIds = useMemo(
    () =>
      downloads
        .filter((d) => d.kind === "steam" && isActiveDownload(d))
        .map((d) => d.gameSlug)
        .sort()
        .join(","),
    [downloads],
  );
  useEffect(() => {
    if (snapshot !== null) {
      void loadLibrary();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeSteamIds]);

  const activeDownloadByApp = useMemo(() => {
    const map = new Map<number, DownloadTask>();
    for (const d of downloads) {
      if (d.kind !== "steam" || !isActiveDownload(d)) continue;
      const appId = Number(d.gameSlug || d.gameId);
      if (Number.isFinite(appId) && appId > 0) {
        map.set(appId, d);
      }
    }
    return map;
  }, [downloads]);

  const steamLaunchersByApp = useMemo(() => {
    const map = new Map<number, Launcher>();
    for (const l of launchers) {
      if (l.info.type !== "steam") continue;
      const appId = Number(l.info.id);
      if (Number.isFinite(appId) && appId > 0) {
        map.set(appId, l);
      }
    }
    return map;
  }, [launchers]);

  const allGames = snapshot?.games ?? [];
  const installedGames = useMemo(
    () => allGames.filter((g) => g.installed || activeDownloadByApp.has(g.appId)),
    [allGames, activeDownloadByApp],
  );

  const sortOptions = useMemo<SelectOption[]>(
    () => [
      { value: "default", label: t("steam.sortDefault") },
      { value: "name", label: t("steam.sortName") },
      { value: "lastPlayed", label: t("steam.sortLastPlayed") },
      { value: "playtime", label: t("steam.sortPlaytime") },
      { value: "size", label: t("steam.sortSize") },
      { value: "rating", label: t("steam.sortRating") },
      { value: "releaseYear", label: t("steam.sortReleaseYear") },
      { value: "achievements", label: t("steam.sortAchievements") },
    ],
    [t],
  );

  const handleSortChange = useCallback((nextValue: string) => {
    if (!VALID_SORT_KEYS.has(nextValue as SteamSortKey)) return;
    const nextKey = nextValue as SteamSortKey;
    const nextDir = DEFAULT_SORT_DIR[nextKey];
    setSortBy(nextKey);
    setSortDir(nextDir);
    try {
      window.localStorage.setItem(SORT_KEY_STORAGE, nextKey);
      window.localStorage.setItem(SORT_DIR_STORAGE, nextDir);
    } catch {
      // ignore storage errors
    }
  }, []);

  const toggleSortDir = useCallback(() => {
    setSortDir((prev) => {
      const next: SortDirection = prev === "asc" ? "desc" : "asc";
      try {
        window.localStorage.setItem(SORT_DIR_STORAGE, next);
      } catch {
        // ignore storage errors
      }
      return next;
    });
  }, []);

  const visibleGames = useMemo(() => {
    const base = subTab === 0 ? installedGames : allGames;
    const needle = deferredQuery.trim().toLowerCase();
    const filtered = needle
      ? base.filter(
          (g) =>
            g.name.toLowerCase().includes(needle) ||
            String(g.appId).includes(needle) ||
            g.genres.some((genre) => genre.toLowerCase().includes(needle)),
        )
      : base;
    if (sortBy === "default") return filtered;
    return [...filtered].sort((a, b) => compareSteamGames(a, b, sortBy, sortDir));
  }, [allGames, installedGames, deferredQuery, subTab, sortBy, sortDir]);

  useEffect(() => {
    setPage(1);
  }, [subTab, deferredQuery, sortBy, sortDir]);

  const totalPages = Math.max(1, Math.ceil(visibleGames.length / PAGE_SIZE));
  const currentPage = Math.min(page, totalPages);
  const pagedGames = useMemo(() => {
    const start = (currentPage - 1) * PAGE_SIZE;
    return visibleGames.slice(start, start + PAGE_SIZE);
  }, [visibleGames, currentPage]);

  const goToPage = useCallback((nextPage: number) => {
    setPage(nextPage);
    gridTopRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
  }, []);

  // Keep selectedGame synchronized with refreshed snapshot.
  const currentModalGame = useMemo(() => {
    if (!selectedGame) return null;
    return allGames.find((g) => g.appId === selectedGame.appId) ?? selectedGame;
  }, [allGames, selectedGame]);

  const handleOpenDownloads = useCallback(() => {
    onOpenDownloadsRef.current();
  }, []);

  const handleOpenLaunchers = useCallback(() => {
    onOpenLaunchersRef.current();
  }, []);

  const handleInstall = useCallback(async (game: SteamLibraryGame) => {
    try {
      await invokeOrFallback("steam_install_game", { appId: game.appId }, () => {});
      onNotifyRef.current("Steam", t("steam.installOpened", { name: game.name }));
    } catch (err) {
      onNotifyRef.current(t("common.error"), String(err));
    }
  }, [t]);

  const handleUninstall = useCallback(async (game: SteamLibraryGame) => {
    try {
      await invokeOrFallback("steam_uninstall_game", { appId: game.appId }, () => {});
      onNotifyRef.current("Steam", t("steam.uninstallOpened", { name: game.name }));
    } catch (err) {
      onNotifyRef.current(t("common.error"), String(err));
    }
  }, [t]);

  const handleValidate = useCallback(async (game: SteamLibraryGame) => {
    try {
      await invokeOrFallback("steam_validate_game", { appId: game.appId }, () => {});
      onNotifyRef.current("Steam", t("steam.validateOpened", { name: game.name }));
    } catch (err) {
      onNotifyRef.current(t("common.error"), String(err));
    }
  }, [t]);

  const handleCreateLauncher = useCallback(async (game: SteamLibraryGame) => {
    setCreatingAppId(game.appId);
    try {
      const created = await invokeOrFallback<string>(
        "steam_create_launcher",
        {
          appId: game.appId,
          name: game.name,
          mooncellarId: game.mooncellarId ?? null,
          mooncellarSlug: game.mooncellarSlug ?? null,
          mooncellarName: game.mooncellarName ?? null,
          playtimeMinutes: game.playtimeMinutes > 0 ? game.playtimeMinutes : null,
        },
        () => game.name,
      );
      onRefreshStateRef.current();
      onNotifyRef.current("Steam", t("steam.launcherCreated", { name: created }));
    } catch (err) {
      onNotifyRef.current(t("common.error"), String(err));
    } finally {
      setCreatingAppId(null);
    }
  }, [t]);

  const openOnMoonCellar = (slug: string) => {
    const base = (mooncellarWebUrl || "https://mooncellar.space").replace(/\/+$/, "");
    const url = `${base}/games/${slug}`;
    void invokeOrFallback("open_external_url", { url }, () => {
      window.open(url, "_blank", "noopener,noreferrer");
    });
  };

  const openFolder = (dir: string) => {
    void invokeOrFallback("open_folder_path", { path: dir }, () => {});
  };

  const openSteamDownloads = () => {
    void invokeOrFallback("steam_open_downloads", undefined, () => {});
  };

  const openSteamClient = () => {
    void invokeOrFallback("steam_open_client", undefined, () => {});
  };

  const modalDownload = currentModalGame
    ? activeDownloadByApp.get(currentModalGame.appId) ?? null
    : null;
  const modalLauncher = currentModalGame
    ? steamLaunchersByApp.get(currentModalGame.appId) ?? null
    : null;

  return (
    <>
      <Box>
        <div ref={gridTopRef} style={{ scrollMarginTop: "16px" }} />
        <div className="mc-row mc-row--between" style={{ gap: "12px", flexWrap: "wrap" }}>
          <SubTabs
            items={[
              t("steam.tabInstalled", { count: installedGames.length }),
              t("steam.tabAll", { count: allGames.length }),
            ]}
            current={subTab}
            onChange={(idx) => setSubTab(idx as SteamSubTab)}
          />
          <div className="mc-row" style={{ gap: "8px" }}>
            {snapshot?.mooncellarLinked ? (
              <StatusBadge tone="accent">{t("steam.linkedViaMooncellar")}</StatusBadge>
            ) : (
              <StatusBadge tone="neutral">{t("steam.localOnlyBadge")}</StatusBadge>
            )}
            {activeDownloadByApp.size > 0 && (
              <StatusBadge tone="accent">
                {t("steam.activeDownloadsCount", { count: activeDownloadByApp.size })}
              </StatusBadge>
            )}
          </div>
        </div>

            <div className="mch-steam-toolbar">
              <div className="mch-steam-toolbar__search">
                <Input
                  value={query}
                  onChange={setQuery}
                  placeholder={t("steam.searchGamesPlaceholder")}
                />
              </div>
              <div className="mch-steam-toolbar__sort">
                <Select
                  value={sortBy}
                  options={sortOptions}
                  isWithSearch={false}
                  onChange={handleSortChange}
                />
                {sortBy !== "default" && (
                  <Button
                    kind="ghost"
                    onClick={toggleSortDir}
                    title={sortDir === "asc" ? t("steam.sortAsc") : t("steam.sortDesc")}
                  >
                    {sortDir === "asc" ? "↑" : "↓"}
                  </Button>
                )}
              </div>
              <div className="mc-row" style={{ gap: "8px" }}>
                <Button kind="ghost" onClick={() => void loadLibrary(true)} disabled={loading}>
                  {t("steam.refresh")}
                </Button>
                <Button kind="ghost" onClick={openSteamClient}>
                  {t("steam.openSteam")}
                </Button>
              </div>
            </div>

            {!snapshot?.mooncellarLinked && subTab === 1 && (
              <p className="mc-caption" style={{ marginTop: "10px" }}>
                {t("steam.linkHint")}
              </p>
            )}

            {loading && !snapshot ? (
              <div style={{ marginTop: "20px" }}>
                <LoadingState label={t("common.loading")} />
              </div>
            ) : visibleGames.length === 0 ? (
              <p className="mc-caption" style={{ marginTop: "18px" }}>
                {subTab === 0 ? t("steam.emptyInstalled") : t("steam.emptyAll")}
              </p>
            ) : (
              <>
                <div className="mch-mc-grid" style={{ marginTop: "16px" }}>
                  {pagedGames.map((game) => (
                    <SteamGameCard
                      key={game.appId}
                      game={game}
                      dl={activeDownloadByApp.get(game.appId)}
                      hasLauncher={steamLaunchersByApp.has(game.appId)}
                      isCreating={creatingAppId === game.appId}
                      onSelect={setSelectedGame}
                      onOpenDownloads={handleOpenDownloads}
                      onOpenLaunchers={handleOpenLaunchers}
                      onCreateLauncher={handleCreateLauncher}
                      onInstall={handleInstall}
                    />
                  ))}
                </div>

                {totalPages > 1 && (
                  <div className="mc-row mc-row--between" style={{ marginTop: "16px" }}>
                    <span className="mc-caption">
                      {t("steam.pageOf", {
                        page: currentPage,
                        pages: totalPages,
                        total: visibleGames.length,
                      })}
                    </span>
                    <div className="mc-row" style={{ gap: "8px" }}>
                      <Button
                        kind="ghost"
                        disabled={currentPage <= 1}
                        onClick={() => goToPage(Math.max(1, currentPage - 1))}
                      >
                        {t("steam.prevPage")}
                      </Button>
                      <Button
                        kind="ghost"
                        disabled={currentPage >= totalPages}
                        onClick={() => goToPage(Math.min(totalPages, currentPage + 1))}
                      >
                        {t("steam.nextPage")}
                      </Button>
                    </div>
                  </div>
                )}
              </>
            )}
      </Box>

      {/* Steam Game Detail Modal */}
      <Modal
        open={Boolean(currentModalGame)}
        onClose={() => setSelectedGame(null)}
        title={currentModalGame?.name ?? ""}
        size="wide"
        footer={
          currentModalGame && (
            <div className="mch-steam-modal__footer">
              <div className="mch-steam-modal__footer-main">
                {modalDownload ? (
                  <Button kind="ghost" onClick={openSteamDownloads}>
                    {t("steam.openSteamDownloads")}
                  </Button>
                ) : currentModalGame.installed ? (
                  <>
                    {modalLauncher ? (
                      <Button kind="accent" onClick={onOpenLaunchers}>
                        {t("steam.openInLaunchersBtn")}
                      </Button>
                    ) : (
                      <Button
                        kind="accent"
                        disabled={creatingAppId === currentModalGame.appId}
                        onClick={() => void handleCreateLauncher(currentModalGame)}
                      >
                        {t("steam.createLauncherBtn")}
                      </Button>
                    )}
                    <Button kind="ghost" onClick={() => void handleValidate(currentModalGame)}>
                      {t("steam.verifyBtn")}
                    </Button>
                    {currentModalGame.installPath && (
                      <Button
                        kind="ghost"
                        onClick={() => openFolder(currentModalGame.installPath!)}
                      >
                        {t("steam.openFolderBtn")}
                      </Button>
                    )}
                  </>
                ) : (
                  <Button kind="accent" onClick={() => void handleInstall(currentModalGame)}>
                    ↓ {t("steam.downloadBtn")}
                  </Button>
                )}
              </div>

              {currentModalGame.installed && !modalDownload && (
                <Button kind="danger" onClick={() => void handleUninstall(currentModalGame)}>
                  {t("steam.deleteBtn")}
                </Button>
              )}
            </div>
          )
        }
      >
        {currentModalGame && (
          <div className="mch-steam-modal">
            <div className="mch-steam-modal__hero">
              <div className="mch-steam-modal__poster">
                {currentModalGame.cover ? (
                  <img src={currentModalGame.cover} alt={currentModalGame.name} />
                ) : (
                  <span className="mc-caption">{currentModalGame.name}</span>
                )}
              </div>
              <div className="mch-steam-modal__head">
                <div className="mc-row" style={{ gap: "6px", flexWrap: "wrap" }}>
                  {modalDownload ? (
                    <StatusBadge tone="accent">
                      {modalDownload.status === "extracting"
                        ? `${t("steam.statusPatching")} · ${Math.round(modalDownload.progress * 100)}%`
                        : `${t("steam.statusDownloading")} · ${Math.round(modalDownload.progress * 100)}%`}
                    </StatusBadge>
                  ) : currentModalGame.installed ? (
                    <StatusBadge tone="positive">{t("steam.statusInstalled")}</StatusBadge>
                  ) : (
                    <StatusBadge tone="neutral">{t("steam.statusNotInstalled")}</StatusBadge>
                  )}
                  <StatusBadge tone="neutral">
                    {currentModalGame.isProton ? t("steam.protonLabel") : t("steam.nativeLabel")}
                  </StatusBadge>
                  {currentModalGame.rating != null && (
                    <StatusBadge tone="accent">
                      MoonCellar ★ {currentModalGame.rating.toFixed(1)}
                    </StatusBadge>
                  )}
                </div>

                <div className="mc-caption" style={{ marginTop: "6px" }}>
                  {[
                    currentModalGame.releaseYear ? String(currentModalGame.releaseYear) : null,
                    currentModalGame.genres.length > 0
                      ? currentModalGame.genres.slice(0, 4).join(", ")
                      : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </div>

                <p className="mch-steam-modal__summary">
                  {currentModalGame.summary || t("steam.noSummary")}
                </p>
              </div>
            </div>

            {modalDownload && (
              <div className="mch-steam-modal__dl">
                <div className="mc-row mc-row--between">
                  <strong>{t("steam.downloadInProgress")}</strong>
                  <span className="mc-caption">
                    {(modalDownload.progress * 100).toFixed(1)}%
                    {modalDownload.etaSecs != null && modalDownload.etaSecs > 0
                      ? ` · ETA ${formatEta(modalDownload.etaSecs)}`
                      : ""}
                  </span>
                </div>
                <ProgressBar fraction={modalDownload.progress} />
                <div className="mc-row mc-row--between">
                  <span className="mc-caption">
                    {modalDownload.totalBytes > 0
                      ? `${formatBytes(modalDownload.downloadedBytes)} / ${formatBytes(modalDownload.totalBytes)}`
                      : formatBytes(modalDownload.downloadedBytes)}
                    {modalDownload.speedBps > 0
                      ? ` · ${formatSpeed(modalDownload.speedBps)}`
                      : ""}
                  </span>
                  <div className="mc-row" style={{ gap: "6px" }}>
                    <Button kind="ghost" onClick={onOpenDownloads}>
                      {t("steam.viewInDownloads")}
                    </Button>
                    <Button kind="ghost" onClick={openSteamDownloads}>
                      {t("steam.openSteamDownloads")}
                    </Button>
                  </div>
                </div>
                {modalDownload.installDir && (
                  <div className="mch-list-row__sub">{modalDownload.installDir}</div>
                )}
              </div>
            )}

            <div className="mch-steam-modal__stats">
              <div className="mch-steam-stat">
                <span className="mch-steam-stat__label">{t("steam.statAchievements")}</span>
                <span className="mch-steam-stat__val">
                  {currentModalGame.totalAchievements != null &&
                  currentModalGame.totalAchievements > 0
                    ? `${currentModalGame.unlockedAchievements ?? 0} / ${currentModalGame.totalAchievements}`
                    : "—"}
                </span>
                <span className="mc-caption">
                  {currentModalGame.mooncellarId ? t("steam.syncedViaMooncellar") : "Steam"}
                </span>
              </div>
              <div className="mch-steam-stat">
                <span className="mch-steam-stat__label">
                  {modalDownload ? t("steam.statDownloadSize") : t("steam.statDiskSize")}
                </span>
                <span className="mch-steam-stat__val">
                  {modalDownload && modalDownload.totalBytes > 0
                    ? formatBytes(modalDownload.totalBytes)
                    : currentModalGame.sizeOnDisk > 0
                      ? formatBytes(currentModalGame.sizeOnDisk)
                      : "—"}
                </span>
                {currentModalGame.installPath && (
                  <span className="mc-caption mch-steam-stat__path" title={currentModalGame.installPath}>
                    {currentModalGame.installPath}
                  </span>
                )}
              </div>
              <div className="mch-steam-stat">
                <span className="mch-steam-stat__label">{t("steam.statAppId")}</span>
                <span className="mch-steam-stat__val">{currentModalGame.appId}</span>
                {currentModalGame.mooncellarSlug && (
                  <span className="mc-caption">{currentModalGame.mooncellarSlug}</span>
                )}
              </div>
            </div>

            {currentModalGame.mooncellarId && (
              <div className="mch-steam-autolink">
                <span>
                  ✓{" "}
                  {t("steam.autoLinkReady", {
                    name: currentModalGame.mooncellarName || currentModalGame.name,
                  })}
                </span>
                {currentModalGame.mooncellarSlug && (
                  <Button
                    kind="ghost"
                    onClick={() => openOnMoonCellar(currentModalGame.mooncellarSlug!)}
                  >
                    {t("steam.openOnMooncellar")} ↗
                  </Button>
                )}
              </div>
            )}
          </div>
        )}
      </Modal>
    </>
  );
}
