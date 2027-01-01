import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { GameDetailModal } from "../components/mooncellar/GameDetailModal";
import {
  humanizeSlug,
  openGameOnWeb,
  primaryStatusKey,
} from "../components/mooncellar/helpers";
import { MoonCellarCard } from "../components/mooncellar/MoonCellarCard";
import { TvMoonCellarView } from "../components/tv/TvMoonCellarView";
import type { TvHudPrompt } from "../mooncellar-ui";
import { getDownloadsCompletionKey, isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { useDownloads } from "../lib/liveStore";
import { invokeOrFallback } from "../lib/tauri";
import { useAdaptivePageSize } from "../lib/useAdaptivePageSize";
import { Box, Button, Input, StatusBadge, SubTabs } from "../mooncellar-ui";
import type {
  DownloadTask,
  MoonCellarConfig,
  MoonCellarGame,
  MoonCellarPlaythrough,
  MoonCellarSearchResult,
  MoonCellarUserLibrary,
  MoonCellarUserRating,
} from "../types";

type CatalogTab = "all" | "installed" | "playing" | "wishlist" | "backlog";

const GRID_MIN_CARD_WIDTH = 176;
const GRID_GAP = 12; // matches var(--gap-x3)
const TARGET_PAGE_SIZE = 24;
const MAX_PAGE_SIZE = 60;

export function MoonCellarPage({
  config,
  downloads: downloadsProp,
  busy,
  onOpenSettings,
  onOpenDownloads,
  onCancelDownload,
  onRescanDownload,
  onCreateLauncher,
  onNotify,
  tvMode = false,
  tvActionSignal = null,
  onTvHudChange,
}: {
  config: MoonCellarConfig;
  downloads?: DownloadTask[];
  busy: boolean;
  onOpenSettings: () => void;
  onOpenDownloads: () => void;
  onCancelDownload: (id: string) => Promise<void>;
  onRescanDownload: (id: string) => Promise<DownloadTask | null>;
  onCreateLauncher: (game: MoonCellarGame, installDir: string) => void;
  onNotify: (title: string, text: string) => void;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const liveDownloads = useDownloads();
  const downloads = downloadsProp ?? liveDownloads;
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
  const [downloadedDirs, setDownloadedDirs] = useState<Record<string, string>>({});
  const resolvedInstalledCache = useRef<Map<string, MoonCellarGame>>(new Map());

  const gridHostRef = useRef<HTMLDivElement | null>(null);
  const {
    columns,
    pageSize: adaptivePageSize,
    ready: gridReady,
  } = useAdaptivePageSize(gridHostRef, {
    minItemWidth: GRID_MIN_CARD_WIDTH,
    gap: GRID_GAP,
    targetCount: TARGET_PAGE_SIZE,
    maxCount: MAX_PAGE_SIZE,
  });
  const effectiveReady = tvMode || gridReady;
  const pageSize = tvMode ? TARGET_PAGE_SIZE : adaptivePageSize;
  const activeQueryRef = useRef("");
  const searchSeqRef = useRef(0);
  const prevPageSizeRef = useRef<number | null>(null);
  const pageRef = useRef(page);
  pageRef.current = page;

  const refreshDownloadedDirs = useCallback(async () => {
    const dirs = await invokeOrFallback<Record<string, string>>(
      "mooncellar_list_downloaded_dirs",
      {},
      () => ({}),
    );
    setDownloadedDirs(dirs);
  }, []);

  const downloadsCompletionKey = useMemo(
    () => getDownloadsCompletionKey(downloads),
    [downloads],
  );

  useEffect(() => {
    void refreshDownloadedDirs();
  }, [refreshDownloadedDirs, downloadsCompletionKey, config.defaultDownloadDir]);

  const installedEntries = useMemo(() => {
    const activeSlugs = new Set<string>();
    for (const d of downloads) {
      if (!isActiveDownload(d)) continue;
      if (d.gameSlug) activeSlugs.add(d.gameSlug);
      if (d.gameId) activeSlugs.add(d.gameId);
    }
    const bySlug = new Map<
      string,
      {
        slug: string;
        installDir: string;
        gameId?: string;
        gameName?: string;
        gameCover?: string | null;
      }
    >();
    for (const d of downloads) {
      if (d.status !== "completed" && d.status !== "handedOff") continue;
      if (!d.installDir) continue;
      const slug = d.gameSlug || d.gameId;
      if (!slug || activeSlugs.has(slug)) continue;
      if (!bySlug.has(slug)) {
        bySlug.set(slug, {
          slug,
          installDir: d.installDir,
          gameId: d.gameId ?? undefined,
          gameName: d.gameName,
          gameCover: d.gameCover ?? undefined,
        });
      }
    }
    for (const [dirSlug, installDir] of Object.entries(downloadedDirs)) {
      if (!dirSlug || activeSlugs.has(dirSlug) || bySlug.has(dirSlug)) continue;
      bySlug.set(dirSlug, { slug: dirSlug, installDir });
    }
    return Array.from(bySlug.values()).sort((a, b) =>
      (a.gameName || a.slug).localeCompare(b.gameName || b.slug),
    );
  }, [downloads, downloadedDirs]);

  const installedKey = useMemo(
    () => installedEntries.map((e) => `${e.slug}:${e.installDir}`).join("|"),
    [installedEntries],
  );

  const getDownloadedDir = useCallback(
    (game: MoonCellarGame): string | null => {
      const hasActive = downloads.some(
        (d) =>
          isActiveDownload(d) &&
          ((game.slug && d.gameSlug === game.slug) || (game.id && d.gameId === game.id)),
      );
      if (hasActive) return null;
      const completed = downloads.find(
        (d) =>
          (d.status === "completed" || d.status === "handedOff") &&
          ((game.slug && d.gameSlug === game.slug) || (game.id && d.gameId === game.id)),
      );
      if (completed?.installDir) return completed.installDir;
      if (game.slug && downloadedDirs[game.slug]) return downloadedDirs[game.slug];
      const sanitized = game.slug
        ? game.slug.replace(/[^a-zA-Z0-9._-]+/g, "-").replace(/^-+|-+$/g, "")
        : "";
      if (sanitized && downloadedDirs[sanitized]) return downloadedDirs[sanitized];
      return null;
    },
    [downloads, downloadedDirs],
  );

  const isSignedIn = Boolean(config.account?.id);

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

  const searchAll = useCallback(
    async (nextQuery: string, nextPage: number, take: number) => {
      const seq = ++searchSeqRef.current;
      activeQueryRef.current = nextQuery;
      setLoading(true);
      try {
        const res = await invokeOrFallback<MoonCellarSearchResult>(
          "mooncellar_search_games",
          { query: nextQuery.trim(), page: nextPage, take },
          () => ({ results: [], total: 0 }),
        );
        if (seq !== searchSeqRef.current) return;
        setResults(res.results);
        setTotal(res.total);
        setPage(nextPage);
      } catch (err) {
        if (seq !== searchSeqRef.current) return;
        onNotify("MoonCellar", String(err));
      } finally {
        if (seq === searchSeqRef.current) {
          setLoading(false);
        }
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

  const loadInstalledTab = useCallback(
    async (nextQuery: string) => {
      if (installedEntries.length === 0) {
        setCategoryGames([]);
        setTotal(0);
        setPage(1);
        return;
      }
      setLoading(true);
      try {
        const resolvedList = await Promise.all(
          installedEntries.map(async (entry) => {
            const cached = resolvedInstalledCache.current.get(entry.slug);
            if (cached) return cached;
            try {
              const resolved = await invokeOrFallback<MoonCellarGame | null>(
                "mooncellar_resolve_game",
                { input: entry.slug },
                () => null,
              );
              if (resolved && resolved.slug) {
                resolvedInstalledCache.current.set(entry.slug, resolved);
                return resolved;
              }
            } catch {
              // Fallback to local metadata below if offline or unknown slug.
            }
            const fallback: MoonCellarGame = {
              id: entry.gameId || `local:${entry.slug}`,
              slug: entry.slug,
              name: entry.gameName || humanizeSlug(entry.slug),
              cover: entry.gameCover ?? undefined,
              artworks: [],
              screenshots: [],
            };
            return fallback;
          }),
        );
        const q = nextQuery.trim().toLowerCase();
        const filtered = q
          ? resolvedList.filter(
              (g) =>
                g.name.toLowerCase().includes(q) ||
                g.slug.toLowerCase().includes(q) ||
                (g.genres ?? []).some((genre) => genre.toLowerCase().includes(q)) ||
                (g.platforms ?? []).some((p) => p.toLowerCase().includes(q)),
            )
          : resolvedList;
        setCategoryGames(filtered);
        setTotal(filtered.length);
        setPage(1);
      } catch (err) {
        onNotify("MoonCellar", String(err));
      } finally {
        setLoading(false);
      }
    },
    [installedEntries, onNotify],
  );

  const runSearch = (nextQuery: string, nextPage = 1, tab: CatalogTab = activeTab) => {
    if (tab === "all") {
      void searchAll(nextQuery, nextPage, pageSize);
    } else if (tab === "installed") {
      void loadInstalledTab(nextQuery);
    } else {
      void loadCategoryTab(tab, nextQuery);
    }
  };

  useEffect(() => {
    if (!effectiveReady) return;
    prevPageSizeRef.current = pageSize;
    if (activeTab === "all") {
      void searchAll(query, 1, pageSize);
    } else if (activeTab === "installed") {
      void loadInstalledTab(query);
    } else {
      void loadCategoryTab(activeTab, query);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [effectiveReady, tvMode, activeTab, categoryGameIds, installedKey]);

  useEffect(() => {
    if (!effectiveReady) return;
    const prevSize = prevPageSizeRef.current;
    if (prevSize === null || prevSize === pageSize) {
      prevPageSizeRef.current = pageSize;
      return;
    }
    const firstIndex = Math.max(0, (pageRef.current - 1) * prevSize);
    const nextPage = Math.floor(firstIndex / pageSize) + 1;
    prevPageSizeRef.current = pageSize;

    if (activeTab === "all") {
      void searchAll(activeQueryRef.current, nextPage, pageSize);
    } else {
      setPage(nextPage);
    }
  }, [effectiveReady, pageSize, activeTab, searchAll]);

  const gridStyle = useMemo(
    () => ({ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }),
    [columns],
  );

  const visibleGames = useMemo(() => {
    if (activeTab === "all") return results;
    const start = (page - 1) * pageSize;
    return categoryGames.slice(start, start + pageSize);
  }, [activeTab, categoryGames, page, pageSize, results]);

  const handleOpenOnWeb = useCallback(
    (slug: string) => openGameOnWeb(slug, config.webBaseUrl),
    [config.webBaseUrl],
  );

  const scrollToGridTop = useCallback(() => {
    const el = gridHostRef.current;
    if (!el) return;
    if (el.getBoundingClientRect().top < 16) {
      el.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }, []);

  const handleCreateLauncher = useCallback(
    (game: MoonCellarGame, installDir: string) => {
      setSelected(null);
      onCreateLauncher(game, installDir);
    },
    [onCreateLauncher],
  );

  const mcTabs = [
    { key: "all", label: t("mc.tabAll") },
    {
      key: "installed",
      label:
        installedEntries.length > 0
          ? `${t("mc.tabInstalled")} (${installedEntries.length})`
          : t("mc.tabInstalled"),
    },
    {
      key: "playing",
      label: isSignedIn
        ? `${t("mc.tabPlaying")} (${categoryGameIds.playing.length})`
        : t("mc.tabPlaying"),
    },
    {
      key: "wishlist",
      label: isSignedIn
        ? `${t("mc.tabWishlist")} (${categoryGameIds.wishlist.length})`
        : t("mc.tabWishlist"),
    },
    {
      key: "backlog",
      label: isSignedIn
        ? `${t("mc.tabBacklog")} (${categoryGameIds.backlog.length})`
        : t("mc.tabBacklog"),
    },
  ] as const;

  if (tvMode) {
    return (
      <>
        <TvMoonCellarView
          activeTab={activeTab}
          mcTabs={mcTabs}
          onSelectTab={(nextKey) => {
            setActiveTab(nextKey);
            setPage(1);
          }}
          query={query}
          onQueryChange={setQuery}
          onSearch={runSearch}
          loading={loading}
          isSignedIn={isSignedIn}
          visibleGames={visibleGames}
          page={page}
          pageSize={pageSize}
          total={total}
          onPrevPage={() => {
            if (activeTab === "all") void searchAll(query, page - 1, pageSize);
            else setPage((p) => Math.max(1, p - 1));
          }}
          onNextPage={() => {
            if (activeTab === "all") void searchAll(query, page + 1, pageSize);
            else setPage((p) => p + 1);
          }}
          playthroughsByGame={playthroughsByGame}
          ratingByGame={ratingByGame}
          getDownloadedDir={getDownloadedDir}
          downloads={downloads}
          sources={config.sources}
          defaultDownloadDir={config.defaultDownloadDir}
          onSelectGameModal={setSelected}
          onCreateLauncher={handleCreateLauncher}
          onOpenSettings={onOpenSettings}
          onOpenDownloads={onOpenDownloads}
          onNotify={onNotify}
          modalOpen={Boolean(selected)}
          tvActionSignal={selected ? null : tvActionSignal}
          onTvHudChange={onTvHudChange}
        />

        <GameDetailModal
          game={selected}
          sources={config.sources}
          defaultDownloadDir={config.defaultDownloadDir}
          downloads={downloads}
          statusKey={selected ? primaryStatusKey(playthroughsByGame.get(selected.id)) : null}
          userRating={selected ? ratingByGame.get(selected.id)?.rating : null}
          downloadedDir={selected ? getDownloadedDir(selected) : null}
          busy={busy}
          onClose={() => setSelected(null)}
          onOpenOnWeb={handleOpenOnWeb}
          onOpenDownloads={onOpenDownloads}
          onCreateLauncher={handleCreateLauncher}
          onCancelDownload={onCancelDownload}
          onRescanDownload={onRescanDownload}
          onDeletedFiles={() => void refreshDownloadedDirs()}
          onNotify={onNotify}
          tvMode
          tvActionSignal={selected ? tvActionSignal : null}
          onTvHudChange={onTvHudChange}
        />
      </>
    );
  }

  return (
    <>
      <Box>
        <div className="mch-mc-toolbar">
            <SubTabs
              items={mcTabs.map((item) => item.label)}
              current={mcTabs.findIndex((item) => item.key === activeTab)}
              onChange={(idx) => {
                const next = mcTabs[idx];
                if (next) {
                  setActiveTab(next.key);
                  setPage(1);
                }
              }}
              ariaLabel="MoonCellar"
            />
            <div className="mc-row">
              {isSignedIn && (
                <Button kind="ghost" disabled={libraryLoading} onClick={() => void loadLibrary()}>
                  {libraryLoading ? t("shell.busy") : t("mc.refreshLibrary")}
                </Button>
              )}
              <StatusBadge tone={config.sources.some((s) => s.enabled) ? "positive" : "attention"}>
                {t("mc.sourcesTitle")}: {config.sources.filter((s) => s.enabled).length}
              </StatusBadge>
              {config.account ? (
                <StatusBadge tone="accent">{config.account.userName}</StatusBadge>
              ) : (
                <Button kind="accent" onClick={onOpenSettings}>
                  {t("mc.signIn")}
                </Button>
              )}
            </div>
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
          <Button kind="accent" disabled={loading} onClick={() => runSearch(query, 1)}>
            {t("mc.searchAction")}
          </Button>
        </div>

        <div ref={gridHostRef} className="mch-mc-grid-host">
          {activeTab !== "all" && activeTab !== "installed" && !isSignedIn ? (
            <div className="mch-list-row">
              <span className="mc-caption">{t("mc.signInForLists")}</span>
              <Button kind="accent" onClick={onOpenSettings}>
                {t("mc.signIn")}
              </Button>
            </div>
          ) : visibleGames.length === 0 && !loading ? (
            <p className="mc-caption">
              {activeTab === "all"
                ? t("mc.noGamesFound")
                : activeTab === "installed"
                  ? t("mc.emptyInstalled")
                  : t("mc.emptyCategory")}
            </p>
          ) : (
            <div className="mch-mc-grid" style={gridStyle}>
              {visibleGames.map((game) => (
                <MoonCellarCard
                  key={game.id}
                  game={game}
                  statusKey={primaryStatusKey(playthroughsByGame.get(game.id))}
                  userRating={ratingByGame.get(game.id)?.rating}
                  downloadedDir={getDownloadedDir(game)}
                  onSelect={setSelected}
                  onOpenOnWeb={handleOpenOnWeb}
                  onCreateLauncher={handleCreateLauncher}
                />
              ))}
            </div>
          )}
        </div>

        <div className="mc-row mc-row--between">
          <span className="mc-caption">{t("mc.pageOf", { page, total })}</span>
          <div className="mc-row">
            <Button
              kind="ghost"
              disabled={loading || page <= 1}
              onClick={() => {
                scrollToGridTop();
                if (activeTab === "all") void searchAll(query, page - 1, pageSize);
                else setPage((p) => Math.max(1, p - 1));
              }}
            >
              {t("mc.prevPage")}
            </Button>
            <Button
              kind="ghost"
              disabled={loading || page * pageSize >= total}
              onClick={() => {
                scrollToGridTop();
                if (activeTab === "all") void searchAll(query, page + 1, pageSize);
                else setPage((p) => p + 1);
              }}
            >
              {t("mc.nextPage")}
            </Button>
          </div>
        </div>
      </Box>

      <GameDetailModal
        game={selected}
        sources={config.sources}
        defaultDownloadDir={config.defaultDownloadDir}
        downloads={downloads}
        statusKey={selected ? primaryStatusKey(playthroughsByGame.get(selected.id)) : null}
        userRating={selected ? ratingByGame.get(selected.id)?.rating : null}
        downloadedDir={selected ? getDownloadedDir(selected) : null}
        busy={busy}
        onClose={() => setSelected(null)}
        onOpenOnWeb={handleOpenOnWeb}
        onOpenDownloads={onOpenDownloads}
        onCreateLauncher={handleCreateLauncher}
        onCancelDownload={onCancelDownload}
        onRescanDownload={onRescanDownload}
        onDeletedFiles={() => void refreshDownloadedDirs()}
        onNotify={onNotify}
      />
    </>
  );
}
