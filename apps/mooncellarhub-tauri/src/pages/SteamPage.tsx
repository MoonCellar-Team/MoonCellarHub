import { useCallback, useEffect, useMemo, useState } from "react";
import { CodeBox } from "../components/CodeBox";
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
  SectionTitle,
  Select,
  StatusBadge,
  SubTabs,
  ToggleSwitch,
} from "../mooncellar-ui";
import {
  buildSettingValue,
  extractSettingInput,
  isSettingAllowedFor,
  isSettingInputBased,
  parseMarkup,
  type DownloadTask,
  type Launcher,
  type LauncherSetting,
  type SettingGroup,
  type SteamLibraryGame,
  type SteamLibrarySnapshot,
  type SystemInfo,
} from "../types";

type SteamSubTab = 0 | 1 | 2;

export function SteamPage({
  system,
  catalog,
  launchers,
  downloads,
  mooncellarWebUrl,
  onCopy,
  onOpenDownloads,
  onOpenLaunchers,
  onRefreshState,
  onNotify,
}: {
  system: SystemInfo;
  catalog: SettingGroup[];
  launchers: Launcher[];
  downloads: DownloadTask[];
  mooncellarWebUrl: string;
  onCopy: (text: string) => void;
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
  const [selectedGame, setSelectedGame] = useState<SteamLibraryGame | null>(null);
  const [creatingAppId, setCreatingAppId] = useState<number | null>(null);

  // Launch Options Builder state (preserved in the 3rd subtab)
  const [selectedOpts, setSelectedOpts] = useState<LauncherSetting[]>([]);
  const [launchLine, setLaunchLine] = useState("%command%");
  const [optFilter, setOptFilter] = useState("");
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({});
  const [selectedGameId, setSelectedGameId] = useState<string>("");

  const loadLibrary = useCallback(async () => {
    setLoading(true);
    try {
      const res = await invokeOrFallback<SteamLibrarySnapshot>(
        "steam_get_library",
        undefined,
        () => ({
          steamAvailable: system.tools.steam,
          isFlatpak: false,
          mooncellarLinked: false,
          games: [],
        }),
      );
      setSnapshot(res);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setLoading(false);
    }
  }, [onNotify, system.tools.steam, t]);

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

  useEffect(() => {
    invokeOrFallback<string>("preview_steam_options", { selected: selectedOpts }, () => {
      const prefix = selectedOpts.map((s) => s.value).filter(Boolean).join(" ");
      return prefix ? `${prefix} %command%` : "%command%";
    }).then(setLaunchLine);
  }, [selectedOpts]);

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

  const visibleGames = useMemo(() => {
    const base = subTab === 0 ? installedGames : allGames;
    const needle = query.trim().toLowerCase();
    if (!needle) return base;
    return base.filter(
      (g) =>
        g.name.toLowerCase().includes(needle) ||
        String(g.appId).includes(needle) ||
        g.genres.some((genre) => genre.toLowerCase().includes(needle)),
    );
  }, [allGames, installedGames, query, subTab]);

  // Keep selectedGame synchronized with refreshed snapshot.
  const currentModalGame = useMemo(() => {
    if (!selectedGame) return null;
    return allGames.find((g) => g.appId === selectedGame.appId) ?? selectedGame;
  }, [allGames, selectedGame]);

  const handleInstall = async (game: SteamLibraryGame) => {
    try {
      await invokeOrFallback("steam_install_game", { appId: game.appId }, () => {});
      onNotify("Steam", t("steam.installOpened", { name: game.name }));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    }
  };

  const handleUninstall = async (game: SteamLibraryGame) => {
    try {
      await invokeOrFallback("steam_uninstall_game", { appId: game.appId }, () => {});
      onNotify("Steam", t("steam.uninstallOpened", { name: game.name }));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    }
  };

  const handleValidate = async (game: SteamLibraryGame) => {
    try {
      await invokeOrFallback("steam_validate_game", { appId: game.appId }, () => {});
      onNotify("Steam", t("steam.validateOpened", { name: game.name }));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    }
  };

  const handleCreateLauncher = async (game: SteamLibraryGame) => {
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
      onRefreshState();
      onNotify("Steam", t("steam.launcherCreated", { name: created }));
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setCreatingAppId(null);
    }
  };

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

  // Launch Options Builder helpers
  const getOptValue = (name: string) => selectedOpts.find((s) => s.name === name)?.value ?? "";
  const setOptValue = (name: string, value: string) => {
    setSelectedOpts((prev) => {
      const rest = prev.filter((s) => s.name !== name);
      return value.trim() ? [...rest, { name, value }] : rest;
    });
  };
  const selectedWineGame = system.steamWine.find((g) => g.appid === selectedGameId);

  const modalDownload = currentModalGame
    ? activeDownloadByApp.get(currentModalGame.appId) ?? null
    : null;
  const modalLauncher = currentModalGame
    ? steamLaunchersByApp.get(currentModalGame.appId) ?? null
    : null;

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between" style={{ gap: "12px", flexWrap: "wrap" }}>
          <SubTabs
            items={[
              t("steam.tabInstalled", { count: installedGames.length }),
              t("steam.tabAll", { count: allGames.length }),
              t("steam.tabLaunchOptions"),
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

        {subTab !== 2 ? (
          <>
            <div
              className="mc-row mc-row--between"
              style={{ marginTop: "14px", gap: "10px", flexWrap: "wrap" }}
            >
              <Input
                value={query}
                onChange={setQuery}
                placeholder={t("steam.searchGamesPlaceholder")}
              />
              <div className="mc-row" style={{ gap: "8px" }}>
                <Button kind="ghost" onClick={() => void loadLibrary()} disabled={loading}>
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
              <div className="mch-mc-grid" style={{ marginTop: "16px" }}>
                {visibleGames.map((game) => {
                  const dl = activeDownloadByApp.get(game.appId);
                  const hasLauncher = steamLaunchersByApp.has(game.appId);
                  const pct = dl ? Math.round(Math.max(0, Math.min(1, dl.progress)) * 100) : 0;
                  const isStaging = dl?.status === "extracting";
                  const isPaused = dl?.status === "queued";

                  return (
                    <div
                      key={game.appId}
                      role="button"
                      tabIndex={0}
                      className={`mch-mc-card${!game.installed && !dl ? " mch-steam-card--dim" : ""}${dl ? " mch-steam-card--downloading" : ""}`}
                      onClick={() => setSelectedGame(game)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          setSelectedGame(game);
                        }
                      }}
                    >
                      <div className="mch-mc-card__cover">
                        {game.cover ? (
                          <img src={game.cover} alt={game.name} loading="lazy" />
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
                            <div className="mch-steam-card__btn-row">
                              {hasLauncher ? (
                                <Button kind="ghost" onClick={onOpenLaunchers}>
                                  {t("steam.statusInLaunchers")}
                                </Button>
                              ) : (
                                <Button
                                  kind="accent"
                                  disabled={creatingAppId === game.appId}
                                  onClick={() => void handleCreateLauncher(game)}
                                >
                                  {t("steam.createLauncherBtn")}
                                </Button>
                              )}
                              <Button
                                kind="danger"
                                title={t("steam.deleteBtn")}
                                onClick={() => void handleUninstall(game)}
                              >
                                ✕
                              </Button>
                            </div>
                          ) : (
                            <Button kind="ghost" onClick={() => void handleInstall(game)}>
                              ↓ {t("steam.downloadBtn")}
                            </Button>
                          )}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </>
        ) : (
          /* Launch Options Builder (3rd subtab) */
          <div style={{ marginTop: "16px" }}>
            <p className="mc-caption">
              {t("steam.captionPrefix")}
              <code>%command%</code>
              {t("steam.captionSuffix")}
            </p>

            <CodeBox value={launchLine} onCopy={onCopy} copyLabel={t("common.copy")} />

            <div className="mc-row" style={{ marginTop: "10px" }}>
              <Button
                kind="ghost"
                onClick={() => setSelectedOpts([])}
                disabled={selectedOpts.length === 0}
              >
                {t("steam.resetSelection", { count: selectedOpts.length })}
              </Button>
            </div>

            <div className="mc-row mc-row--between" style={{ marginTop: "14px" }}>
              <SectionTitle>{t("steam.optionsTitle", { count: selectedOpts.length })}</SectionTitle>
              <Input
                value={optFilter}
                onChange={setOptFilter}
                placeholder={t("steam.searchPlaceholder")}
              />
            </div>

            {catalog.length === 0 ? (
              <p className="mc-caption">{t("steam.emptyCatalog")}</p>
            ) : (
              catalog.map((group) => {
                const needle = optFilter.trim().toLowerCase();
                const items = group.settings.filter((s) => {
                  if (!isSettingAllowedFor(s, "steam")) return false;
                  if (!needle) return true;
                  return (
                    s.name.toLowerCase().includes(needle) ||
                    s.text.toLowerCase().includes(needle)
                  );
                });
                if (items.length === 0) return null;
                const activeCount = items.filter((s) => getOptValue(s.name).trim() !== "").length;
                const isOpen = openGroups[group.name] ?? (needle.length > 0 || activeCount > 0);
                return (
                  <div className="mch-list" key={group.name}>
                    <button
                      type="button"
                      data-mc-focusable=""
                      aria-expanded={isOpen}
                      className={`mch-category-toggle${isOpen ? " mch-category-toggle--open" : ""}`}
                      onClick={() =>
                        setOpenGroups((prev) => ({ ...prev, [group.name]: !isOpen }))
                      }
                    >
                      <span>{group.name}</span>
                      <span className="mch-category-toggle__meta">
                        <span>
                          {activeCount > 0 ? `${activeCount} / ${items.length}` : items.length}
                        </span>
                        <span className="mch-category-toggle__chevron" aria-hidden="true">
                          ▾
                        </span>
                      </span>
                    </button>
                    {isOpen &&
                      items.map((def) => {
                        const current = getOptValue(def.name);
                        const active = current.trim() !== "";
                        const inputBased = isSettingInputBased(def);
                        return (
                          <div className="mch-list-row" key={def.name}>
                            <div className="mch-list-row__main">
                              <ToggleSwitch
                                label={def.name}
                                checked={active}
                                onChange={(checked) =>
                                  setOptValue(def.name, checked ? buildSettingValue(def) : "")
                                }
                              />
                              {def.text && (
                                <span className="mc-caption">
                                  {parseMarkup(def.text).map((span, idx) => (
                                    <span
                                      key={idx}
                                      className={
                                        span.tone === "cyan"
                                          ? "mch-cyan"
                                          : span.tone === "green"
                                            ? "mch-green"
                                            : undefined
                                      }
                                    >
                                      {span.text}
                                    </span>
                                  ))}
                                </span>
                              )}
                            </div>
                            {active && inputBased && (
                              <Input
                                value={extractSettingInput(def, current)}
                                placeholder={def.defaultValue || t("common.valuePlaceholder")}
                                onChange={(raw) =>
                                  setOptValue(def.name, buildSettingValue(def, raw))
                                }
                              />
                            )}
                          </div>
                        );
                      })}
                  </div>
                );
              })
            )}

            <div style={{ marginTop: "18px" }}>
              <SectionTitle>
                {t("steam.libraryTitle", {
                  wineCount: system.steamWine.length,
                  nativeCount: system.steamNative.length,
                })}
              </SectionTitle>
              <div className="mc-row" style={{ marginTop: "8px" }}>
                <StatusBadge tone="neutral">
                  GPU: {system.gpu || t("steam.gpuUnknown")}
                </StatusBadge>
                <StatusBadge tone="neutral">
                  {t("steam.protonBuildsCount", { count: system.protonBuilds.length })}
                </StatusBadge>
              </div>
              {system.steamWine.length > 0 && (
                <div className="mch-field-col" style={{ marginTop: "10px" }}>
                  <span className="mc-caption">{t("steam.selectGameLabel")}</span>
                  <div className="mc-row">
                    <Select
                      value={selectedGameId}
                      onChange={setSelectedGameId}
                      placeholder={t("steam.selectGamePlaceholder")}
                      options={system.steamWine.map((g) => ({
                        value: g.appid,
                        label: `${g.name} (${g.appid})`,
                      }))}
                    />
                    {selectedWineGame && (
                      <Button onClick={() => onCopy(selectedWineGame.prefix)}>
                        {t("steam.copyPrefix")}
                      </Button>
                    )}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}
      </Box>

      {/* Steam Game Detail Modal */}
      <Modal
        open={Boolean(currentModalGame)}
        onClose={() => setSelectedGame(null)}
        title={currentModalGame?.name ?? ""}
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

            <div className="mc-row mc-row--between" style={{ gap: "8px", flexWrap: "wrap" }}>
              <div className="mc-row" style={{ gap: "8px", flexWrap: "wrap" }}>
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
          </div>
        )}
      </Modal>
    </>
  );
}
