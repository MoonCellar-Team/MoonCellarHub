import { useCallback, useEffect, useRef, useState } from "react";
import { formatBytes } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { invokeOrFallback } from "../../lib/tauri";
import { Button, LoadingState } from "../../mooncellar-ui";
import type {
  DownloadSource,
  DownloadTask,
  MoonCellarGame,
  TorrentApiItem,
} from "../../types";

export function TorrentApiResultsList({
  source,
  game,
  active,
  customInstallDir,
  activeForGame,
  startingDownload,
  busy,
  onStartingDownloadChange,
  onDownloadStarted,
  onNotify,
}: {
  source: DownloadSource;
  game: MoonCellarGame;
  active: boolean;
  customInstallDir: string;
  activeForGame: boolean;
  startingDownload: boolean;
  busy: boolean;
  onStartingDownloadChange: (starting: boolean) => void;
  onDownloadStarted: (taskId: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<TorrentApiItem[]>([]);
  const [searched, setSearched] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;
  const inFlightRef = useRef(false);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const sourceLabel = source.name || source.location;

  const search = useCallback(
    async (refresh = false) => {
      if (inFlightRef.current) return;
      inFlightRef.current = true;
      setSearched(true);
      setLoading(true);
      setError(null);
      try {
        const items = await invokeOrFallback<TorrentApiItem[]>(
          "torrent_api_search",
          { baseUrl: source.location, query: game.name, refresh },
          () => [],
        );
        if (!mountedRef.current) return;
        setResults(items);
      } catch (err) {
        if (!mountedRef.current) return;
        const message = String(err);
        setResults([]);
        setError(message);
        onNotifyRef.current(sourceLabel, message);
      } finally {
        inFlightRef.current = false;
        if (mountedRef.current) {
          setLoading(false);
        }
      }
    },
    [source.location, sourceLabel, game.name],
  );

  useEffect(() => {
    if (active && !searched && !loading) {
      void search(false);
    }
  }, [active, searched, loading, search]);

  const startDownload = async (torrent: TorrentApiItem) => {
    onStartingDownloadChange(true);
    try {
      const task = await invokeOrFallback<DownloadTask | null>(
        "torrent_api_start_download",
        {
          baseUrl: source.location,
          gameId: game.id,
          gameSlug: game.slug,
          gameName: game.name,
          gameCover: game.cover ?? null,
          releaseTitle: torrent.title,
          torrentId: torrent.id,
          destDir: customInstallDir.trim() || null,
        },
        () => null,
      );
      if (task) {
        onDownloadStarted(task.id);
        onNotify(
          sourceLabel,
          task.status === "handedOff"
            ? t("mc.downloadHandedOff")
            : t("downloads.started", { name: game.name }),
        );
      }
    } catch (err) {
      onNotify(sourceLabel, String(err));
    } finally {
      onStartingDownloadChange(false);
    }
  };

  if (!active) return null;

  return (
    <>
      <div className="mc-row">
        <Button kind="ghost" disabled={loading || busy} onClick={() => void search(true)}>
          {loading ? t("shell.busy") : t("liveTorrent.search")}
        </Button>
      </div>
      {loading ? (
        <LoadingState label={t("shell.busy")} />
      ) : error ? (
        <p className="mc-caption">{error}</p>
      ) : results.length === 0 ? (
        <p className="mc-caption">{t("liveTorrent.noResults")}</p>
      ) : (
        <div className="mch-list mch-mc-scroll-list mch-mc-scroll-list--md">
          {results.map((tor) => (
            <div className="mch-list-row" key={tor.id}>
              <div className="mch-list-row__main">
                <span className="mch-list-row__title">{tor.title}</span>
                <span className="mch-list-row__sub">
                  {tor.sizeBytes ? formatBytes(tor.sizeBytes) : ""}
                  {tor.seeders !== null && tor.seeders !== undefined ? ` · S:${tor.seeders}` : ""}
                  {tor.leechers !== null && tor.leechers !== undefined ? ` / L:${tor.leechers}` : ""}
                </span>
              </div>
              <Button
                kind="accent"
                disabled={startingDownload || activeForGame || busy}
                onClick={() => void startDownload(tor)}
              >
                {t("liveTorrent.downloadTorrent")}
              </Button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
