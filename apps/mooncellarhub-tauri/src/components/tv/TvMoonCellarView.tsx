import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatEta, formatSpeed, isActiveDownload } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { formatPlatformShort } from "../../lib/platforms";
import { invokeOrFallback } from "../../lib/tauri";
import { GamepadGlyph, ProgressBar, type TvHudPrompt } from "../../mooncellar-ui";
import type {
  DownloadSource,
  DownloadTask,
  MatchedRelease,
  MoonCellarGame,
  MoonCellarPlaythrough,
  MoonCellarUserRating,
} from "../../types";
import { mooncellarStatusLabel, primaryStatusKey } from "../mooncellar/helpers";

export type MoonCellarTabKey = "all" | "installed" | "playing" | "wishlist" | "backlog";

interface TvMoonCellarGridProps {
  visibleGames: MoonCellarGame[];
  playthroughsByGame: Map<string, MoonCellarPlaythrough[]>;
  ratingByGame: Map<string, MoonCellarUserRating>;
  downloadsBySlug: Map<string, DownloadTask>;
  getDownloadedDir: (game: MoonCellarGame) => string | null;
  onFocusGame: (gameId: string) => void;
  onHoverGame: (gameId: string) => void;
  onActivateGame: (game: MoonCellarGame) => void;
}

const TvMoonCellarGrid = memo(function TvMoonCellarGrid({
  visibleGames,
  playthroughsByGame,
  ratingByGame,
  downloadsBySlug,
  getDownloadedDir,
  onFocusGame,
  onHoverGame,
  onActivateGame,
}: TvMoonCellarGridProps) {
  const { t } = useI18n();

  return (
    <div className="mch-tv-catalog__grid">
      {visibleGames.map((game) => {
        const statusKey = primaryStatusKey(playthroughsByGame.get(game.id));
        const downloadedDir = getDownloadedDir(game);
        const communityRating = game.rating ?? game.averageRating;
        const userRating = ratingByGame.get(game.id)?.rating;
        const artSrc = game.bannerImage || game.backgroundImage || game.cover;
        const dlTask = downloadsBySlug.get(game.slug);
        const dlActive = dlTask ? isActiveDownload(dlTask) : false;

        return (
          <button
            key={game.id}
            type="button"
            className="mch-tv-card mch-tv-catalog-card mch-tv-focusable"
            data-mc-focusable=""
            onFocus={() => onFocusGame(game.id)}
            onMouseEnter={() => onHoverGame(game.id)}
            onClick={() => onActivateGame(game)}
          >
            <div className="mch-tv-card__art">
              {artSrc && (
                <img
                  className="mch-tv-card__img"
                  src={artSrc}
                  alt=""
                  decoding="async"
                />
              )}
              <div className="mch-tv-card__art-top">
                {downloadedDir ? (
                  <span className="mch-tv-chip mch-tv-chip--positive">
                    {t("mc.tabInstalled")}
                  </span>
                ) : statusKey ? (
                  <span className="mch-tv-chip mch-tv-chip--accent">
                    {mooncellarStatusLabel(statusKey, t)}
                  </span>
                ) : game.platforms?.[0] ? (
                  <span className="mch-tv-card__runner">
                    {formatPlatformShort(game.platforms[0])}
                  </span>
                ) : (
                  <span />
                )}
                {(communityRating != null || game.releaseYear) && (
                  <span className="mch-tv-card__runner">
                    {communityRating != null
                      ? `★ ${communityRating.toFixed(1)}`
                      : game.releaseYear}
                  </span>
                )}
              </div>
              {!artSrc && (
                <div className="mch-tv-card__emblem">
                  {game.name.slice(0, 2).toUpperCase()}
                </div>
              )}
            </div>

            <div className="mch-tv-card__body">
              <div className="mch-tv-card__title">{game.name}</div>
              <div className="mch-tv-card__sub">
                <span className="mch-tv-catalog-card__meta">
                  {[game.releaseYear, ...(game.genres?.slice(0, 2) ?? [])]
                    .filter(Boolean)
                    .join(" · ") || game.slug}
                </span>
                <span
                  className={
                    dlActive || downloadedDir ? "mch-tv-card__running" : undefined
                  }
                  style={{ fontFamily: "var(--mc-font-mono)", flexShrink: 0 }}
                >
                  {dlActive && dlTask
                    ? `${Math.round(dlTask.progress * 100)}%`
                    : userRating != null
                      ? `★ ${userRating}`
                      : downloadedDir
                        ? "Ready"
                        : ""}
                </span>
              </div>
            </div>
          </button>
        );
      })}
    </div>
  );
});

export interface TvMoonCellarViewProps {
  activeTab: MoonCellarTabKey;
  mcTabs: readonly { key: MoonCellarTabKey; label: string }[];
  onSelectTab: (key: MoonCellarTabKey) => void;
  query: string;
  onQueryChange: (val: string) => void;
  onSearch: (q: string, page: number) => void;
  loading: boolean;
  isSignedIn: boolean;
  visibleGames: MoonCellarGame[];
  page: number;
  pageSize: number;
  total: number;
  onPrevPage: () => void;
  onNextPage: () => void;
  playthroughsByGame: Map<string, MoonCellarPlaythrough[]>;
  ratingByGame: Map<string, MoonCellarUserRating>;
  getDownloadedDir: (game: MoonCellarGame) => string | null;
  downloads: DownloadTask[];
  sources: DownloadSource[];
  defaultDownloadDir?: string | null;
  onSelectGameModal: (game: MoonCellarGame) => void;
  onCreateLauncher: (game: MoonCellarGame, installDir: string) => void;
  onOpenSettings: () => void;
  onOpenDownloads: () => void;
  onNotify: (title: string, text: string) => void;
  modalOpen?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}

export function TvMoonCellarView({
  activeTab,
  mcTabs,
  onSelectTab,
  query,
  onQueryChange,
  onSearch,
  loading,
  isSignedIn,
  visibleGames,
  page,
  pageSize,
  total,
  onPrevPage,
  onNextPage,
  playthroughsByGame,
  ratingByGame,
  getDownloadedDir,
  downloads,
  sources,
  defaultDownloadDir,
  onSelectGameModal,
  onCreateLauncher,
  onOpenSettings,
  onOpenDownloads,
  onNotify,
  modalOpen = false,
  tvActionSignal,
  onTvHudChange,
}: TvMoonCellarViewProps) {
  const { t } = useI18n();
  const [focusedGameId, setFocusedGameId] = useState<string | null>(null);
  const [matchedState, setMatchedState] = useState<{
    gameId: string | null;
    items: MatchedRelease[];
  }>({ gameId: null, items: [] });
  const [startingDownload, setStartingDownload] = useState(false);

  const releasesCacheRef = useRef<Map<string, MatchedRelease[]>>(new Map());
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const lastPointerMoveRef = useRef(0);

  const downloadsBySlug = useMemo(() => {
    const map = new Map<string, DownloadTask>();
    for (const d of downloads) {
      if (d.gameSlug && !map.has(d.gameSlug)) {
        map.set(d.gameSlug, d);
      }
    }
    return map;
  }, [downloads]);

  const focusedGame = useMemo(() => {
    if (visibleGames.length === 0) return null;
    if (focusedGameId) {
      const found = visibleGames.find((g) => g.id === focusedGameId);
      if (found) return found;
    }
    return visibleGames[0] ?? null;
  }, [visibleGames, focusedGameId]);

  const focusedDownloadedDir = focusedGame ? getDownloadedDir(focusedGame) : null;
  const focusedStatusKey = focusedGame
    ? primaryStatusKey(playthroughsByGame.get(focusedGame.id))
    : null;
  const focusedTask = useMemo(() => {
    if (!focusedGame) return null;
    return downloadsBySlug.get(focusedGame.slug) ?? null;
  }, [downloadsBySlug, focusedGame]);
  const focusedActiveDownload = focusedTask !== null && isActiveDownload(focusedTask);
  const cachedFocusedReleases = focusedGame
    ? releasesCacheRef.current.get(focusedGame.id)
    : undefined;
  const releases =
    cachedFocusedReleases ??
    (focusedGame && matchedState.gameId === focusedGame.id ? matchedState.items : []);
  const matchingLoading =
    Boolean(focusedGame) &&
    cachedFocusedReleases === undefined &&
    matchedState.gameId !== focusedGame?.id;

  const enabledSourcesCount = useMemo(
    () => sources.filter((s) => s.enabled).length,
    [sources],
  );

  // Scroll grid back to top and focus first card when switching tab/page
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
    const first = visibleGames[0];
    if (first) {
      setFocusedGameId(first.id);
    } else {
      setFocusedGameId(null);
    }
  }, [activeTab, page]);

  // Debounced release matching with in-memory cache per game
  useEffect(() => {
    if (!focusedGame) return;
    const cached = releasesCacheRef.current.get(focusedGame.id);
    if (cached) {
      return;
    }

    let cancelled = false;
    const targetGame = focusedGame;
    const timer = window.setTimeout(() => {
      void invokeOrFallback<MatchedRelease[]>(
        "mooncellar_match_releases",
        { game: targetGame },
        () => [],
      )
        .then((matched) => {
          if (cancelled) return;
          releasesCacheRef.current.set(targetGame.id, matched);
          setMatchedState({ gameId: targetGame.id, items: matched });
        })
        .catch(() => {
          if (!cancelled) {
            releasesCacheRef.current.set(targetGame.id, []);
            setMatchedState({ gameId: targetGame.id, items: [] });
          }
        });
    }, 300);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [focusedGame?.id]);

  const startReleaseDownload = useCallback(
    async (game: MoonCellarGame, item: MatchedRelease) => {
      const uri = item.release.uris[0];
      if (!uri || startingDownload) return;
      setStartingDownload(true);
      try {
        await invokeOrFallback<DownloadTask>(
          "mooncellar_start_download",
          {
            gameId: game.id,
            gameSlug: game.slug,
            gameName: game.name,
            gameCover: game.cover ?? null,
            releaseTitle: item.release.title,
            uri,
            destDir: null,
            executableHint: item.release.executableHint ?? null,
            headers: item.release.headers ?? item.headers ?? null,
          },
          () => {
            throw new Error("Downloads require Tauri runtime.");
          },
        );
        onNotify("MoonCellar", `${game.name} — ${t("downloads.statusDownloading")}`);
      } catch (err) {
        onNotify("MoonCellar", String(err));
      } finally {
        setStartingDownload(false);
      }
    },
    [onNotify, startingDownload, t],
  );

  const handlePrimaryAction = useCallback(
    (game: MoonCellarGame) => {
      const dir = getDownloadedDir(game);
      if (dir) {
        onCreateLauncher(game, dir);
        return;
      }
      const cached = releasesCacheRef.current.get(game.id) ?? (focusedGame?.id === game.id ? releases : []);
      const best = cached[0];
      if (best && best.release.uris[0]) {
        void startReleaseDownload(game, best);
        return;
      }
      onSelectGameModal(game);
    },
    [focusedGame?.id, getDownloadedDir, onCreateLauncher, onSelectGameModal, releases, startReleaseDownload],
  );

  const handlePrimaryActionRef = useRef(handlePrimaryAction);
  handlePrimaryActionRef.current = handlePrimaryAction;

  const handleFocusGame = useCallback((gameId: string) => {
    setFocusedGameId((prev) => (prev === gameId ? prev : gameId));
  }, []);

  const handleHoverGame = useCallback((gameId: string) => {
    if (Date.now() - lastPointerMoveRef.current > 160) return;
    setFocusedGameId((prev) => (prev === gameId ? prev : gameId));
  }, []);

  const handleActivateGame = useCallback((game: MoonCellarGame) => {
    handlePrimaryActionRef.current(game);
  }, []);

  // Handle gamepad action signals
  useEffect(() => {
    if (!tvActionSignal) return;
    const keys = mcTabs.map((item) => item.key);
    const curIdx = Math.max(0, keys.indexOf(activeTab));

    if (tvActionSignal.type === "prev_subtab") {
      onSelectTab(keys[(curIdx - 1 + keys.length) % keys.length]);
    } else if (tvActionSignal.type === "next_subtab") {
      onSelectTab(keys[(curIdx + 1) % keys.length]);
    } else if (tvActionSignal.type === "action_x" && focusedGame) {
      onSelectGameModal(focusedGame);
    } else if (tvActionSignal.type === "action_y") {
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    } else if (tvActionSignal.type === "menu") {
      onOpenSettings();
    } else if (tvActionSignal.type === "back") {
      if (document.activeElement === searchInputRef.current) {
        searchInputRef.current?.blur();
      }
    }
  }, [tvActionSignal]);

  // Update bottom gamepad HUD prompts
  useEffect(() => {
    if (!onTvHudChange || modalOpen) return;
    const primaryLabel = focusedDownloadedDir
      ? t("tv.hudCreateLauncher")
      : releases.length > 0
        ? t("tv.hudDownload")
        : t("tv.hudSelect");
    onTvHudChange([
      { key: "A", label: primaryLabel },
      { key: "X", label: t("tv.hudReleases") },
      { key: "Y", label: t("tv.hudSearch") },
      { key: "MENU", label: t("tv.hudSources") },
    ]);
  }, [focusedDownloadedDir, modalOpen, onTvHudChange, releases.length, t]);

  const focusedHeroArt =
    focusedGame?.bannerImage || focusedGame?.backgroundImage || focusedGame?.cover || null;
  const focusedCommunityRating = focusedGame
    ? (focusedGame.rating ?? focusedGame.averageRating)
    : undefined;
  const totalPages = Math.max(1, Math.ceil(total / Math.max(1, pageSize)));
  const destLabel = defaultDownloadDir?.trim() || "~/Downloads";

  return (
    <div className="mch-tv-catalog">
      <div className="mch-tv-subbar">
        <div className="mch-tv-subtabs">
          <GamepadGlyph button="LT" />
          {mcTabs.map((item) => (
            <button
              key={item.key}
              type="button"
              className={`mch-tv-subtab${item.key === activeTab ? " is-active" : ""}`}
              onClick={() => onSelectTab(item.key)}
            >
              {item.label}
            </button>
          ))}
          <GamepadGlyph button="RT" />
        </div>

        <div className="mch-tv-subbar-right">
          <form
            className="mch-tv-search-pill"
            onSubmit={(e) => {
              e.preventDefault();
              onSearch(query, 1);
              searchInputRef.current?.blur();
            }}
          >
            <GamepadGlyph button="Y" />
            <input
              ref={searchInputRef}
              type="text"
              className="mch-tv-search-pill__input"
              value={query}
              onChange={(e) => onQueryChange(e.target.value)}
              placeholder={t("mc.searchPlaceholder")}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.stopPropagation();
                  searchInputRef.current?.blur();
                }
              }}
            />
            {query && (
              <button
                type="button"
                className="mch-tv-search-pill__clear"
                tabIndex={-1}
                aria-label={t("common.cancel")}
                onClick={() => {
                  onQueryChange("");
                  onSearch("", 1);
                }}
              >
                ✕
              </button>
            )}
          </form>
        </div>
      </div>

      <div className="mch-tv-catalog__body">
        <div className="mch-tv-catalog__left">
          <div
            ref={scrollRef}
            className="mch-tv-catalog__scroll"
            onPointerMove={() => {
              lastPointerMoveRef.current = Date.now();
            }}
          >
            {activeTab !== "all" && activeTab !== "installed" && !isSignedIn ? (
              <div className="mch-tv-catalog__empty">
                <p>{t("mc.signInForLists")}</p>
                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={onOpenSettings}
                >
                  <GamepadGlyph button="A" />
                  <span>{t("mc.signIn")}</span>
                </button>
              </div>
            ) : visibleGames.length === 0 && !loading ? (
              <div className="mch-tv-catalog__empty">
                <p>
                  {activeTab === "all"
                    ? t("mc.noGamesFound")
                    : activeTab === "installed"
                      ? t("mc.emptyInstalled")
                      : t("mc.emptyCategory")}
                </p>
              </div>
            ) : (
              <TvMoonCellarGrid
                visibleGames={visibleGames}
                playthroughsByGame={playthroughsByGame}
                ratingByGame={ratingByGame}
                downloadsBySlug={downloadsBySlug}
                getDownloadedDir={getDownloadedDir}
                onFocusGame={handleFocusGame}
                onHoverGame={handleHoverGame}
                onActivateGame={handleActivateGame}
              />
            )}

            {total > pageSize && (
              <div className="mch-tv-catalog__pager">
                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  data-mc-focusable={page > 1 && !loading ? "" : undefined}
                  disabled={loading || page <= 1}
                  onClick={onPrevPage}
                >
                  ◀ {t("mc.prevPage")}
                </button>
                <span className="mch-tv-catalog__pager-label">
                  {t("mc.pageOf", { page, total })} ({page}/{totalPages})
                </span>
                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  data-mc-focusable={page * pageSize < total && !loading ? "" : undefined}
                  disabled={loading || page * pageSize >= total}
                  onClick={onNextPage}
                >
                  {t("mc.nextPage")} ▶
                </button>
              </div>
            )}
          </div>
        </div>

        <aside className="mch-tv-catalog__inspector">
          {focusedGame ? (
            <>
              <div className="mch-tv-inspector-hero">
                {focusedHeroArt && (
                  <img
                    className="mch-tv-inspector-hero__bg"
                    src={focusedHeroArt}
                    alt=""
                    aria-hidden="true"
                    decoding="async"
                  />
                )}
                <div className="mch-tv-inspector-hero__scrim" />
                <div className="mch-tv-inspector-hero__content">
                  <div className="mch-tv-inspector-hero__badges">
                    {focusedDownloadedDir ? (
                      <span className="mch-tv-chip mch-tv-chip--positive">
                        {t("mc.tabInstalled")}
                      </span>
                    ) : focusedStatusKey ? (
                      <span className="mch-tv-chip mch-tv-chip--accent">
                        {mooncellarStatusLabel(focusedStatusKey, t)}
                      </span>
                    ) : (
                      <span className="mch-tv-chip mch-tv-chip--accent">MoonCellar</span>
                    )}
                    {focusedCommunityRating != null && (
                      <span className="mch-tv-chip">★ {focusedCommunityRating.toFixed(1)}</span>
                    )}
                  </div>
                  <h2 className="mch-tv-inspector-hero__title">{focusedGame.name}</h2>
                  <p className="mch-tv-inspector-hero__meta">
                    {[
                      focusedGame.releaseYear,
                      ...(focusedGame.genres?.slice(0, 2) ?? []),
                      ...(focusedGame.platforms?.slice(0, 2).map(formatPlatformShort) ?? []),
                    ]
                      .filter(Boolean)
                      .join(" · ") || focusedGame.slug}
                  </p>
                </div>
              </div>

              <div className="mch-tv-inspector__section-head">
                <span className="mch-tv-inspector__section-title">
                  {t("tv.availableReleases")}
                </span>
                <span className="mch-tv-inspector__dest" title={destLabel}>
                  {destLabel}
                </span>
              </div>

              <div className="mch-tv-inspector__releases">
                {focusedActiveDownload && focusedTask && (
                  <div className="mch-tv-inspector__active-dl">
                    <div className="mch-tv-inspector__active-dl-row">
                      <span>{t("downloads.statusDownloading")}</span>
                      <span style={{ fontFamily: "var(--mc-font-mono)" }}>
                        {Math.round(focusedTask.progress * 100)}%
                        {focusedTask.speedBps > 0 ? ` · ${formatSpeed(focusedTask.speedBps)}` : ""}
                        {focusedTask.etaSecs ? ` · ${formatEta(focusedTask.etaSecs)}` : ""}
                      </span>
                    </div>
                    <ProgressBar fraction={focusedTask.progress} />
                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      onClick={onOpenDownloads}
                    >
                      <span className="mch-tv-release-row__title">{t("downloads.title")}</span>
                      <span className="mch-tv-chip mch-tv-chip--cyan">→</span>
                    </button>
                  </div>
                )}

                {matchingLoading ? (
                  <div className="mch-tv-inspector__hint">{t("tv.matchingReleases")}</div>
                ) : releases.length > 0 ? (
                  releases.slice(0, 6).map((item, idx) => (
                    <button
                      key={`${item.sourceId}-${item.release.title}-${idx}`}
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      disabled={startingDownload || !item.release.uris[0]}
                      onClick={() => void startReleaseDownload(focusedGame, item)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">{item.release.title}</div>
                        <div className="mch-tv-release-row__sub">
                          {[item.release.fileSize, item.sourceName, item.release.version]
                            .filter(Boolean)
                            .join(" · ")}
                        </div>
                      </div>
                      <span
                        className={`mch-tv-chip${idx === 0 ? " mch-tv-chip--positive" : ""}`}
                      >
                        {idx === 0 ? t("tv.recommended") : item.sourceName.slice(0, 12)}
                      </span>
                    </button>
                  ))
                ) : (
                  <div className="mch-tv-inspector__hint">
                    {enabledSourcesCount > 0 ? t("tv.noMatchedReleases") : t("mc.noSources")}
                  </div>
                )}
              </div>

              <div className="mch-tv-inspector__footer">
                {focusedDownloadedDir ? (
                  <button
                    type="button"
                    className="mch-tv-cta mch-tv-cta--play mch-tv-focusable"
                    data-mc-focusable=""
                    onClick={() => onCreateLauncher(focusedGame, focusedDownloadedDir)}
                  >
                    <GamepadGlyph button="A" />
                    <span>{t("tv.hudCreateLauncher")}</span>
                  </button>
                ) : releases[0]?.release.uris[0] ? (
                  <button
                    type="button"
                    className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                    data-mc-focusable=""
                    disabled={startingDownload}
                    onClick={() => void startReleaseDownload(focusedGame, releases[0])}
                  >
                    <GamepadGlyph button="A" />
                    <span>{t("tv.downloadRecommended")}</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                    data-mc-focusable=""
                    onClick={() => onSelectGameModal(focusedGame)}
                  >
                    <GamepadGlyph button="A" />
                    <span>{t("tv.openReleases")}</span>
                  </button>
                )}

                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={() => onSelectGameModal(focusedGame)}
                >
                  <GamepadGlyph button="X" />
                  <span>{t("tv.hudReleases")}</span>
                </button>
              </div>
            </>
          ) : (
            <div className="mch-tv-inspector__hint" style={{ margin: "auto" }}>
              {loading ? t("shell.busy") : t("mc.noGamesFound")}
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}
