import { useCallback, useEffect, useState } from "react";
import { formatBytes } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { invokeOrFallback } from "../../lib/tauri";
import { Button, LoadingState } from "../../mooncellar-ui";
import type { DownloadTask, MoonCellarGame, RpdlTorrent } from "../../types";

export function RpdlResultsList({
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
  const [results, setResults] = useState<RpdlTorrent[]>([]);
  const [searched, setSearched] = useState(false);

  useEffect(() => {
    setResults([]);
    setSearched(false);
  }, [game.id]);

  const search = useCallback(
    async (refresh = false) => {
      setLoading(true);
      try {
        const items = await invokeOrFallback<RpdlTorrent[]>(
          "rpdl_search",
          { query: game.name, refresh },
          () => [],
        );
        setResults(items);
        setSearched(true);
      } catch (err) {
        onNotify(t("rpdl.tab"), String(err));
      } finally {
        setLoading(false);
      }
    },
    [game.name, onNotify, t],
  );

  useEffect(() => {
    if (active && !searched && !loading) {
      void search(false);
    }
  }, [active, searched, loading, search]);

  const startDownload = async (torrent: RpdlTorrent) => {
    onStartingDownloadChange(true);
    try {
      const task = await invokeOrFallback<DownloadTask | null>(
        "rpdl_start_download",
        {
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
          t("rpdl.tab"),
          task.status === "handedOff"
            ? t("mc.downloadHandedOff")
            : t("downloads.started", { name: game.name }),
        );
      }
    } catch (err) {
      onNotify(t("rpdl.tab"), String(err));
    } finally {
      onStartingDownloadChange(false);
    }
  };

  if (!active) return null;

  return (
    <>
      <div className="mc-row">
        <Button kind="ghost" disabled={loading || busy} onClick={() => void search(true)}>
          {loading ? t("shell.busy") : t("rpdl.search")}
        </Button>
      </div>
      {loading ? (
        <LoadingState label={t("shell.busy")} />
      ) : results.length === 0 ? (
        <p className="mc-caption">{t("rpdl.noResults")}</p>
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
                {t("rpdl.downloadTorrent")}
              </Button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
