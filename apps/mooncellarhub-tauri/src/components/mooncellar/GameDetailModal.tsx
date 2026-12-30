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
  SectionTitle,
  StatusBadge,
  SubTabs,
} from "../../mooncellar-ui";
import type { DownloadSource, DownloadTask, MatchedRelease, MoonCellarGame } from "../../types";
import { ForumResultsList } from "./ForumResultsList";
import { mooncellarStatusLabel } from "./helpers";
import { TorrentApiResultsList } from "./TorrentApiResultsList";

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
  const [releaseTab, setReleaseTab] = useState(0); // 0 = JSON sources, 1..N = enabled live sources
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

  useEffect(() => {
    setReleaseTab(0);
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
          <div className="mch-mc-detail__header">
            {game.cover && (
              <img src={game.cover} alt="" className="mch-mc-detail__cover" />
            )}
            <div className="mch-mc-detail__meta">
              <div className="mch-mc-detail__meta-top">
                <div className="mch-list-row__sub">
                  {game.releaseYear ? `${game.releaseYear} · ` : ""}
                  {game.slug}
                  {game.steamAppId ? ` · Steam ${game.steamAppId}` : ""}
                </div>
                <div className="mch-mc-detail__chips">
                  {statusKey && (
                    <span className={`mch-mc-chip mch-mc-chip--${statusKey}`}>
                      {mooncellarStatusLabel(statusKey, t)}
                    </span>
                  )}
                  {communityRating != null && (
                    <span className="mch-mc-chip">★ {communityRating.toFixed(1)}</span>
                  )}
                  {userRating != null && (
                    <span className="mch-mc-chip mch-mc-chip--user-rating">★ {userRating}</span>
                  )}
                  <Button kind="ghost" onClick={() => onOpenOnWeb(game.slug)}>
                    {t("mc.openOnSiteShort")} ↗
                  </Button>
                </div>
              </div>
              {game.genres && game.genres.length > 0 && (
                <div className="mch-list-row__sub">{game.genres.join(" · ")}</div>
              )}
              {game.platforms && game.platforms.length > 0 && (
                <div className="mch-mc-platforms">
                  {game.platforms.map((platform) => (
                    <span className="mch-mc-platform-tag" key={platform} title={platform}>
                      {formatPlatformShort(platform)}
                    </span>
                  ))}
                </div>
              )}
              {game.summary && (
                <p className="mc-caption mch-mc-detail__summary">{game.summary}</p>
              )}
            </div>
          </div>

          <div className="mch-field-col">
            <span className="mch-field-label">{t("mc.installDirLabel")}</span>
            <Input
              value={customInstallDir}
              onChange={setCustomInstallDir}
              placeholder={defaultDownloadDir || t("mc.defaultDownloadDirPlaceholder")}
            />
          </div>

          <div className="mc-row mc-row--between">
            <SectionTitle>{t("mc.releasesTitle")}</SectionTitle>
            {liveSources.length > 0 && (
              <SubTabs
                items={[
                  t("mc.sourcesTitle"),
                  ...liveSources.map((s) => s.name || s.location),
                ]}
                current={releaseTab}
                onChange={setReleaseTab}
              />
            )}
          </div>

          {releaseTab === 0 && (
            matchingLoading ? (
              <LoadingState label={t("shell.busy")} />
            ) : releases.length === 0 ? (
              <p className="mc-caption">{t("mc.noReleasesMatched")}</p>
            ) : (
              <div className="mch-list mch-mc-scroll-list">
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

          {liveSources.map((src, idx) =>
            src.kind === "xenforo" ? (
              <ForumResultsList
                key={`${game.id}:${src.id}`}
                source={src}
                game={game}
                active={releaseTab === idx + 1}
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
                active={releaseTab === idx + 1}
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
