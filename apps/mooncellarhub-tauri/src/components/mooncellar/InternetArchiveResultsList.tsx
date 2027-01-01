import { useCallback, useEffect, useRef, useState } from "react";
import { formatBytes } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { invokeOrFallback } from "../../lib/tauri";
import { Button, LoadingState } from "../../mooncellar-ui";
import type {
  DownloadSource,
  DownloadTask,
  IaFile,
  IaItemMetadata,
  IaSearchItem,
  MoonCellarGame,
} from "../../types";
import { openExternalUrl } from "./helpers";

export function InternetArchiveResultsList({
  source,
  game,
  active,
  tvMode = false,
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
  tvMode?: boolean;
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
  const [results, setResults] = useState<IaSearchItem[]>([]);
  const [searched, setSearched] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [filesLoadingId, setFilesLoadingId] = useState<string | null>(null);
  const [filesByItem, setFilesByItem] = useState<Record<string, IaItemMetadata>>({});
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
        const items = await invokeOrFallback<IaSearchItem[]>(
          "internet_archive_search",
          { location: source.location, query: game.name, refresh },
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

  const loadItemFiles = async (identifier: string) => {
    if (filesByItem[identifier]) {
      setFilesByItem((prev) => {
        const next = { ...prev };
        delete next[identifier];
        return next;
      });
      return;
    }
    setFilesLoadingId(identifier);
    try {
      const meta = await invokeOrFallback<IaItemMetadata | null>(
        "internet_archive_item_files",
        { identifier, refresh: false },
        () => null,
      );
      if (meta && mountedRef.current) {
        setFilesByItem((prev) => ({ ...prev, [identifier]: meta }));
      }
    } catch (err) {
      onNotify(sourceLabel, String(err));
    } finally {
      if (mountedRef.current) {
        setFilesLoadingId(null);
      }
    }
  };

  const startDownload = async (item: IaSearchItem, file: IaFile) => {
    onStartingDownloadChange(true);
    try {
      const task = await invokeOrFallback<DownloadTask | null>(
        "internet_archive_start_download",
        {
          gameId: game.id,
          gameSlug: game.slug,
          gameName: game.name,
          gameCover: game.cover ?? null,
          releaseTitle: `${item.title} — ${file.name}`,
          fileUrl: file.url,
          destDir: customInstallDir.trim() || null,
        },
        () => null,
      );
      if (task) {
        onDownloadStarted(task.id);
        onNotify(sourceLabel, t("downloads.started", { name: game.name }));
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
      <div className="mc-row" style={{ marginBottom: "var(--gap-x2)" }}>
        <Button
          kind="ghost"
          disabled={loading || busy}
          onClick={() => void search(true)}
        >
          {loading ? t("shell.busy") : t("liveArchive.search")}
        </Button>
      </div>
      {loading ? (
        <LoadingState label={t("shell.busy")} />
      ) : error ? (
        <p className="mc-caption">{error}</p>
      ) : results.length === 0 ? (
        <p className="mc-caption">{t("liveArchive.noResults")}</p>
      ) : (
        <div
          className={
            tvMode
              ? "mch-tv-releases__list"
              : "mch-list mch-mc-scroll-list mch-mc-scroll-list--lg"
          }
        >
          {results.map((item) => {
            const loaded = filesByItem[item.identifier];
            const isLoadingFiles = filesLoadingId === item.identifier;
            return (
              <div key={item.identifier} className="mch-forum-thread">
                <div className="mch-list-row mch-forum-thread__row">
                  <div className="mch-list-row__main">
                    <span className="mch-list-row__title">{item.title}</span>
                    <span className="mch-list-row__sub">
                      {item.identifier}
                      {item.sizeBytes ? ` · ${formatBytes(item.sizeBytes)}` : ""}
                      {item.date ? ` · ${item.date}` : ""}
                      {item.downloads != null ? ` · ↓ ${item.downloads}` : ""}
                    </span>
                  </div>
                  <div className="mc-row">
                    <Button
                      kind="ghost"
                      onClick={() => void openExternalUrl(item.detailsUrl)}
                    >
                      {t("liveForum.openBrowser")}
                    </Button>
                    <Button
                      kind="accent"
                      disabled={isLoadingFiles || busy}
                      onClick={() => void loadItemFiles(item.identifier)}
                    >
                      {isLoadingFiles
                        ? t("shell.busy")
                        : loaded
                          ? t("liveArchive.hideFiles")
                          : t("liveArchive.loadFiles")}
                    </Button>
                  </div>
                </div>

                {loaded && (
                  <div className="mch-forum-builds">
                    {loaded.files.length === 0 ? (
                      <p className="mc-caption">{t("liveArchive.noFiles")}</p>
                    ) : (
                      loaded.files.map((file) => (
                        <div key={file.name} className="mch-list-row">
                          <div className="mch-list-row__main">
                            <span className="mch-list-row__title">{file.name}</span>
                            <span className="mch-list-row__sub">
                              {file.sizeLabel ?? (file.sizeBytes ? formatBytes(file.sizeBytes) : "")}
                              {file.format ? ` · ${file.format}` : ""}
                              {file.mtime ? ` · ${file.mtime}` : ""}
                              {file.md5 ? ` · md5:${file.md5.slice(0, 8)}` : ""}
                            </span>
                          </div>
                          <Button
                            kind="accent"
                            disabled={startingDownload || activeForGame || busy}
                            onClick={() => void startDownload(item, file)}
                          >
                            {activeForGame ? t("mc.downloading") : t("liveForum.download")}
                          </Button>
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
