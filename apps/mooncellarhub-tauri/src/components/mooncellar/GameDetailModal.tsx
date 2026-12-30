import { useEffect, useMemo, useState } from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { formatPlatformShort } from "../../lib/platforms";
import { invokeOrFallback } from "../../lib/tauri";
import {
  Box,
  Button,
  Input,
  LoadingState,
  Modal,
  ProgressBar,
  StatusBadge,
} from "../../mooncellar-ui";
import type { DownloadSource, DownloadTask, MatchedRelease, MoonCellarGame } from "../../types";
import { ForumResultsList } from "./ForumResultsList";
import { mooncellarStatusLabel } from "./helpers";
import { TorrentApiResultsList } from "./TorrentApiResultsList";

type SelectedPane =
  | { kind: "all" }
  | { kind: "source"; sourceName: string }
  | { kind: "live"; sourceId: string };

export function GameDetailModal({
  game,
  sources,
  defaultDownloadDir,
  downloads,
  statusKey,
  userRating,
  downloadedDir,
  busy,
  onClose,
  onOpenOnWeb,
  onOpenDownloads,
  onCreateLauncher,
  onCancelDownload,
  onRescanDownload,
  onNotify,
}: {
  game: MoonCellarGame | null;
  sources: DownloadSource[];
  defaultDownloadDir?: string | null;
  downloads: DownloadTask[];
  statusKey: string | null;
  userRating?: number | null;
  downloadedDir: string | null;
  busy: boolean;
  onClose: () => void;
  onOpenOnWeb: (slug: string) => void;
  onOpenDownloads: () => void;
  onCreateLauncher: (game: MoonCellarGame, installDir: string) => void;
  onCancelDownload: (id: string) => Promise<void>;
  onRescanDownload: (id: string) => Promise<DownloadTask | null>;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [releases, setReleases] = useState<MatchedRelease[]>([]);
  const [matchingLoading, setMatchingLoading] = useState(false);
  const [selectedPane, setSelectedPane] = useState<SelectedPane>({ kind: "all" });
  const [summaryOpen, setSummaryOpen] = useState(false);
  const [customInstallDir, setCustomInstallDir] = useState("");
  const [startingDownload, setStartingDownload] = useState(false);
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);

  const liveSources = useMemo(
    () =>
      sources.filter(
        (s) => s.enabled && (s.kind === "xenforo" || s.kind === "torrentApi"),
      ),
    [sources],
  );

  const matchedSourceGroups = useMemo(() => {
    const counts = new Map<string, number>();
    for (const item of releases) {
      const key = item.sourceName || item.sourceId;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  }, [releases]);

  const visibleReleases = useMemo(() => {
    if (selectedPane.kind === "source") {
      return releases.filter(
        (item) => (item.sourceName || item.sourceId) === selectedPane.sourceName,
      );
    }
    return releases;
  }, [releases, selectedPane]);

  useEffect(() => {
    setSelectedPane({ kind: "all" });
    setSummaryOpen(false);
    setCustomInstallDir("");
    setActiveTaskId(null);
    setReleases([]);

    if (!game) {
      setMatchingLoading(false);
      return;
    }

    let cancelled = false;
    setMatchingLoading(true);
    void invokeOrFallback<MatchedRelease[]>(
      "mooncellar_match_releases",
      { game },
      () => [],
    )
      .then((matched) => {
        if (!cancelled) setReleases(matched);
      })
      .catch((err) => {
        if (!cancelled) {
          onNotify("MoonCellar", String(err));
          setReleases([]);
        }
      })
      .finally(() => {
        if (!cancelled) setMatchingLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [game, onNotify]);

  const currentTask = useMemo(() => {
    if (!game) return null;
    if (activeTaskId) {
      const exact = downloads.find((d) => d.id === activeTaskId);
      if (exact) return exact;
    }
    return downloads.find((d) => d.gameSlug === game.slug) ?? null;
  }, [activeTaskId, downloads, game]);

  const activeForGame = currentTask !== null && isActiveDownload(currentTask);

  const startJsonDownload = async (
    uri: string,
    releaseTitle: string,
    hint?: string,
    headers?: Record<string, string>,
  ) => {
    if (!game) return;
    setStartingDownload(true);
    try {
      const task = await invokeOrFallback<DownloadTask>(
        "mooncellar_start_download",
        {
          gameId: game.id,
          gameSlug: game.slug,
          gameName: game.name,
          gameCover: game.cover ?? null,
          releaseTitle,
          uri,
          destDir: customInstallDir.trim() || null,
          executableHint: hint ?? null,
          headers: headers ?? null,
        },
        () => ({
          id: "mock",
          gameSlug: game.slug,
          gameName: game.name,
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
          : t("downloads.started", { name: game.name }),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setStartingDownload(false);
    }
  };

  const communityRating = game ? (game.rating ?? game.averageRating) : null;

  return (
    <Modal
      open={Boolean(game)}
      title={game?.name ?? ""}
      size="wide"
      onClose={() => {
        if (!startingDownload) onClose();
      }}
      footer={
        game && (
          <div className="mch-modal-footer-row">
            <div className="mc-row">
              <Button kind="ghost" onClick={() => onOpenOnWeb(game.slug)}>
                {t("mc.openOnSite")}
              </Button>
              <Button
                kind={downloadedDir ? "accent" : "ghost"}
                disabled={!downloadedDir || startingDownload || busy}
                title={
                  downloadedDir
                    ? t("mc.createLauncherFromDownload")
                    : t("mc.notDownloadedHint")
                }
                onClick={() => {
                  if (!downloadedDir) return;
                  onClose();
                  onCreateLauncher(game, downloadedDir);
                }}
              >
                {t("mc.createLauncherDirect")}
              </Button>
            </div>
            <Button kind="ghost" disabled={startingDownload} onClick={onClose}>
              {t("common.close")}
            </Button>
          </div>
        )
      }
    >
      {game && (
        <div className="mch-mc-detail">
          <div className="mch-mc-detail__topbar">
            {game.cover && (
              <img src={game.cover} alt="" className="mch-mc-detail__cover" />
            )}
            <div className="mch-mc-detail__meta">
              <div className="mch-mc-detail__chips">
                {game.releaseYear && <span className="mch-mc-chip">{game.releaseYear}</span>}
                {communityRating != null && (
                  <span className="mch-mc-chip">★ {communityRating.toFixed(1)}</span>
                )}
                {userRating != null && (
                  <span className="mch-mc-chip mch-mc-chip--user-rating">★ {userRating}</span>
                )}
                {statusKey && (
                  <span className={`mch-mc-chip mch-mc-chip--${statusKey}`}>
                    {mooncellarStatusLabel(statusKey, t)}
                  </span>
                )}
                {game.platforms &&
                  game.platforms.slice(0, 5).map((platform) => (
                    <span className="mch-mc-platform-tag" key={platform} title={platform}>
                      {formatPlatformShort(platform)}
                    </span>
                  ))}
              </div>
              <div className="mch-mc-detail__subline">
                {game.genres && game.genres.length > 0 && (
                  <span className="mch-list-row__sub mch-mc-detail__genres">
                    {game.genres.join(" · ")}
                  </span>
                )}
                {game.summary && (
                  <button
                    type="button"
                    className="mch-mc-summary-toggle"
                    onClick={() => setSummaryOpen((v) => !v)}
                  >
                    {t("mc.detailsToggle")} {summaryOpen ? "▴" : "▾"}
                  </button>
                )}
              </div>
            </div>
            <div className="mch-mc-detail__install">
              <span className="mch-field-label">{t("mc.installDirLabel")}</span>
              <Input
                value={customInstallDir}
                onChange={setCustomInstallDir}
                placeholder={defaultDownloadDir || t("mc.defaultDownloadDirPlaceholder")}
              />
            </div>
          </div>

          {summaryOpen && game.summary && (
            <p className="mc-caption mch-mc-detail__summary">{game.summary}</p>
          )}

          <div className="mch-mc-workspace">
            <aside className="mch-mc-source-rail" aria-label={t("mc.sourcesTitle")}>
              <span className="mch-mc-source-rail__heading">{t("mc.sourcesTitle")}</span>
              <button
                type="button"
                data-mc-focusable=""
                className={`mch-mc-source-tab${selectedPane.kind === "all" ? " mch-mc-source-tab--active" : ""}`}
                onClick={() => setSelectedPane({ kind: "all" })}
              >
                <span className="mch-mc-source-tab__name">{t("mc.allSources")}</span>
                <span className="mch-mc-source-tab__count">{releases.length}</span>
              </button>

              {matchedSourceGroups.map((group) => {
                const isActive =
                  selectedPane.kind === "source" && selectedPane.sourceName === group.name;
                return (
                  <button
                    key={group.name}
                    type="button"
                    data-mc-focusable=""
                    className={`mch-mc-source-tab${isActive ? " mch-mc-source-tab--active" : ""}`}
                    title={group.name}
                    onClick={() => setSelectedPane({ kind: "source", sourceName: group.name })}
                  >
                    <span className="mch-mc-source-tab__name">{group.name}</span>
                    <span className="mch-mc-source-tab__count">{group.count}</span>
                  </button>
                );
              })}

              {liveSources.length > 0 && (
                <>
                  <div className="mch-mc-source-rail__divider" />
                  <span className="mch-mc-source-rail__heading">{t("mc.liveProviders")}</span>
                  {liveSources.map((src) => {
                    const isActive =
                      selectedPane.kind === "live" && selectedPane.sourceId === src.id;
                    const label = src.name || src.location;
                    return (
                      <button
                        key={src.id}
                        type="button"
                        data-mc-focusable=""
                        className={`mch-mc-source-tab${isActive ? " mch-mc-source-tab--active" : ""}`}
                        title={label}
                        onClick={() => setSelectedPane({ kind: "live", sourceId: src.id })}
                      >
                        <span className="mch-mc-source-tab__name">{label}</span>
                        <span className="mch-mc-source-tab__count">{t("mc.sourceLive")}</span>
                      </button>
                    );
                  })}
                </>
              )}
            </aside>

            <div className="mch-mc-results-pane">
              {selectedPane.kind !== "live" && (
                matchingLoading ? (
                  <LoadingState label={t("shell.busy")} />
                ) : visibleReleases.length === 0 ? (
                  <p className="mc-caption">{t("mc.noReleasesMatched")}</p>
                ) : (
                  <div className="mch-list">
                    {visibleReleases.map((item, idx) => (
                      <div className="mch-list-row mch-mc-release-row" key={`${item.sourceId}-${idx}`}>
                        <div className="mch-list-row__main">
                          <span className="mch-list-row__title">{item.release.title}</span>
                          <span className="mch-list-row__sub">
                            {item.sourceName}
                            {item.release.fileSize ? ` · ${item.release.fileSize}` : ""}
                            {item.release.uploadDate ? ` · ${item.release.uploadDate}` : ""}
                          </span>
                        </div>
                        <div className="mc-row mch-mc-release-actions">
                          {item.release.uris.slice(0, 2).map((uri, uIdx) => {
                            const isMagnet =
                              uri.toLowerCase().startsWith("magnet:") ||
                              uri.toLowerCase().includes(".torrent");
                            return (
                              <Button
                                key={uIdx}
                                kind="accent"
                                disabled={startingDownload || activeForGame || busy}
                                onClick={() =>
                                  void startJsonDownload(
                                    uri,
                                    item.release.title,
                                    item.release.executableHint,
                                    item.headers ?? item.release.headers,
                                  )
                                }
                              >
                                {activeForGame
                                  ? t("mc.downloading")
                                  : isMagnet
                                    ? "Torrent"
                                    : "HTTP"}
                              </Button>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                  </div>
                )
              )}

              {liveSources.map((src) =>
                src.kind === "xenforo" ? (
                  <ForumResultsList
                    key={`${game.id}:${src.id}`}
                    source={src}
                    game={game}
                    active={selectedPane.kind === "live" && selectedPane.sourceId === src.id}
                    customInstallDir={customInstallDir}
                    activeForGame={activeForGame}
                    startingDownload={startingDownload}
                    busy={busy}
                    onStartingDownloadChange={setStartingDownload}
                    onDownloadStarted={setActiveTaskId}
                    onNotify={onNotify}
                  />
                ) : (
                  <TorrentApiResultsList
                    key={`${game.id}:${src.id}`}
                    source={src}
                    game={game}
                    active={selectedPane.kind === "live" && selectedPane.sourceId === src.id}
                    customInstallDir={customInstallDir}
                    activeForGame={activeForGame}
                    startingDownload={startingDownload}
                    busy={busy}
                    onStartingDownloadChange={setStartingDownload}
                    onDownloadStarted={setActiveTaskId}
                    onNotify={onNotify}
                  />
                ),
              )}
            </div>
          </div>

          {currentTask && (
            <Box>
              <div className="mc-row mc-row--between">
                <StatusBadge
                  tone={
                    currentTask.status === "completed"
                      ? "positive"
                      : currentTask.status === "failed"
                        ? "negative"
                        : activeForGame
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
                  {activeForGame && (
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
                      onClose();
                      onOpenDownloads();
                    }}
                  >
                    {t("downloads.openPage")}
                  </Button>
                  {!activeForGame && (
                    <Button
                      kind="ghost"
                      onClick={() => void onRescanDownload(currentTask.id)}
                    >
                      {t("mc.rescanFolder")}
                    </Button>
                  )}
                </div>
              </div>

              {activeForGame && (
                <div className="mch-download-card__progress">
                  <ProgressBar fraction={currentTask.progress} />
                  <div className="mch-download-card__stats">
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

              {currentTask.message && <p className="mc-caption">{currentTask.message}</p>}

              {(currentTask.status === "completed" || currentTask.status === "handedOff") &&
                currentTask.installDir && (
                  <span className="mc-caption mch-download-card__dir">
                    {currentTask.installDir}
                  </span>
                )}
            </Box>
          )}
        </div>
      )}
    </Modal>
  );
}
