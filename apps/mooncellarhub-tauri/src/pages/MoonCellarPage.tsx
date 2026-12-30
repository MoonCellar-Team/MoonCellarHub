import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  CreateLauncherModal,
  type CreateLauncherTarget,
} from "../components/mooncellar/CreateLauncherModal";
import { GameDetailModal } from "../components/mooncellar/GameDetailModal";
import {
  humanizeSlug,
  openGameOnWeb,
  primaryStatusKey,
} from "../components/mooncellar/helpers";
import { MoonCellarCard } from "../components/mooncellar/MoonCellarCard";
import { isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import { Box, Button, Input, StatusBadge, SubTabs } from "../mooncellar-ui";
import type {
  DownloadTask,
  Launcher,
  MoonCellarConfig,
  MoonCellarGame,
  MoonCellarPlaythrough,
  MoonCellarSearchResult,
  MoonCellarUserLibrary,
  MoonCellarUserRating,
  RetroCore,
} from "../types";

type CatalogTab = "all" | "installed" | "playing" | "wishlist" | "backlog";

const PAGE_SIZE = 24;

export function MoonCellarPage({
  config,
  downloads,
  defaultLauncherExecutables,
  retroCores = [],
  busy,
  onOpenSettings,
  onOpenDownloads,
  onCancelDownload,
  onRescanDownload,
  onCreateInEditor: _onCreateInEditor,
  onSaveLauncher,
  onReload,
  onNotify,
}: {
  config: MoonCellarConfig;
  downloads: DownloadTask[];
  defaultLauncherExecutables: Record<string, string>;
  retroCores?: RetroCore[];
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
  const [launcherModal, setLauncherModal] = useState<CreateLauncherTarget | null>(null);

  const [detectedEmulators, setDetectedEmulators] = useState<Record<string, string>>({});
  const [downloadedDirs, setDownloadedDirs] = useState<Record<string, string>>({});
  const resolvedInstalledCache = useRef<Map<string, MoonCellarGame>>(new Map());

  useEffect(() => {
    void invokeOrFallback<Record<string, string>>(
      "detect_emulators",
      {},
      () => ({}),
    ).then(setDetectedEmulators);
  }, []);

  const refreshDownloadedDirs = useCallback(async () => {
    const dirs = await invokeOrFallback<Record<string, string>>(
      "mooncellar_list_downloaded_dirs",
      {},
      () => ({}),
    );
    setDownloadedDirs(dirs);
  }, []);

  useEffect(() => {
    void refreshDownloadedDirs();
  }, [refreshDownloadedDirs, downloads, config.defaultDownloadDir]);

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
      void searchAll(nextQuery, nextPage);
    } else if (tab === "installed") {
      void loadInstalledTab(nextQuery);
    } else {
      void loadCategoryTab(tab, nextQuery);
    }
  };

  useEffect(() => {
    if (activeTab === "all") {
      void searchAll(query, 1);
    } else if (activeTab === "installed") {
      void loadInstalledTab(query);
    } else {
      void loadCategoryTab(activeTab, query);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab, categoryGameIds, installedEntries]);

  const visibleGames = useMemo(() => {
    if (activeTab === "all") return results;
    const start = (page - 1) * PAGE_SIZE;
    return categoryGames.slice(start, start + PAGE_SIZE);
  }, [activeTab, categoryGames, page, results]);

  const handleOpenOnWeb = useCallback(
    (slug: string) => openGameOnWeb(slug, config.webBaseUrl),
    [config.webBaseUrl],
  );

  const handleOpenLauncherModal = useCallback((game: MoonCellarGame, installDir: string) => {
    setLauncherModal({ game, installDir });
  }, []);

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
          <div className="mch-mc-grid">
            {visibleGames.map((game) => (
              <MoonCellarCard
                key={game.id}
                game={game}
                statusKey={primaryStatusKey(playthroughsByGame.get(game.id))}
                userRating={ratingByGame.get(game.id)?.rating}
                downloadedDir={getDownloadedDir(game)}
                onSelect={setSelected}
                onOpenOnWeb={handleOpenOnWeb}
                onCreateLauncher={handleOpenLauncherModal}
              />
            ))}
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
        onCreateLauncher={handleOpenLauncherModal}
        onCancelDownload={onCancelDownload}
        onRescanDownload={onRescanDownload}
        onNotify={onNotify}
      />

      <CreateLauncherModal
        target={launcherModal}
        detectedEmulators={detectedEmulators}
        defaultLauncherExecutables={defaultLauncherExecutables}
        retroCores={retroCores}
        onClose={() => setLauncherModal(null)}
        onSaveLauncher={onSaveLauncher}
        onReload={onReload}
        onNotify={onNotify}
      />
    </>
  );
}
