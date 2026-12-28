import { useCallback, useEffect, useMemo, useState } from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  ProgressBar,
  SectionTitle,
  Select,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  ArtworkSyncResult,
  DownloadTask,
  Launcher,
  MatchedRelease,
  MoonCellarCategory,
  MoonCellarConfig,
  MoonCellarGame,
  MoonCellarPlaythrough,
  MoonCellarSearchResult,
  MoonCellarUserLibrary,
  MoonCellarUserRating,
} from "../types";

const LAUNCHER_TYPE_OPTIONS = [
  { value: "umu", label: "UMU (Proton)", sub: "Windows .exe via umu-run" },
  { value: "proton", label: "Proton", sub: "Windows .exe via Proton" },
  { value: "wine", label: "Wine", sub: "Windows .exe via Wine" },
  { value: "linux", label: "Linux", sub: "Native Linux binary / script" },
];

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

const ALL_CATEGORIES: MoonCellarCategory[] = [
  "playing",
  "wishlist",
  "backlog",
  "completed",
  "played",
  "dropped",
];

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

  const [ratingBusy, setRatingBusy] = useState(false);
  const [ptBusy, setPtBusy] = useState(false);
  const [ptFormOpen, setPtFormOpen] = useState(false);
  const [editingPtId, setEditingPtId] = useState<string | null>(null);
  const [ptCategory, setPtCategory] = useState<MoonCellarCategory>("playing");
  const [ptHours, setPtHours] = useState("");
  const [ptDate, setPtDate] = useState("");
  const [ptComment, setPtComment] = useState("");
  const [ptMastered, setPtMastered] = useState(false);

  const [startingDownload, setStartingDownload] = useState(false);
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [selectedExec, setSelectedExec] = useState("");
  const [launcherType, setLauncherType] = useState("umu");
  const [customInstallDir, setCustomInstallDir] = useState("");
  const [creatingLauncher, setCreatingLauncher] = useState(false);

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
      setLauncherType(first.toLowerCase().endsWith(".exe") ? "umu" : "linux");
    }
  }, [currentTask, selectedExec]);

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
    setPtFormOpen(false);
    setEditingPtId(null);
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

  const handleSetRating = async (value: number) => {
    if (!selected || !isSignedIn) return;
    const existing = ratingByGame.get(selected.id);
    setRatingBusy(true);
    try {
      const saved = await invokeOrFallback<MoonCellarUserRating>(
        "mooncellar_set_rating",
        {
          gameId: selected.id,
          ratingId: existing?.id ?? null,
          rating: value,
        },
        () => ({
          id: existing?.id ?? "mock-rating",
          gameId: selected.id,
          userId: config.account?.id ?? "",
          rating: value,
        }),
      );
      setLibrary((prev) => ({
        ...prev,
        ratings: [
          ...prev.ratings.filter((r) => r.gameId !== selected.id),
          saved,
        ],
      }));
      onNotify("MoonCellar", t("mc.ratingSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setRatingBusy(false);
    }
  };

  const handleClearRating = async () => {
    if (!selected || !isSignedIn) return;
    const existing = ratingByGame.get(selected.id);
    if (!existing) return;
    setRatingBusy(true);
    try {
      await invokeOrFallback(
        "mooncellar_remove_rating",
        { ratingId: existing.id },
        () => undefined,
      );
      setLibrary((prev) => ({
        ...prev,
        ratings: prev.ratings.filter((r) => r.id !== existing.id),
      }));
      onNotify("MoonCellar", t("mc.ratingRemoved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setRatingBusy(false);
    }
  };

  const openNewPlaythroughForm = (category: MoonCellarCategory) => {
    setEditingPtId(null);
    setPtCategory(category);
    setPtHours("");
    setPtDate("");
    setPtComment("");
    setPtMastered(false);
    setPtFormOpen(true);
  };

  const openEditPlaythroughForm = (pt: MoonCellarPlaythrough) => {
    setEditingPtId(pt.id);
    setPtCategory(
      (ALL_CATEGORIES.includes(pt.category as MoonCellarCategory)
        ? pt.category
        : "playing") as MoonCellarCategory,
    );
    setPtHours(pt.time != null ? String(pt.time) : "");
    setPtDate(pt.date ?? "");
    setPtComment(pt.comment ?? "");
    setPtMastered(Boolean(pt.isMastered));
    setPtFormOpen(true);
  };

  const handleSavePlaythrough = async () => {
    if (!selected || !isSignedIn) return;
    const parsedHours = ptHours.trim() ? Number(ptHours.trim()) : null;
    const validHours =
      parsedHours != null && Number.isFinite(parsedHours) && parsedHours >= 0
        ? parsedHours
        : null;
    setPtBusy(true);
    try {
      let saved: MoonCellarPlaythrough;
      if (editingPtId) {
        saved = await invokeOrFallback<MoonCellarPlaythrough>(
          "mooncellar_update_playthrough",
          {
            playthroughId: editingPtId,
            category: ptCategory,
            isMastered: ptMastered,
            time: validHours,
            date: ptDate.trim() || null,
            comment: ptComment.trim() || null,
          },
          () => ({
            id: editingPtId,
            userId: config.account?.id ?? "",
            gameId: selected.id,
            category: ptCategory,
            isMastered: ptMastered,
            isPublic: false,
            isSpoiler: false,
            time: validHours ?? undefined,
            date: ptDate.trim() || undefined,
            comment: ptComment.trim() || undefined,
          }),
        );
        setLibrary((prev) => ({
          ...prev,
          playthroughs: prev.playthroughs.map((p) => (p.id === saved.id ? saved : p)),
        }));
      } else {
        saved = await invokeOrFallback<MoonCellarPlaythrough>(
          "mooncellar_save_playthrough",
          {
            gameId: selected.id,
            category: ptCategory,
            isMastered: ptMastered,
            time: validHours,
            date: ptDate.trim() || null,
            comment: ptComment.trim() || null,
          },
          () => ({
            id: `mock-pt-${Date.now()}`,
            userId: config.account?.id ?? "",
            gameId: selected.id,
            category: ptCategory,
            isMastered: ptMastered,
            isPublic: false,
            isSpoiler: false,
            time: validHours ?? undefined,
            date: ptDate.trim() || undefined,
            comment: ptComment.trim() || undefined,
          }),
        );
        setLibrary((prev) => ({
          ...prev,
          playthroughs: [saved, ...prev.playthroughs],
        }));
      }
      setPtFormOpen(false);
      setEditingPtId(null);
      onNotify("MoonCellar", t("mc.playthroughSaved"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setPtBusy(false);
    }
  };

  const handleDeletePlaythrough = async (playthroughId: string) => {
    if (!isSignedIn) return;
    setPtBusy(true);
    try {
      await invokeOrFallback(
        "mooncellar_delete_playthrough",
        { playthroughId },
        () => undefined,
      );
      setLibrary((prev) => ({
        ...prev,
        playthroughs: prev.playthroughs.filter((p) => p.id !== playthroughId),
      }));
      if (editingPtId === playthroughId) {
        setPtFormOpen(false);
        setEditingPtId(null);
      }
      onNotify("MoonCellar", t("mc.playthroughDeleted"));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setPtBusy(false);
    }
  };

  const startDownload = async (uri: string, releaseTitle: string, hint?: string) => {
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

  const rescanCurrentTask = async () => {
    if (!currentTask) return;
    const updated = await onRescanDownload(currentTask.id);
    if (updated && updated.executables.length > 0) {
      setSelectedExec(updated.executables[0]);
      setLauncherType(
        updated.executables[0].toLowerCase().endsWith(".exe") ? "umu" : "linux",
      );
    }
  };

  const finalizeLauncher = async () => {
    if (!selected) return;
    setCreatingLauncher(true);
    try {
      const launcher: Launcher = {
        name: selected.name,
        info: {
          type: launcherType,
          exec: selectedExec.trim() || undefined,
          workingDir: currentTask?.installDir || undefined,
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
                      {game.releaseYear ? `${game.releaseYear} · ` : ""}
                      {game.genres && game.genres.length > 0
                        ? game.genres.slice(0, 2).join(", ")
                        : game.slug}
                    </div>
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
                    {(selected.rating ?? selected.averageRating) != null && (
                      <span className="mch-mc-chip">
                        ★ {(selected.rating ?? selected.averageRating)!.toFixed(1)}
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
                {selected.summary && (
                  <p className="mc-caption" style={{ maxHeight: 96, overflow: "auto" }}>
                    {selected.summary}
                  </p>
                )}
              </div>
            </div>

            <div className="mch-mc-tracking">
              <div className="mc-row mc-row--between">
                <SectionTitle>{t("mc.trackingTitle")}</SectionTitle>
                {!isSignedIn && (
                  <Button kind="ghost" onClick={onOpenSettings}>
                    {t("shell.settings")}
                  </Button>
                )}
              </div>
              {!isSignedIn ? (
                <p className="mc-caption">{t("mc.signInForTracking")}</p>
              ) : (
                <>
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <span className="mch-field-label">{t("mc.yourRating")}</span>
                    <div className="mch-mc-rating-bar">
                      {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((num) => {
                        const active = ratingByGame.get(selected.id)?.rating === num;
                        return (
                          <button
                            key={num}
                            type="button"
                            disabled={ratingBusy}
                            className={`mch-mc-rating-btn${active ? " mch-mc-rating-btn--active" : ""}`}
                            onClick={() => void handleSetRating(num)}
                          >
                            {num}
                          </button>
                        );
                      })}
                      {ratingByGame.get(selected.id) && (
                        <Button
                          kind="ghost"
                          disabled={ratingBusy}
                          onClick={() => void handleClearRating()}
                        >
                          {t("mc.clearRating")}
                        </Button>
                      )}
                    </div>
                  </div>

                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div className="mc-row mc-row--between" style={{ flexWrap: "wrap", gap: 6 }}>
                      <span className="mch-field-label">{t("mc.playthroughsTitle")}</span>
                      <div className="mc-row" style={{ flexWrap: "wrap", gap: 6 }}>
                        {(["playing", "wishlist", "backlog", "completed"] as const).map((cat) => (
                          <Button
                            key={cat}
                            kind="ghost"
                            disabled={ptBusy}
                            onClick={() => openNewPlaythroughForm(cat)}
                          >
                            + {statusLabel(cat)}
                          </Button>
                        ))}
                      </div>
                    </div>

                    {(playthroughsByGame.get(selected.id) ?? []).length === 0 ? (
                      <p className="mc-caption">{t("mc.playthroughEmpty")}</p>
                    ) : (
                      <div className="mch-list">
                        {(playthroughsByGame.get(selected.id) ?? []).map((pt) => (
                          <div className="mch-list-row" key={pt.id}>
                            <div className="mch-list-row__main">
                              <div className="mc-row" style={{ gap: 6, flexWrap: "wrap" }}>
                                <span className={`mch-mc-chip mch-mc-chip--${pt.category}`}>
                                  {statusLabel(pt.category)}
                                </span>
                                {pt.isMastered && (
                                  <span className="mch-mc-chip mch-mc-chip--mastered">
                                    {t("mc.statusMastered")}
                                  </span>
                                )}
                                {pt.time != null && (
                                  <span className="mch-list-row__sub">{pt.time} h</span>
                                )}
                                {pt.date && (
                                  <span className="mch-list-row__sub">{pt.date}</span>
                                )}
                              </div>
                              {pt.comment && (
                                <span className="mch-list-row__sub">{pt.comment}</span>
                              )}
                            </div>
                            <div className="mc-row">
                              <Button
                                kind="ghost"
                                disabled={ptBusy}
                                onClick={() => openEditPlaythroughForm(pt)}
                              >
                                {t("mc.editPlaythrough")}
                              </Button>
                              <Button
                                kind="ghost"
                                disabled={ptBusy}
                                onClick={() => void handleDeletePlaythrough(pt.id)}
                              >
                                {t("mc.deletePlaythrough")}
                              </Button>
                            </div>
                          </div>
                        ))}
                      </div>
                    )}

                    {ptFormOpen && (
                      <div className="mch-mc-pt-form">
                        <div className="mch-mc-pt-row">
                          <Select
                            value={ptCategory}
                            onChange={(v) => setPtCategory(v as MoonCellarCategory)}
                            options={ALL_CATEGORIES.map((c) => ({
                              value: c,
                              label: statusLabel(c),
                            }))}
                          />
                          <Input
                            value={ptHours}
                            onChange={setPtHours}
                            placeholder={t("mc.playthroughHours")}
                          />
                          <Input
                            value={ptDate}
                            onChange={setPtDate}
                            placeholder={t("mc.playthroughDate")}
                          />
                        </div>
                        <Input
                          value={ptComment}
                          onChange={setPtComment}
                          placeholder={t("mc.playthroughNote")}
                        />
                        <div className="mc-row mc-row--between" style={{ flexWrap: "wrap" }}>
                          <ToggleSwitch
                            checked={ptMastered}
                            onChange={setPtMastered}
                            label={t("mc.playthroughMastered")}
                          />
                          <div className="mc-row">
                            <Button
                              kind="ghost"
                              disabled={ptBusy}
                              onClick={() => {
                                setPtFormOpen(false);
                                setEditingPtId(null);
                              }}
                            >
                              {t("common.cancel")}
                            </Button>
                            <Button
                              kind="accent"
                              disabled={ptBusy}
                              onClick={() => void handleSavePlaythrough()}
                            >
                              {ptBusy ? t("shell.busy") : t("common.save")}
                            </Button>
                          </div>
                        </div>
                      </div>
                    )}
                  </div>
                </>
              )}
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

            <SectionTitle>{t("mc.releasesTitle")}</SectionTitle>
            {matchingLoading ? (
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
                        <span className="mch-field-label">{t("mc.selectExecutable")}</span>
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
                              setLauncherType(val.toLowerCase().endsWith(".exe") ? "umu" : "linux");
                            }}
                          />
                        ) : (
                          <Input
                            value={selectedExec}
                            onChange={setSelectedExec}
                            placeholder={t("editor.execPlaceholder")}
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
                          onChange={setLauncherType}
                        />
                      </div>
                    </div>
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
