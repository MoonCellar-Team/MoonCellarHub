import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatEta, formatSpeed } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { GamepadGlyph, LoadingState, ProgressBar, type TvHudPrompt } from "../../mooncellar-ui";
import type { DownloadTask, LegendGame, LegendaryUpdateInfo } from "../../types";

type ListTab = 0 | 1;

function initialsFor(title: string): string {
  const words = title.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0] ?? ""}${words[1][0] ?? ""}`.toUpperCase();
}

export interface TvLegendaryViewProps {
  available: boolean;
  signedIn: boolean;
  accountId: string | null;
  busy: boolean;
  listTab: ListTab;
  onSelectTab: (tab: ListTab) => void;
  installedCount: number | null;
  libraryCount: number | null;
  games: LegendGame[] | null;
  isLoading: boolean;
  error: string | null;
  installedAppSet: Set<string>;
  updatesByApp: Record<string, LegendaryUpdateInfo>;
  updatesAvailableCount: number;
  checkingUpdates: boolean;
  activeTaskByApp: Record<string, DownloadTask>;
  installDir: string;
  onInstallDirChange: (dir: string) => void;
  onRefreshList: () => void;
  onCheckUpdates: () => void;
  onUploadSaves: () => void;
  onOpenAuthModal: () => void;
  onSignOut: () => void;
  onOpenPackages: () => void;
  onOpenDownloads: () => void;
  onStartDownload: (
    action: "install" | "update" | "verify" | "repair",
    game: LegendGame,
    basePath?: string,
  ) => void;
  onCancelDownload: (id: string) => void;
  onCreateLauncher: (game: LegendGame) => void;
  onOpenInfo: (game: LegendGame) => void;
  onUninstall: (appName: string) => void;
  modalOpen: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}

export function TvLegendaryView({
  available,
  signedIn,
  accountId,
  busy,
  listTab,
  onSelectTab,
  installedCount,
  libraryCount,
  games,
  isLoading,
  error,
  installedAppSet,
  updatesByApp,
  updatesAvailableCount,
  checkingUpdates,
  activeTaskByApp,
  installDir,
  onRefreshList,
  onCheckUpdates,
  onUploadSaves,
  onOpenAuthModal,
  onSignOut,
  onOpenPackages,
  onOpenDownloads,
  onStartDownload,
  onCancelDownload,
  onCreateLauncher,
  onOpenInfo,
  onUninstall,
  modalOpen,
  tvActionSignal,
  onTvHudChange,
}: TvLegendaryViewProps) {
  const { t } = useI18n();
  const [searchQuery, setSearchQuery] = useState("");
  const [focusedAppName, setFocusedAppName] = useState<string | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);

  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const drawerRef = useRef<HTMLDivElement | null>(null);
  const prevFocusRef = useRef<HTMLElement | null>(null);

  const filteredGames = useMemo(() => {
    const list = games ?? [];
    const q = searchQuery.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      (g) => g.appTitle.toLowerCase().includes(q) || g.appName.toLowerCase().includes(q),
    );
  }, [games, searchQuery]);

  const focusedGame = useMemo(() => {
    if (filteredGames.length === 0) return null;
    if (focusedAppName) {
      const found = filteredGames.find((g) => g.appName === focusedAppName);
      if (found) return found;
    }
    return filteredGames[0] ?? null;
  }, [filteredGames, focusedAppName]);

  const focusedInstalled = focusedGame
    ? listTab === 0 || installedAppSet.has(focusedGame.appName)
    : false;
  const focusedUpdateInfo = focusedGame ? updatesByApp[focusedGame.appName] : undefined;
  const focusedHasUpdate = Boolean(focusedUpdateInfo?.updateAvailable);
  const focusedTask = focusedGame ? activeTaskByApp[focusedGame.appName] ?? null : null;
  const canDownloadAuth = available && signedIn;
  const canLoadCurrent = available && (listTab === 0 || signedIn);

  // Reset scroll to top when switching tabs
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
    setFocusedAppName(filteredGames[0]?.appName ?? null);
  }, [listTab]);

  // Auto-focus first item in Legendary Actions Drawer on open and restore on close
  useEffect(() => {
    if (menuOpen) {
      const prev =
        document.querySelector<HTMLElement>("[data-mc-focused='true']") ??
        (document.activeElement instanceof HTMLElement ? document.activeElement : null);
      if (prev && !drawerRef.current?.contains(prev)) {
        prevFocusRef.current = prev;
      }
      const raf = requestAnimationFrame(() => {
        const panel = drawerRef.current;
        if (!panel) return;
        const first = panel.querySelector<HTMLElement>("[data-mc-focusable]:not([disabled])");
        if (!first) return;
        document.querySelectorAll("[data-mc-focused='true']").forEach((el) => {
          el.removeAttribute("data-mc-focused");
        });
        first.setAttribute("data-mc-focused", "true");
        first.focus({ preventScroll: true });
      });
      return () => cancelAnimationFrame(raf);
    }

    const prev = prevFocusRef.current;
    prevFocusRef.current = null;
    if (prev && prev.isConnected && prev.hasAttribute("data-mc-focusable")) {
      document.querySelectorAll("[data-mc-focused='true']").forEach((el) => {
        el.removeAttribute("data-mc-focused");
      });
      prev.setAttribute("data-mc-focused", "true");
      prev.focus({ preventScroll: true });
    }
  }, [menuOpen]);

  const handlePrimaryAction = useCallback(
    (game: LegendGame) => {
      const task = activeTaskByApp[game.appName];
      if (task) {
        onOpenDownloads();
        return;
      }
      const isInstalled = listTab === 0 || installedAppSet.has(game.appName);
      const hasUpdate = Boolean(updatesByApp[game.appName]?.updateAvailable);
      if (isInstalled) {
        if (hasUpdate && canDownloadAuth) {
          onStartDownload("update", game);
        } else {
          onCreateLauncher(game);
        }
      } else if (canDownloadAuth) {
        onStartDownload("install", game, installDir || undefined);
      } else {
        onOpenInfo(game);
      }
    },
    [
      activeTaskByApp,
      canDownloadAuth,
      installDir,
      installedAppSet,
      listTab,
      onCreateLauncher,
      onOpenDownloads,
      onOpenInfo,
      onStartDownload,
      updatesByApp,
    ],
  );

  // Handle gamepad action signals
  useEffect(() => {
    if (!tvActionSignal || modalOpen) return;

    if (tvActionSignal.type === "back") {
      if (menuOpen) {
        setMenuOpen(false);
        return;
      }
      if (document.activeElement === searchInputRef.current) {
        searchInputRef.current?.blur();
      }
      return;
    }

    if (tvActionSignal.type === "menu") {
      setMenuOpen((v) => !v);
      return;
    }

    if (menuOpen) return;

    if (tvActionSignal.type === "prev_subtab" || tvActionSignal.type === "next_subtab") {
      onSelectTab(listTab === 0 ? 1 : 0);
    } else if (tvActionSignal.type === "action_x") {
      if (focusedGame) {
        onOpenInfo(focusedGame);
      } else if (canLoadCurrent && !isLoading && !busy) {
        onRefreshList();
      }
    } else if (tvActionSignal.type === "action_y") {
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    }
  }, [tvActionSignal]);

  // Update bottom gamepad HUD prompts
  useEffect(() => {
    if (!onTvHudChange) return;
    if (menuOpen) {
      onTvHudChange([
        { key: "A", label: t("tv.hudSelect") },
        { key: "B", label: t("tv.hudBack") },
      ]);
      return;
    }
    const primaryLabel = focusedTask
      ? t("legendary.openDownloads")
      : focusedGame
        ? focusedInstalled
          ? focusedHasUpdate && canDownloadAuth
            ? t("common.update")
            : t("legendary.createLauncher")
          : t("common.install")
        : t("tv.hudSelect");

    onTvHudChange([
      { key: "A", label: primaryLabel },
      { key: "X", label: focusedGame ? t("legendary.info") : t("legendary.refreshList") },
      { key: "Y", label: t("tv.hudSearch") },
      { key: "MENU", label: t("tv.hudActions") },
      { key: "VIEW", label: t("tv.hudQuickMenu") },
    ]);
  }, [
    canDownloadAuth,
    focusedGame,
    focusedHasUpdate,
    focusedInstalled,
    focusedTask,
    menuOpen,
    onTvHudChange,
    t,
  ]);

  const tabItems: { key: ListTab; label: string }[] = [
    {
      key: 0,
      label:
        installedCount != null
          ? `${t("legendary.installedGames")} (${installedCount})`
          : t("legendary.installedGames"),
    },
    {
      key: 1,
      label:
        libraryCount != null
          ? `${t("legendary.allLibrary")} (${libraryCount})`
          : t("legendary.allLibrary"),
    },
  ];

  const focusedHeroArt = focusedGame?.bannerUrl || focusedGame?.posterUrl || null;
  const destLabel = installDir?.trim() || "~/Games";

  return (
    <div className="mch-tv-catalog">
      {menuOpen && (
        <div
          className="mch-tv-overlay"
          onClick={(e) => {
            if (e.target === e.currentTarget) setMenuOpen(false);
          }}
        >
          <div
            ref={drawerRef}
            className="mch-tv-drawer mc-modal"
            role="dialog"
            aria-label="Legendary"
          >
            <div className="mch-tv-drawer__head">
              <span className="mch-tv-drawer__eyebrow">Legendary · ☰</span>
              <h2 className="mch-tv-drawer__title">
                {signedIn
                  ? t("legendary.signedIn", { account: accountId ?? t("legendary.active") })
                  : t("legendary.notSignedIn")}
              </h2>
            </div>

            <div className="mch-tv-drawer__list">
              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                disabled={busy || !canLoadCurrent || isLoading}
                onClick={() => {
                  setMenuOpen(false);
                  onRefreshList();
                }}
              >
                <span>↻ {t("legendary.refreshList")}</span>
              </button>

              {canDownloadAuth && (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-focusable"
                  data-mc-focusable=""
                  disabled={checkingUpdates}
                  onClick={() => {
                    setMenuOpen(false);
                    onCheckUpdates();
                  }}
                >
                  <span>
                    ↑ {checkingUpdates ? t("legendary.checkingUpdates") : t("legendary.checkUpdates")}
                  </span>
                  {updatesAvailableCount > 0 && (
                    <span className="mch-tv-chip mch-tv-chip--attention">
                      {updatesAvailableCount}
                    </span>
                  )}
                </button>
              )}

              {canDownloadAuth && (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-focusable"
                  data-mc-focusable=""
                  disabled={busy}
                  onClick={() => {
                    setMenuOpen(false);
                    onUploadSaves();
                  }}
                >
                  <span>☁ {t("legendary.uploadSaves")}</span>
                </button>
              )}

              {!available && (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={() => {
                    setMenuOpen(false);
                    onOpenPackages();
                  }}
                >
                  <span>📦 {t("legendary.goToPackages")}</span>
                </button>
              )}

              {!signedIn ? (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-focusable"
                  data-mc-focusable=""
                  disabled={busy || !available}
                  onClick={() => {
                    setMenuOpen(false);
                    onOpenAuthModal();
                  }}
                >
                  <span>🔑 {t("legendary.signIn")}</span>
                </button>
              ) : (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-drawer-btn--danger mch-tv-focusable"
                  data-mc-focusable=""
                  disabled={busy || !available}
                  onClick={() => {
                    setMenuOpen(false);
                    onSignOut();
                  }}
                >
                  <span>⏻ {t("legendary.signOut")}</span>
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      <div className="mch-tv-subbar">
        <div className="mch-tv-subtabs">
          <GamepadGlyph button="LT" />
          {tabItems.map((item) => (
            <button
              key={item.key}
              type="button"
              className={`mch-tv-subtab${item.key === listTab ? " is-active" : ""}`}
              onClick={() => onSelectTab(item.key)}
            >
              {item.label}
            </button>
          ))}
          <GamepadGlyph button="RT" />
        </div>

        <div className="mch-tv-subbar-right">
          {updatesAvailableCount > 0 ? (
            <span className="mch-tv-chip mch-tv-chip--attention">
              {t("legendary.updatesAvailable", { count: updatesAvailableCount })}
            </span>
          ) : signedIn ? (
            <span className="mch-tv-chip mch-tv-chip--positive">
              {accountId ?? t("legendary.active")}
            </span>
          ) : (
            <span className="mch-tv-chip">
              {available ? t("legendary.notSignedIn") : t("legendary.notInstalled")}
            </span>
          )}

          <form
            className="mch-tv-search-pill"
            onSubmit={(e) => {
              e.preventDefault();
              searchInputRef.current?.blur();
            }}
          >
            <GamepadGlyph button="Y" />
            <input
              ref={searchInputRef}
              type="text"
              className="mch-tv-search-pill__input"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t("tv.hudSearch") + " Legendary..."}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.stopPropagation();
                  searchInputRef.current?.blur();
                }
              }}
            />
            {searchQuery && (
              <button
                type="button"
                className="mch-tv-search-pill__clear"
                tabIndex={-1}
                aria-label={t("common.cancel")}
                onClick={() => setSearchQuery("")}
              >
                ✕
              </button>
            )}
          </form>
        </div>
      </div>

      <div className="mch-tv-catalog__body">
        <div className="mch-tv-catalog__left">
          <div ref={scrollRef} className="mch-tv-catalog__scroll">
            {!available ? (
              <div className="mch-tv-catalog__empty">
                <p>{t("legendary.installInPackagesHint")}</p>
                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={onOpenPackages}
                >
                  <GamepadGlyph button="A" />
                  <span>{t("legendary.goToPackages")}</span>
                </button>
              </div>
            ) : isLoading ? (
              <div className="mch-tv-catalog__empty">
                <LoadingState
                  label={
                    listTab === 0 ? t("legendary.loadingInstalled") : t("legendary.loadingLibrary")
                  }
                />
              </div>
            ) : listTab === 1 && !signedIn ? (
              <div className="mch-tv-catalog__empty">
                <p>{t("legendary.signInToViewLibrary")}</p>
                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                  data-mc-focusable=""
                  disabled={busy}
                  onClick={onOpenAuthModal}
                >
                  <GamepadGlyph button="A" />
                  <span>{t("legendary.signIn")}</span>
                </button>
              </div>
            ) : error ? (
              <div className="mch-tv-catalog__empty">
                <p>{t("legendary.loadError", { error })}</p>
                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={onRefreshList}
                >
                  <GamepadGlyph button="A" />
                  <span>{t("legendary.refreshList")}</span>
                </button>
              </div>
            ) : filteredGames.length === 0 ? (
              <div className="mch-tv-catalog__empty">
                <p>
                  {listTab === 0 ? t("legendary.emptyInstalled") : t("legendary.emptyLibrary")}
                </p>
                {listTab === 0 && !signedIn && (
                  <button
                    type="button"
                    className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                    data-mc-focusable=""
                    disabled={busy}
                    onClick={onOpenAuthModal}
                  >
                    <GamepadGlyph button="A" />
                    <span>{t("legendary.signIn")}</span>
                  </button>
                )}
              </div>
            ) : (
              <div className="mch-tv-catalog__grid">
                {filteredGames.map((g) => {
                  const isInstalled = listTab === 0 || installedAppSet.has(g.appName);
                  const updateInfo = updatesByApp[g.appName];
                  const hasUpdate = Boolean(updateInfo?.updateAvailable);
                  const task = activeTaskByApp[g.appName];
                  const artSrc = g.bannerUrl || g.posterUrl || null;
                  const isSelected = focusedGame?.appName === g.appName;

                  return (
                    <button
                      key={g.appName}
                      type="button"
                      className={`mch-tv-card mch-tv-catalog-card mch-tv-focusable${isSelected ? " is-selected" : ""}`}
                      data-mc-focusable=""
                      onFocus={() => setFocusedAppName(g.appName)}
                      onClick={(e) => {
                        if (e.detail > 0) {
                          document.querySelectorAll("[data-mc-focused='true']").forEach((prev) => {
                            if (prev !== e.currentTarget) prev.removeAttribute("data-mc-focused");
                          });
                          e.currentTarget.setAttribute("data-mc-focused", "true");
                          setFocusedAppName(g.appName);
                          return;
                        }
                        handlePrimaryAction(g);
                      }}
                    >
                      <div className="mch-tv-card__art">
                        {artSrc && (
                          <img
                            className="mch-tv-card__img"
                            src={artSrc}
                            alt=""
                            loading="lazy"
                            decoding="async"
                          />
                        )}
                        <div className="mch-tv-card__art-top">
                          {hasUpdate ? (
                            <span className="mch-tv-chip mch-tv-chip--attention">
                              {t("legendary.updateAvailableShort")}
                            </span>
                          ) : isInstalled ? (
                            <span className="mch-tv-chip mch-tv-chip--positive">
                              {t("legendary.installedBadge")}
                            </span>
                          ) : (
                            <span className="mch-tv-card__runner">EPIC</span>
                          )}

                          {task ? (
                            <span className="mch-tv-chip mch-tv-chip--cyan">
                              {Math.round(task.progress * 100)}%
                            </span>
                          ) : updateInfo?.installedVersion ? (
                            <span className="mch-tv-card__runner">
                              v{updateInfo.installedVersion.slice(0, 12)}
                            </span>
                          ) : null}
                        </div>
                        {!artSrc && (
                          <div className="mch-tv-card__emblem">{initialsFor(g.appTitle)}</div>
                        )}
                      </div>

                      <div className="mch-tv-card__body">
                        <div className="mch-tv-card__title">{g.appTitle}</div>
                        <div className="mch-tv-card__sub">
                          <span className="mch-tv-catalog-card__meta">{g.appName}</span>
                          <span
                            className={task || isInstalled ? "mch-tv-card__running" : undefined}
                            style={{ fontFamily: "var(--mc-font-mono)", flexShrink: 0 }}
                          >
                            {task
                              ? `${Math.round(task.progress * 100)}%`
                              : hasUpdate
                                ? "↑"
                                : isInstalled
                                  ? "Ready"
                                  : ""}
                          </span>
                        </div>
                      </div>
                    </button>
                  );
                })}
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
                  />
                )}
                <div className="mch-tv-inspector-hero__scrim" />
                <div className="mch-tv-inspector-hero__content">
                  <div className="mch-tv-inspector-hero__badges">
                    {focusedInstalled ? (
                      <span className="mch-tv-chip mch-tv-chip--positive">
                        {t("legendary.installedBadge")}
                      </span>
                    ) : (
                      <span className="mch-tv-chip mch-tv-chip--accent">Epic Games</span>
                    )}
                    {focusedHasUpdate && (
                      <span className="mch-tv-chip mch-tv-chip--attention">
                        {focusedUpdateInfo?.availableVersion
                          ? t("legendary.updateBadge", {
                              version: focusedUpdateInfo.availableVersion,
                            })
                          : t("legendary.updateAvailableShort")}
                      </span>
                    )}
                  </div>
                  <h2 className="mch-tv-inspector-hero__title">{focusedGame.appTitle}</h2>
                  <p className="mch-tv-inspector-hero__meta">
                    {focusedGame.appName}
                    {focusedUpdateInfo?.installedVersion
                      ? ` · v${focusedUpdateInfo.installedVersion}`
                      : ""}
                  </p>
                </div>
              </div>

              <div className="mch-tv-inspector__section-head">
                <span className="mch-tv-inspector__section-title">{t("tv.gameActions")}</span>
                <span className="mch-tv-inspector__dest" title={destLabel}>
                  {destLabel}
                </span>
              </div>

              <div className="mch-tv-inspector__releases">
                {focusedTask && (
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
                      <span className="mch-tv-release-row__title">
                        {t("legendary.openDownloads")}
                      </span>
                      <span className="mch-tv-chip mch-tv-chip--cyan">→</span>
                    </button>
                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-drawer-btn--danger mch-tv-focusable"
                      data-mc-focusable=""
                      onClick={() => onCancelDownload(focusedTask.id)}
                    >
                      <span className="mch-tv-release-row__title">{t("downloads.cancel")}</span>
                    </button>
                  </div>
                )}

                {!focusedTask && focusedInstalled && (
                  <>
                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      onClick={() => onCreateLauncher(focusedGame)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">
                          {t("legendary.createLauncher")}
                        </div>
                        <div className="mch-tv-release-row__sub">{focusedGame.appName}</div>
                      </div>
                      <span className="mch-tv-chip mch-tv-chip--positive">+</span>
                    </button>

                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      disabled={!canDownloadAuth}
                      onClick={() => onStartDownload("update", focusedGame)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">{t("common.update")}</div>
                        <div className="mch-tv-release-row__sub">
                          {focusedHasUpdate && focusedUpdateInfo?.availableVersion
                            ? focusedUpdateInfo.availableVersion
                            : t("legendary.upToDate")}
                        </div>
                      </div>
                      {focusedHasUpdate && (
                        <span className="mch-tv-chip mch-tv-chip--attention">↑</span>
                      )}
                    </button>

                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      disabled={!available}
                      onClick={() => onStartDownload("verify", focusedGame)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">{t("legendary.verify")}</div>
                      </div>
                    </button>

                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      onClick={() => onOpenInfo(focusedGame)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">{t("legendary.info")}</div>
                      </div>
                    </button>

                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-drawer-btn--danger mch-tv-focusable"
                      data-mc-focusable=""
                      disabled={busy}
                      onClick={() => onUninstall(focusedGame.appName)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div
                          className="mch-tv-release-row__title"
                          style={{ color: "var(--color-red)" }}
                        >
                          {t("common.delete")}
                        </div>
                      </div>
                    </button>
                  </>
                )}

                {!focusedTask && !focusedInstalled && (
                  <>
                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      disabled={!canDownloadAuth}
                      onClick={() =>
                        onStartDownload("install", focusedGame, installDir || undefined)
                      }
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">{t("common.install")}</div>
                        <div className="mch-tv-release-row__sub">{destLabel}</div>
                      </div>
                      <span className="mch-tv-chip mch-tv-chip--accent">↓</span>
                    </button>

                    <button
                      type="button"
                      className="mch-tv-release-row mch-tv-focusable"
                      data-mc-focusable=""
                      onClick={() => onOpenInfo(focusedGame)}
                    >
                      <div className="mch-tv-release-row__info">
                        <div className="mch-tv-release-row__title">{t("legendary.info")}</div>
                      </div>
                    </button>
                  </>
                )}
              </div>

              <div className="mch-tv-inspector__footer">
                {focusedTask ? (
                  <button
                    type="button"
                    className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                    data-mc-focusable=""
                    onClick={onOpenDownloads}
                  >
                    <GamepadGlyph button="A" />
                    <span>{t("legendary.openDownloads")}</span>
                  </button>
                ) : focusedInstalled ? (
                  <button
                    type="button"
                    className={`mch-tv-cta ${focusedHasUpdate && canDownloadAuth ? "mch-tv-cta--accent" : "mch-tv-cta--play"} mch-tv-focusable`}
                    data-mc-focusable=""
                    onClick={() => handlePrimaryAction(focusedGame)}
                  >
                    <GamepadGlyph button="A" />
                    <span>
                      {focusedHasUpdate && canDownloadAuth
                        ? t("common.update")
                        : t("legendary.createLauncher")}
                    </span>
                  </button>
                ) : (
                  <button
                    type="button"
                    className="mch-tv-cta mch-tv-cta--accent mch-tv-focusable"
                    data-mc-focusable=""
                    disabled={!canDownloadAuth}
                    onClick={() =>
                      onStartDownload("install", focusedGame, installDir || undefined)
                    }
                  >
                    <GamepadGlyph button="A" />
                    <span>{t("common.install")}</span>
                  </button>
                )}

                <button
                  type="button"
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={() => setMenuOpen(true)}
                >
                  <GamepadGlyph button="MENU" />
                  <span>{t("tv.hudActions")}</span>
                </button>
              </div>
            </>
          ) : (
            <div className="mch-tv-inspector__hint" style={{ margin: "auto" }}>
              {isLoading
                ? t("shell.busy")
                : listTab === 0
                  ? t("legendary.emptyInstalled")
                  : t("legendary.emptyLibrary")}
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}
