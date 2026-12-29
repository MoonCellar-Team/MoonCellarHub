import { useCallback, useEffect, useMemo, useState } from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../lib/downloads";
import {
  defaultEmulatorExecutable,
  emulatorExecPlaceholderArgs,
  emulatorRomPlaceholder,
  inferLauncherType,
  isEmulatorType,
  LAUNCHER_TYPE_OPTIONS,
} from "../lib/emulators";
import { useI18n } from "../lib/i18n";
import { formatPlatformShort } from "../lib/platforms";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  ProgressBar,
  SectionTitle,
  Segmented,
  Select,
  StatusBadge,
} from "../mooncellar-ui";
import type {
  ArtworkSyncResult,
  DownloadTask,
  F95SearchItem,
  F95ThreadBuilds,
  Launcher,
  MatchedRelease,
  MoonCellarConfig,
  MoonCellarGame,
  MoonCellarPlaythrough,
  MoonCellarSearchResult,
  MoonCellarUserLibrary,
  MoonCellarUserRating,
  RpdlTorrent,
} from "../types";

type CatalogTab = "all" | "playing" | "wishlist" | "backlog";

const PAGE_SIZE = 24;

const STATUS_PRIORITY: Record<string, number> = {
  playing: 1,
  mastered: 2,
  completed: 3,
  played: 4,
  backlog: 5,
  wishlist: 6,
  dropped: 7,
};

function primaryStatusKey(entries: MoonCellarPlaythrough[] | undefined): string | null {
  if (!entries || entries.length === 0) return null;
  let best: string | null = null;
  let bestRank = 99;
  for (const entry of entries) {
    const key = entry.isMastered ? "mastered" : entry.category;
    const rank = STATUS_PRIORITY[key] ?? 50;
    if (rank < bestRank) {
      bestRank = rank;
      best = key;
    }
  }
  return best;
}

export function MoonCellarPage({
  config,
  downloads,
  defaultLauncherExecutables,
  busy,
  onOpenSettings,
  onOpenDownloads,
  onCancelDownload,
  onRescanDownload,
  onCreateInEditor,
  onSaveLauncher,
  onReload,
  onNotify,
}: {
  config: MoonCellarConfig;
  downloads: DownloadTask[];
  defaultLauncherExecutables: Record<string, string>;
  busy: boolean;
  onOpenSettings: () => void;
  onOpenDownloads: () => void;
  onCancelDownload: (id: string) => Promise<void>;
  onRescanDownload: (id: string) => Promise<DownloadTask | null>;
  onCreateInEditor: (game: MoonCellarGame) => void;
  onSaveLauncher: (launcher: Launcher) => Promise<void>;
  onReload: () => Promise<void>;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [activeTab, setActiveTab] = useState<CatalogTab>("all");
  const [query, setQuery] = useState("");
  const [page, setPage] = useState(1);
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<MoonCellarGame[]>([]);
  const [total, setTotal] = useState(0);
  const [categoryGames, setCategoryGames] = useState<MoonCellarGame[]>([]);

  const [library, setLibrary] = useState<MoonCellarUserLibrary>({
    playthroughs: [],
    ratings: [],
  });
  const [libraryLoading, setLibraryLoading] = useState(false);

  const [selected, setSelected] = useState<MoonCellarGame | null>(null);
  const [releases, setReleases] = useState<MatchedRelease[]>([]);
  const [matchingLoading, setMatchingLoading] = useState(false);

  const [releaseTab, setReleaseTab] = useState(0); // 0 = JSON sources, 1 = F95Zone, 2 = RPDL
  const [f95Loading, setF95Loading] = useState(false);
  const [f95Results, setF95Results] = useState<F95SearchItem[]>([]);
  const [f95Searched, setF95Searched] = useState(false);
  const [f95BuildsLoading, setF95BuildsLoading] = useState<number | null>(null);
  const [f95BuildsByThread, setF95BuildsByThread] = useState<Record<number, F95ThreadBuilds>>({});
  const [rpdlLoading, setRpdlLoading] = useState(false);
  const [rpdlResults, setRpdlResults] = useState<RpdlTorrent[]>([]);
  const [rpdlSearched, setRpdlSearched] = useState(false);

  useEffect(() => {
    setReleaseTab(0);
    setF95Results([]);
    setF95Searched(false);
    setF95BuildsByThread({});
    setRpdlResults([]);
    setRpdlSearched(false);
  }, [selected?.id]);

  const [startingDownload, setStartingDownload] = useState(false);
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [selectedExec, setSelectedExec] = useState("");
  const [launcherType, setLauncherType] = useState("umu");
  const [emulatorExec, setEmulatorExec] = useState("");
  const [retroCore, setRetroCore] = useState("");
  const [detectedEmulators, setDetectedEmulators] = useState<Record<string, string>>({});
  const [customInstallDir, setCustomInstallDir] = useState("");
  const [creatingLauncher, setCreatingLauncher] = useState(false);

  useEffect(() => {
    void invokeOrFallback<Record<string, string>>(
      "detect_emulators",
      {},
      () => ({}),
    ).then(setDetectedEmulators);
  }, []);

  const isSignedIn = Boolean(config.account?.id);

  const statusLabel = useCallback(
    (key: string): string => {
      switch (key) {
        case "playing":
          return t("mc.statusPlaying");
        case "wishlist":
          return t("mc.statusWishlist");
        case "backlog":
          return t("mc.statusBacklog");
        case "completed":
          return t("mc.statusCompleted");
        case "played":
          return t("mc.statusPlayed");
        case "dropped":
          return t("mc.statusDropped");
        case "mastered":
          return t("mc.statusMastered");
        default:
          return key;
      }
    },
    [t],
  );

  const playthroughsByGame = useMemo(() => {
    const map = new Map<string, MoonCellarPlaythrough[]>();
    for (const pt of library.playthroughs) {
      const list = map.get(pt.gameId);
      if (list) list.push(pt);
      else map.set(pt.gameId, [pt]);
    }
    return map;
  }, [library.playthroughs]);

  const ratingByGame = useMemo(() => {
    const map = new Map<string, MoonCellarUserRating>();
    for (const r of library.ratings) {
      map.set(r.gameId, r);
    }
    return map;
  }, [library.ratings]);

  const categoryGameIds = useMemo(() => {
    const buckets: Record<"playing" | "wishlist" | "backlog", string[]> = {
      playing: [],
      wishlist: [],
      backlog: [],
    };
    const seen = {
      playing: new Set<string>(),
      wishlist: new Set<string>(),
      backlog: new Set<string>(),
    };
    const sorted = [...library.playthroughs].sort((a, b) =>
      (b.updatedAt ?? "").localeCompare(a.updatedAt ?? ""),
    );
    for (const pt of sorted) {
      if (
        pt.category === "playing" ||
        pt.category === "wishlist" ||
        pt.category === "backlog"
      ) {
        if (!seen[pt.category].has(pt.gameId)) {
          seen[pt.category].add(pt.gameId);
          buckets[pt.category].push(pt.gameId);
        }
      }
    }
    return buckets;
  }, [library.playthroughs]);

  const loadLibrary = useCallback(async () => {
    if (!config.account?.id) {
      setLibrary({ playthroughs: [], ratings: [] });
      return;
    }
    setLibraryLoading(true);
    try {
      const lib = await invokeOrFallback<MoonCellarUserLibrary>(
        "mooncellar_get_user_library",
        undefined,
        () => ({ playthroughs: [], ratings: [] }),
      );
      setLibrary(lib);
    } catch (err) {
      onNotify("MoonCellar", String(err));
    } finally {
      setLibraryLoading(false);
    }
  }, [config.account?.id, onNotify]);

  useEffect(() => {
    void loadLibrary();
  }, [loadLibrary]);

  const currentTask = useMemo(() => {
    if (!selected) return null;
    if (activeTaskId) {
      const exact = downloads.find((d) => d.id === activeTaskId);
      if (exact) return exact;
    }
    return downloads.find((d) => d.gameSlug === selected.slug) ?? null;
  }, [activeTaskId, downloads, selected]);

  useEffect(() => {
    if (
      currentTask &&
      currentTask.executables.length > 0 &&
      !selectedExec
    ) {
      const first = currentTask.executables[0];
      setSelectedExec(first);
      const inferred = inferLauncherType(first, `${currentTask.releaseTitle} ${currentTask.installDir}`);
      setLauncherType(inferred);
      setEmulatorExec(
        defaultEmulatorExecutable(inferred, detectedEmulators, defaultLauncherExecutables),
      );
    }
  }, [currentTask, selectedExec, detectedEmulators, defaultLauncherExecutables]);

  const searchAll = useCallback(
    async (nextQuery: string, nextPage: number) => {
      setLoading(true);
      try {
        const res = await invokeOrFallback<MoonCellarSearchResult>(
          "mooncellar_search_games",
          { query: nextQuery.trim(), page: nextPage, take: PAGE_SIZE },
          () => ({ results: [], total: 0 }),
        );
        setResults(res.results);
        setTotal(res.total);
        setPage(nextPage);
      } catch (err) {
        onNotify("MoonCellar", String(err));
      } finally {
        setLoading(false);
      }
    },
    [onNotify],
  );

  const loadCategoryTab = useCallback(
    async (tab: "playing" | "wishlist" | "backlog", nextQuery: string) => {
      const ids = categoryGameIds[tab];
      if (!isSignedIn || ids.length === 0) {
        setCategoryGames([]);
        setTotal(0);
        setPage(1);
        return;
      }
      setLoading(true);
      try {
        const games = await invokeOrFallback<MoonCellarGame[]>(
          "mooncellar_get_games_by_ids",
          { ids, search: nextQuery.trim() || null },
          () => [],
        );
        const order = new Map(ids.map((id, idx) => [id, idx]));
        const sorted = [...games].sort(
          (a, b) => (order.get(a.id) ?? 99999) - (order.get(b.id) ?? 99999),
        );
        setCategoryGames(sorted);
        setTotal(sorted.length);
        setPage(1);
      } catch (err) {
        onNotify("MoonCellar", String(err));
      } finally {
        setLoading(false);
      }
    },
    [categoryGameIds, isSignedIn, onNotify],
  );

  const runSearch = (nextQuery: string, nextPage = 1, tab: CatalogTab = activeTab) => {
    if (tab === "all") {
      void searchAll(nextQuery, nextPage);
    } else {
      void loadCategoryTab(tab, nextQuery);
    }
  };

  useEffect(() => {
    if (activeTab === "all") {
      void searchAll(query, 1);
    } else {
      void loadCategoryTab(activeTab, query);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab, categoryGameIds]);

  const visibleGames = useMemo(() => {
    if (activeTab === "all") return results;
    const start = (page - 1) * PAGE_SIZE;
    return categoryGames.slice(start, start + PAGE_SIZE);
  }, [activeTab, categoryGames, page, results]);

  const openGame = async (game: MoonCellarGame) => {
    setSelected(game);
    setActiveTaskId(null);
    setSelectedExec("");
    setCustomInstallDir("");
    setMatchingLoading(true);
    try {
      const matched = await invokeOrFallback<MatchedRelease[]>(
        "mooncellar_match_releases",
        { game },
        () => [],
      );
      setReleases(matched);
    } catch (err) {
      onNotify("MoonCellar", String(err));
      setReleases([]);
    } finally {
      setMatchingLoading(false);
    }
  };

  const startDownload = async (
    uri: string,
    releaseTitle: string,
    hint?: string,
    headers?: Record<string, string>,
  ) => {
    if (!selected) return;
    setStartingDownload(true);
    try {
      const task = await invokeOrFallback<DownloadTask>(
        "mooncellar_start_download",
        {
          gameId: selected.id,
          gameSlug: selected.slug,
          gameName: selected.name,
          gameCover: selected.cover ?? null,
          releaseTitle,
          uri,
          destDir: customInstallDir.trim() || null,
          executableHint: hint ?? null,
          headers: headers ?? null,
        },
        () => ({
          id: "mock",
          gameSlug: selected.slug,
          gameName: selected.name,
          releaseTitle,
          uri,
          kind: "http",
          status: "downloading",
          installDir: "",
          executables: [],
          progress: 0,
          downloadedBytes: 0,
          totalBytes: 0,
          speedBps: 0,
          startedAt: Date.now() / 1000,
        }),
      );
      setActiveTaskId(task.id);
      onNotify(
        "MoonCellar",
        task.status === "handedOff"
          ? t("mc.downloadHandedOff")
          : t("downloads.started", { name: selected.name }),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setStartingDownload(false);
    }
  };

  const searchF95ForSelected = async (refresh = false) => {
    if (!selected) return;
    setF95Loading(true);
    try {
      const items = await invokeOrFallback<F95SearchItem[]>(
        "f95_search",
        { query: selected.name, refresh },
        () => [],
      );
      setF95Results(items);
      setF95Searched(true);
    } catch (err) {
      onNotify(t("f95.tab"), String(err));
    } finally {
      setF95Loading(false);
    }
  };

  const loadF95ThreadBuilds = async (threadId: number) => {
    setF95BuildsLoading(threadId);
    try {
      const builds = await invokeOrFallback<F95ThreadBuilds | null>(
        "f95_thread_builds",
        { threadUrlOrId: String(threadId) },
        () => null,
      );
      if (builds) {
        setF95BuildsByThread((prev) => ({ ...prev, [threadId]: builds }));
      }
    } catch (err) {
      onNotify(t("f95.tab"), String(err));
    } finally {
      setF95BuildsLoading(null);
    }
  };

  const startF95Download = async (
    mirrorUrl: string,
    releaseTitle: string,
    archivePassword?: string | null,
  ) => {
    if (!selected) return;
    setStartingDownload(true);
    try {
      const task = await invokeOrFallback<DownloadTask | null>(
        "f95_start_download",
        {
          gameId: selected.id,
          gameSlug: selected.slug,
          gameName: selected.name,
          gameCover: selected.cover ?? null,
          releaseTitle,
          mirrorUrl,
          archivePassword: archivePassword ?? null,
          destDir: customInstallDir.trim() || null,
        },
        () => null,
      );
      if (task) {
        setActiveTaskId(task.id);
        onNotify(t("f95.tab"), t("downloads.started", { name: selected.name }));
      }
    } catch (err) {
      onNotify(t("f95.tab"), String(err));
    } finally {
      setStartingDownload(false);
    }
  };

  const searchRpdlForSelected = async (refresh = false) => {
    if (!selected) return;
    setRpdlLoading(true);
    try {
      const items = await invokeOrFallback<RpdlTorrent[]>(
        "rpdl_search",
        { query: selected.name, refresh },
        () => [],
      );
      setRpdlResults(items);
      setRpdlSearched(true);
    } catch (err) {
      onNotify(t("rpdl.tab"), String(err));
    } finally {
      setRpdlLoading(false);
    }
  };

  const startRpdlDownload = async (torrent: RpdlTorrent) => {
    if (!selected) return;
    setStartingDownload(true);
    try {
      const task = await invokeOrFallback<DownloadTask | null>(
        "rpdl_start_download",
        {
          gameId: selected.id,
          gameSlug: selected.slug,
          gameName: selected.name,
          gameCover: selected.cover ?? null,
          releaseTitle: torrent.title,
          torrentId: torrent.id,
          destDir: customInstallDir.trim() || null,
        },
        () => null,
      );
      if (task) {
        setActiveTaskId(task.id);
        onNotify(
          t("rpdl.tab"),
          task.status === "handedOff"
            ? t("mc.downloadHandedOff")
            : t("downloads.started", { name: selected.name }),
        );
      }
    } catch (err) {
      onNotify(t("rpdl.tab"), String(err));
    } finally {
      setStartingDownload(false);
    }
  };

  const openExternal = async (url: string) => {
    await invokeOrFallback("open_external_url", { url }, () => null);
  };

  const rescanCurrentTask = async () => {
    if (!currentTask) return;
    const updated = await onRescanDownload(currentTask.id);
    if (updated && updated.executables.length > 0) {
      setSelectedExec(updated.executables[0]);
      const inferred = inferLauncherType(
        updated.executables[0],
        `${updated.releaseTitle} ${updated.installDir}`,
      );
      setLauncherType(inferred);
      setEmulatorExec(
        defaultEmulatorExecutable(inferred, detectedEmulators, defaultLauncherExecutables),
      );
    }
  };

  const finalizeLauncher = async () => {
    if (!selected) return;
    setCreatingLauncher(true);
    try {
      const emu = isEmulatorType(launcherType);
      const targetFile = selectedExec.trim() || undefined;
      const emuBin =
        emulatorExec.trim() ||
        defaultEmulatorExecutable(launcherType, detectedEmulators, defaultLauncherExecutables) ||
        undefined;
      const defaultRunner =
        launcherType === "wine" || launcherType === "proton" || launcherType === "umu"
          ? defaultLauncherExecutables[launcherType]?.trim() || undefined
          : undefined;
      const launcher: Launcher = {
        name: selected.name,
        info: {
          type: launcherType,
          exec: emu ? undefined : targetFile,
          runner: defaultRunner,
          workingDir: emu ? undefined : currentTask?.installDir || undefined,
          executable: emu ? emuBin : undefined,
          rom: emu ? targetFile : undefined,
          core: launcherType === "retroarch" ? retroCore.trim() || undefined : undefined,
          category: "Games",
          mooncellarId: selected.id,
          mooncellarSlug: selected.slug,
          mooncellarName: selected.name,
          mooncellarPrivate: false,
        },
        settings: [],
      };
      await onSaveLauncher(launcher);
      try {
        const syncRes = await invokeOrFallback<ArtworkSyncResult>(
          "mooncellar_sync_artwork",
          {
            launcherName: selected.name,
            gameInput: selected.slug,
            existingSgdbId: null,
            overwrite: true,
            fallbackSgdb: true,
          },
          () => ({ fromMooncellar: [], fromSgdb: [] }),
        );
        if (syncRes.sgdbId) {
          await onSaveLauncher({
            ...launcher,
            info: { ...launcher.info, sgdbId: syncRes.sgdbId },
          });
        }
      } catch {
        // Artwork sync failure should not fail launcher creation.
      }
      await onReload();
      onNotify("MoonCellar", t("mc.launcherCreated", { name: selected.name }));
      setSelected(null);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setCreatingLauncher(false);
    }
  };

  const openGameOnWeb = (slug: string) => {
    const base = (config.webBaseUrl || "https://mooncellar.space").replace(/\/+$/, "");
    void invokeOrFallback("open_external_url", { url: `${base}/games/${slug}` }, () => {
      window.open(`${base}/games/${slug}`, "_blank", "noopener,noreferrer");
    });
  };

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("mc.catalogTitle")}</SectionTitle>
            <p className="mc-caption">{t("mc.catalogCaption")}</p>
          </div>
          <div className="mc-row">
            {isSignedIn && (
              <Button
                kind="ghost"
                disabled={libraryLoading}
                onClick={() => void loadLibrary()}
              >
                {libraryLoading ? t("shell.busy") : t("mc.refreshLibrary")}
              </Button>
            )}
            <StatusBadge tone={config.sources.some((s) => s.enabled) ? "positive" : "attention"}>
              {t("mc.sourcesTitle")}: {config.sources.filter((s) => s.enabled).length}
            </StatusBadge>
            <Button kind="ghost" onClick={onOpenSettings}>
              {t("shell.settings")}
            </Button>
          </div>
        </div>

        <div className="mch-mc-tabs" role="tablist">
          {(
            [
              { key: "all", label: t("mc.tabAll"), count: null },
              {
                key: "playing",
                label: t("mc.tabPlaying"),
                count: isSignedIn ? categoryGameIds.playing.length : null,
              },
              {
                key: "wishlist",
                label: t("mc.tabWishlist"),
                count: isSignedIn ? categoryGameIds.wishlist.length : null,
              },
              {
                key: "backlog",
                label: t("mc.tabBacklog"),
                count: isSignedIn ? categoryGameIds.backlog.length : null,
              },
            ] as const
          ).map((tabItem) => (
            <button
              key={tabItem.key}
              type="button"
              role="tab"
              aria-selected={activeTab === tabItem.key}
              className={`mch-mc-tab${activeTab === tabItem.key ? " mch-mc-tab--active" : ""}`}
              onClick={() => {
                setActiveTab(tabItem.key);
                setPage(1);
              }}
            >
              <span>{tabItem.label}</span>
              {tabItem.count !== null && (
                <span className="mch-mc-tab__count">{tabItem.count}</span>
              )}
            </button>
          ))}
        </div>

        <div className="mc-row">
          <Input
            value={query}
            onChange={setQuery}
            placeholder={t("mc.searchPlaceholder")}
            onKeyDown={(e) => {
              if (e.key === "Enter") runSearch(query, 1);
            }}
          />
          <Button
            kind="accent"
            disabled={loading}
            onClick={() => runSearch(query, 1)}
          >
            {t("mc.searchAction")}
          </Button>
        </div>

        {activeTab !== "all" && !isSignedIn ? (
          <div className="mch-list-row">
            <span className="mc-caption">{t("mc.signInForLists")}</span>
            <Button kind="accent" onClick={onOpenSettings}>
              {t("shell.settings")}
            </Button>
          </div>
        ) : visibleGames.length === 0 && !loading ? (
          <p className="mc-caption">
            {activeTab === "all" ? t("mc.noGamesFound") : t("mc.emptyCategory")}
          </p>
        ) : (
          <div className="mch-mc-grid">
            {visibleGames.map((game) => {
              const pts = playthroughsByGame.get(game.id);
              const statusKey = primaryStatusKey(pts);
              const userRating = ratingByGame.get(game.id)?.rating;
              const communityRating = game.rating ?? game.averageRating;
              return (
                <div
                  key={game.id}
                  role="button"
                  tabIndex={0}
                  className="mch-mc-card"
                  onClick={() => void openGame(game)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      void openGame(game);
                    }
                  }}
                >
                  <div className="mch-mc-card__cover">
                    {game.cover ? (
                      <img src={game.cover} alt={game.name} loading="lazy" />
                    ) : (
                      <span className="mc-caption" style={{ padding: 10, textAlign: "center" }}>
                        {game.name}
                      </span>
                    )}
                    <div className="mch-mc-card__scrim" />
                    <div className="mch-mc-card__top">
                      <div>
                        {statusKey && (
                          <span className={`mch-mc-chip mch-mc-chip--${statusKey}`}>
                            {statusLabel(statusKey)}
                          </span>
                        )}
                      </div>
                      <button
                        type="button"
                        className="mch-mc-card__ext"
                        title={t("mc.openOnSiteShort")}
                        aria-label={t("mc.openOnSiteShort")}
                        onClick={(e) => {
                          e.stopPropagation();
                          openGameOnWeb(game.slug);
                        }}
                      >
                        ↗
                      </button>
                    </div>
                    {(communityRating != null || userRating != null) && (
                      <div className="mch-mc-card__bottom">
                        <div>
                          {communityRating != null && (
                            <span className="mch-mc-chip">
                              ★ {communityRating.toFixed(1)}
                            </span>
                          )}
                        </div>
                        <div>
                          {userRating != null && (
                            <span className="mch-mc-chip mch-mc-chip--user-rating">
                              ★ {userRating}
                            </span>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                  <div className="mch-mc-card__body">
                    <div
                      className="mch-list-row__title"
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                      title={game.name}
                    >
                      {game.name}
                    </div>
                    <div
                      className="mch-list-row__sub"
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {game.releaseYear && (
                        <span className="mch-mc-card__year">{game.releaseYear}</span>
                      )}
                      {game.releaseYear && game.genres && game.genres.length > 0 ? " · " : ""}
                      {game.genres && game.genres.length > 0
                        ? game.genres.slice(0, 2).join(", ")
                        : !game.releaseYear && !game.platforms?.length
                          ? game.slug
                          : ""}
                    </div>
                    {game.platforms && game.platforms.length > 0 && (
                      <div
                        className="mch-mc-platforms"
                        title={game.platforms.join(", ")}
                      >
                        {game.platforms.slice(0, 3).map((platform) => (
                          <span className="mch-mc-platform-tag" key={platform}>
                            {formatPlatformShort(platform)}
                          </span>
                        ))}
                        {game.platforms.length > 3 && (
                          <span className="mch-mc-platform-tag mch-mc-platform-tag--more">
                            +{game.platforms.length - 3}
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}

        <div className="mc-row mc-row--between">
          <span className="mc-caption">{t("mc.pageOf", { page, total })}</span>
          <div className="mc-row">
            <Button
              kind="ghost"
              disabled={loading || page <= 1}
              onClick={() => {
                if (activeTab === "all") void searchAll(query, page - 1);
                else setPage((p) => Math.max(1, p - 1));
              }}
            >
              {t("mc.prevPage")}
            </Button>
            <Button
              kind="ghost"
              disabled={loading || page * PAGE_SIZE >= total}
              onClick={() => {
                if (activeTab === "all") void searchAll(query, page + 1);
                else setPage((p) => p + 1);
              }}
            >
              {t("mc.nextPage")}
            </Button>
          </div>
        </div>
      </Box>

      <Modal
        open={Boolean(selected)}
        title={selected?.name ?? ""}
        size="wide"
        onClose={() => {
          if (!startingDownload && !creatingLauncher) setSelected(null);
        }}
        footer={
          selected && (
            <div className="mc-row mc-row--between" style={{ width: "100%" }}>
              <div className="mc-row">
                <Button kind="ghost" onClick={() => openGameOnWeb(selected.slug)}>
                  {t("mc.openOnSite")}
                </Button>
                <Button
                  kind="ghost"
                  disabled={startingDownload || busy}
                  onClick={() => {
                    const g = selected;
                    setSelected(null);
                    onCreateInEditor(g);
                  }}
                >
                  {t("mc.createLauncherDirect")}
                </Button>
              </div>
              <Button
                kind="ghost"
                disabled={startingDownload || creatingLauncher}
                onClick={() => setSelected(null)}
              >
                {t("common.close")}
              </Button>
            </div>
          )
        }
      >
        {selected && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div className="mc-row" style={{ alignItems: "flex-start", gap: 14 }}>
              {selected.cover && (
                <img
                  src={selected.cover}
                  alt=""
                  style={{ width: 96, height: 128, objectFit: "cover", borderRadius: 8 }}
                />
              )}
              <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
                <div className="mc-row mc-row--between" style={{ gap: 8, flexWrap: "wrap" }}>
                  <div className="mch-list-row__sub">
                    {selected.releaseYear ? `${selected.releaseYear} · ` : ""}
                    {selected.slug}
                    {selected.steamAppId ? ` · Steam ${selected.steamAppId}` : ""}
                  </div>
                  <div className="mc-row" style={{ gap: 6 }}>
                    {(() => {
                      const statusKey = primaryStatusKey(playthroughsByGame.get(selected.id));
                      return statusKey ? (
                        <span className={`mch-mc-chip mch-mc-chip--${statusKey}`}>
                          {statusLabel(statusKey)}
                        </span>
                      ) : null;
                    })()}
                    {(selected.rating ?? selected.averageRating) != null && (
                      <span className="mch-mc-chip">
                        ★ {(selected.rating ?? selected.averageRating)!.toFixed(1)}
                      </span>
                    )}
                    {ratingByGame.get(selected.id)?.rating != null && (
                      <span className="mch-mc-chip mch-mc-chip--user-rating">
                        ★ {ratingByGame.get(selected.id)!.rating}
                      </span>
                    )}
                    <Button kind="ghost" onClick={() => openGameOnWeb(selected.slug)}>
                      {t("mc.openOnSiteShort")} ↗
                    </Button>
                  </div>
                </div>
                {selected.genres && selected.genres.length > 0 && (
                  <div className="mch-list-row__sub">
                    {selected.genres.join(" · ")}
                  </div>
                )}
                {selected.platforms && selected.platforms.length > 0 && (
                  <div className="mch-mc-platforms">
                    {selected.platforms.map((platform) => (
                      <span
                        className="mch-mc-platform-tag"
                        key={platform}
                        title={platform}
                      >
                        {formatPlatformShort(platform)}
                      </span>
                    ))}
                  </div>
                )}
                {selected.summary && (
                  <p className="mc-caption" style={{ maxHeight: 96, overflow: "auto" }}>
                    {selected.summary}
                  </p>
                )}
              </div>
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">{t("mc.installDirLabel")}</span>
              <Input
                value={customInstallDir}
                onChange={setCustomInstallDir}
                placeholder={
                  config.defaultDownloadDir || t("mc.defaultDownloadDirPlaceholder")
                }
              />
            </div>

            <div className="mc-row mc-row--between">
              <SectionTitle>{t("mc.releasesTitle")}</SectionTitle>
              <Segmented
                items={[t("mc.sourcesTitle"), t("f95.tab"), t("rpdl.tab")]}
                current={releaseTab}
                onChange={(idx) => {
                  setReleaseTab(idx);
                  if (idx === 1 && !f95Searched && !f95Loading) {
                    void searchF95ForSelected(false);
                  } else if (idx === 2 && !rpdlSearched && !rpdlLoading) {
                    void searchRpdlForSelected(false);
                  }
                }}
              />
            </div>

            {releaseTab === 0 && (
              matchingLoading ? (
                <p className="mc-caption">{t("shell.busy")}</p>
              ) : releases.length === 0 ? (
                <p className="mc-caption">{t("mc.noReleasesMatched")}</p>
              ) : (
                <div className="mch-list" style={{ maxHeight: 240, overflow: "auto" }}>
                  {releases.map((item, idx) => (
                    <div className="mch-list-row" key={`${item.sourceId}-${idx}`}>
                      <div className="mch-list-row__main">
                        <span className="mch-list-row__title">{item.release.title}</span>
                        <span className="mch-list-row__sub">
                          {item.sourceName}
                          {item.release.fileSize ? ` · ${item.release.fileSize}` : ""}
                          {item.release.uploadDate ? ` · ${item.release.uploadDate}` : ""}
                        </span>
                      </div>
                      <div className="mc-row">
                        {item.release.uris.slice(0, 2).map((uri, uIdx) => {
                          const isMagnet =
                            uri.toLowerCase().startsWith("magnet:") ||
                            uri.toLowerCase().includes(".torrent");
                          const activeForGame =
                            currentTask !== null && isActiveDownload(currentTask);
                          return (
                            <Button
                              key={uIdx}
                              kind="accent"
                              disabled={startingDownload || activeForGame || busy}
                              onClick={() =>
                                void startDownload(
                                  uri,
                                  item.release.title,
                                  item.release.executableHint,
                                  item.headers ?? item.release.headers,
                                )
                              }
                            >
                              {activeForGame
                                ? t("mc.downloading")
                                : `${t("mc.downloadAndInstall")} (${isMagnet ? "Torrent" : "HTTP"})`}
                            </Button>
                          );
                        })}
                      </div>
                    </div>
                  ))}
                </div>
              )
            )}

            {releaseTab === 1 && (
              <>
                <div className="mc-row">
                  <Button
                    kind="ghost"
                    disabled={f95Loading || busy}
                    onClick={() => void searchF95ForSelected(true)}
                  >
                    {f95Loading ? t("shell.busy") : t("f95.search")}
                  </Button>
                </div>
                {f95Loading ? (
                  <p className="mc-caption">{t("shell.busy")}</p>
                ) : f95Results.length === 0 ? (
                  <p className="mc-caption">{t("f95.noResults")}</p>
                ) : (
                  <div className="mch-list" style={{ maxHeight: 280, overflow: "auto" }}>
                    {f95Results.map((item) => {
                      const threadBuilds = f95BuildsByThread[item.threadId];
                      const activeForGame =
                        currentTask !== null && isActiveDownload(currentTask);
                      return (
                        <div
                          key={item.threadId}
                          style={{
                            display: "flex",
                            flexDirection: "column",
                            gap: 8,
                            padding: "8px 0",
                            borderBottom: "1px solid var(--mc-border, rgba(255,255,255,0.08))",
                          }}
                        >
                          <div className="mch-list-row" style={{ borderBottom: "none", padding: 0 }}>
                            <div className="mch-list-row__main">
                              <span className="mch-list-row__title">
                                {item.title}
                                {item.version ? ` [${item.version}]` : ""}
                              </span>
                              <span className="mch-list-row__sub">
                                {item.creator ? `${item.creator} · ` : ""}
                                {item.rating ? `★ ${item.rating.toFixed(1)} · ` : ""}
                                #{item.threadId}
                              </span>
                            </div>
                            <div className="mc-row">
                              <Button
                                kind="ghost"
                                onClick={() => void openExternal(item.url)}
                              >
                                {t("f95.openBrowser")}
                              </Button>
                              <Button
                                kind="accent"
                                disabled={f95BuildsLoading === item.threadId || busy}
                                onClick={() => void loadF95ThreadBuilds(item.threadId)}
                              >
                                {f95BuildsLoading === item.threadId
                                  ? t("shell.busy")
                                  : t("f95.loadMirrors")}
                              </Button>
                            </div>
                          </div>

                          {threadBuilds && (
                            <div style={{ paddingLeft: 12, display: "flex", flexDirection: "column", gap: 6 }}>
                              {!threadBuilds.signedIn && (
                                <StatusBadge tone="negative">{t("f95.notSignedIn")}</StatusBadge>
                              )}
                              {threadBuilds.archivePassword && (
                                <StatusBadge tone="attention">
                                  {t("f95.password", { password: threadBuilds.archivePassword })}
                                </StatusBadge>
                              )}
                              {threadBuilds.builds.map((b, bIdx) => (
                                <div key={bIdx} className="mc-row mc-row--between" style={{ flexWrap: "wrap", gap: 6 }}>
                                  <span className="mc-caption">
                                    <strong>{b.label}</strong> ({b.platform} / {b.kind})
                                  </span>
                                  <div className="mc-row" style={{ flexWrap: "wrap", gap: 6 }}>
                                    {b.mirrors.map((m, mIdx) =>
                                      m.inAppSupported ? (
                                        <Button
                                          key={mIdx}
                                          kind="accent"
                                          disabled={startingDownload || activeForGame || busy}
                                          onClick={() =>
                                            void startF95Download(
                                              m.url,
                                              `${item.title} (${b.label})`,
                                              threadBuilds.archivePassword,
                                            )
                                          }
                                        >
                                          {t("f95.download")} ({m.label})
                                        </Button>
                                      ) : (
                                        <Button
                                          key={mIdx}
                                          kind="ghost"
                                          onClick={() => void openExternal(m.url)}
                                        >
                                          {m.label}
                                        </Button>
                                      ),
                                    )}
                                  </div>
                                </div>
                              ))}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </>
            )}

            {releaseTab === 2 && (
              <>
                <div className="mc-row">
                  <Button
                    kind="ghost"
                    disabled={rpdlLoading || busy}
                    onClick={() => void searchRpdlForSelected(true)}
                  >
                    {rpdlLoading ? t("shell.busy") : t("rpdl.search")}
                  </Button>
                </div>
                {rpdlLoading ? (
                  <p className="mc-caption">{t("shell.busy")}</p>
                ) : rpdlResults.length === 0 ? (
                  <p className="mc-caption">{t("rpdl.noResults")}</p>
                ) : (
                  <div className="mch-list" style={{ maxHeight: 260, overflow: "auto" }}>
                    {rpdlResults.map((tor) => {
                      const activeForGame =
                        currentTask !== null && isActiveDownload(currentTask);
                      return (
                        <div className="mch-list-row" key={tor.id}>
                          <div className="mch-list-row__main">
                            <span className="mch-list-row__title">{tor.title}</span>
                            <span className="mch-list-row__sub">
                              {tor.sizeBytes ? formatBytes(tor.sizeBytes) : ""}
                              {tor.seeders !== null && tor.seeders !== undefined
                                ? ` · S:${tor.seeders}`
                                : ""}
                              {tor.leechers !== null && tor.leechers !== undefined
                                ? ` / L:${tor.leechers}`
                                : ""}
                            </span>
                          </div>
                          <Button
                            kind="accent"
                            disabled={startingDownload || activeForGame || busy}
                            onClick={() => void startRpdlDownload(tor)}
                          >
                            {t("rpdl.downloadTorrent")}
                          </Button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </>
            )}

            {currentTask && (
              <Box>
                <div className="mc-row mc-row--between">
                  <StatusBadge
                    tone={
                      currentTask.status === "completed"
                        ? "positive"
                        : currentTask.status === "failed"
                          ? "negative"
                          : isActiveDownload(currentTask)
                            ? "accent"
                            : "attention"
                    }
                  >
                    {currentTask.status === "completed"
                      ? t("mc.downloadCompleted")
                      : currentTask.status === "handedOff"
                        ? t("mc.downloadHandedOff")
                        : currentTask.status === "extracting"
                          ? t("downloads.statusExtracting")
                          : currentTask.status === "failed"
                            ? t("downloads.statusFailed")
                            : currentTask.status === "cancelled"
                              ? t("downloads.statusCancelled")
                              : t("downloads.statusDownloading")}
                  </StatusBadge>
                  <div className="mc-row">
                    {isActiveDownload(currentTask) && (
                      <Button
                        kind="danger"
                        onClick={() => void onCancelDownload(currentTask.id)}
                      >
                        {t("downloads.cancel")}
                      </Button>
                    )}
                    <Button
                      kind="ghost"
                      onClick={() => {
                        setSelected(null);
                        onOpenDownloads();
                      }}
                    >
                      {t("downloads.openPage")}
                    </Button>
                    {!isActiveDownload(currentTask) && (
                      <Button kind="ghost" onClick={() => void rescanCurrentTask()}>
                        {t("mc.rescanFolder")}
                      </Button>
                    )}
                  </div>
                </div>

                {isActiveDownload(currentTask) && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <ProgressBar fraction={currentTask.progress} />
                    <div className="mc-row mc-row--between" style={{ flexWrap: "wrap", gap: 8 }}>
                      <span className="mc-caption">
                        {(Math.max(0, Math.min(1, currentTask.progress)) * 100).toFixed(1)}%
                        {currentTask.totalBytes > 0
                          ? ` · ${formatBytes(currentTask.downloadedBytes)} / ${formatBytes(currentTask.totalBytes)}`
                          : currentTask.downloadedBytes > 0
                            ? ` · ${formatBytes(currentTask.downloadedBytes)}`
                            : ""}
                      </span>
                      <span className="mc-caption">
                        {currentTask.status === "downloading"
                          ? [
                              `${t("downloads.speed")}: ${formatSpeed(currentTask.speedBps)}`,
                              `${t("downloads.eta")}: ${formatEta(currentTask.etaSecs)}`,
                              currentTask.connections !== null &&
                              currentTask.connections !== undefined
                                ? `${t("downloads.peers")}: ${currentTask.connections}`
                                : null,
                            ]
                              .filter(Boolean)
                              .join(" · ")
                          : t("downloads.statusExtracting")}
                      </span>
                    </div>
                  </div>
                )}

                {currentTask.message && (
                  <p className="mc-caption">{currentTask.message}</p>
                )}

                {(currentTask.status === "completed" || currentTask.status === "handedOff") && (
                  <>
                    <div className="mch-grid-2">
                      <div className="mch-field-col">
                        <span className="mch-field-label">
                          {isEmulatorType(launcherType) ? t("mc.selectRomFile") : t("mc.selectExecutable")}
                        </span>
                        {currentTask.executables.length > 0 ? (
                          <Select
                            value={selectedExec}
                            options={currentTask.executables.map((p) => ({
                              value: p,
                              label: p.split("/").pop() || p,
                              sub: p,
                            }))}
                            placeholder={t("common.selectPlaceholder")}
                            searchPlaceholder={t("common.search")}
                            resetLabel={t("common.reset")}
                            emptyLabel={t("common.nothingFound")}
                            onChange={(val) => {
                              setSelectedExec(val);
                              const inferred = inferLauncherType(
                                val,
                                `${currentTask.releaseTitle} ${currentTask.installDir}`,
                              );
                              setLauncherType(inferred);
                              if (isEmulatorType(inferred)) {
                                setEmulatorExec(
                                  defaultEmulatorExecutable(
                                    inferred,
                                    detectedEmulators,
                                    defaultLauncherExecutables,
                                  ),
                                );
                              }
                            }}
                          />
                        ) : (
                          <Input
                            value={selectedExec}
                            onChange={setSelectedExec}
                            placeholder={
                              isEmulatorType(launcherType)
                                ? emulatorRomPlaceholder(launcherType)
                                : launcherType === "linux"
                                  ? t("editor.execPlaceholderLinux")
                                  : t("editor.execPlaceholderWindows")
                            }
                          />
                        )}
                      </div>
                      <div className="mch-field-col">
                        <span className="mch-field-label">{t("mc.selectLauncherType")}</span>
                        <Select
                          value={launcherType}
                          options={LAUNCHER_TYPE_OPTIONS}
                          placeholder={t("common.selectPlaceholder")}
                          searchPlaceholder={t("common.search")}
                          resetLabel={t("common.reset")}
                          emptyLabel={t("common.nothingFound")}
                          onChange={(nextType) => {
                            setLauncherType(nextType);
                            if (isEmulatorType(nextType)) {
                              setEmulatorExec(
                                defaultEmulatorExecutable(
                                  nextType,
                                  detectedEmulators,
                                  defaultLauncherExecutables,
                                ),
                              );
                            }
                          }}
                        />
                      </div>
                    </div>
                    {isEmulatorType(launcherType) && (
                      <div className="mch-grid-2">
                        <div className="mch-field-col">
                          <span className="mch-field-label">{t("mc.emulatorExecLabel")}</span>
                          <Input
                            value={emulatorExec}
                            onChange={setEmulatorExec}
                            placeholder={t(
                              "mc.emulatorExecPlaceholder",
                              emulatorExecPlaceholderArgs(launcherType),
                            )}
                          />
                        </div>
                        {launcherType === "retroarch" && (
                          <div className="mch-field-col">
                            <span className="mch-field-label">{t("editor.retroCoreLabel")}</span>
                            <Input
                              value={retroCore}
                              onChange={setRetroCore}
                              placeholder="/usr/lib/libretro/..._libretro.so"
                            />
                          </div>
                        )}
                      </div>
                    )}
                    <div className="mc-row">
                      <Button
                        kind="accent"
                        disabled={creatingLauncher || !selectedExec.trim()}
                        onClick={() => void finalizeLauncher()}
                      >
                        {t("mc.createLauncherFromDownload")}
                      </Button>
                    </div>
                  </>
                )}
              </Box>
            )}
          </div>
        )}
      </Modal>
    </>
  );
}
