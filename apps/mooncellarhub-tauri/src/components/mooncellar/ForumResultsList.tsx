import { useCallback, useEffect, useRef, useState } from "react";
import { useI18n } from "../../lib/i18n";
import { invokeOrFallback } from "../../lib/tauri";
import { Button, LoadingState, StatusBadge } from "../../mooncellar-ui";
import type {
  DownloadSource,
  DownloadTask,
  ForumSearchItem,
  ForumThreadBuilds,
  MoonCellarGame,
} from "../../types";
import { openExternalUrl } from "./helpers";

export function ForumResultsList({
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
  const [results, setResults] = useState<ForumSearchItem[]>([]);
  const [searched, setSearched] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [buildsLoading, setBuildsLoading] = useState<number | null>(null);
  const [buildsByThread, setBuildsByThread] = useState<Record<number, ForumThreadBuilds>>({});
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
        const items = await invokeOrFallback<ForumSearchItem[]>(
          "xenforo_search",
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

  const loadThreadBuilds = async (threadId: number) => {
    setBuildsLoading(threadId);
    try {
      const builds = await invokeOrFallback<ForumThreadBuilds | null>(
        "xenforo_thread_builds",
        { baseUrl: source.location, threadUrlOrId: String(threadId) },
        () => null,
      );
      if (builds) {
        setBuildsByThread((prev) => ({ ...prev, [threadId]: builds }));
      }
    } catch (err) {
      onNotify(sourceLabel, String(err));
    } finally {
      setBuildsLoading(null);
    }
  };

  const startDownload = async (
    mirrorUrl: string,
    releaseTitle: string,
    archivePassword?: string | null,
  ) => {
    onStartingDownloadChange(true);
    try {
      const task = await invokeOrFallback<DownloadTask | null>(
        "xenforo_start_download",
        {
          baseUrl: source.location,
          gameId: game.id,
          gameSlug: game.slug,
          gameName: game.name,
          gameCover: game.cover ?? null,
          releaseTitle,
          mirrorUrl,
          archivePassword: archivePassword ?? null,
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
      <div className="mc-row">
        <Button kind="ghost" disabled={loading || busy} onClick={() => void search(true)}>
          {loading ? t("shell.busy") : t("liveForum.search")}
        </Button>
      </div>
      {loading ? (
        <LoadingState label={t("shell.busy")} />
      ) : error ? (
        <p className="mc-caption">{error}</p>
      ) : results.length === 0 ? (
        <p className="mc-caption">{t("liveForum.noResults")}</p>
      ) : (
        <div className="mch-list mch-mc-scroll-list mch-mc-scroll-list--lg">
          {results.map((item) => {
            const threadBuilds = buildsByThread[item.threadId];
            return (
              <div key={item.threadId} className="mch-forum-thread">
                <div className="mch-list-row mch-forum-thread__row">
                  <div className="mch-list-row__main">
                    <span className="mch-list-row__title">
                      {item.title}
                      {item.version ? ` [${item.version}]` : ""}
                    </span>
                    <span className="mch-list-row__sub">
                      {item.creator ? `${item.creator} · ` : ""}
                      {item.rating ? `★ ${item.rating.toFixed(1)} · ` : ""}#{item.threadId}
                    </span>
                  </div>
                  <div className="mc-row">
                    <Button kind="ghost" onClick={() => void openExternalUrl(item.url)}>
                      {t("liveForum.openBrowser")}
                    </Button>
                    <Button
                      kind="accent"
                      disabled={buildsLoading === item.threadId || busy}
                      onClick={() => void loadThreadBuilds(item.threadId)}
                    >
                      {buildsLoading === item.threadId
                        ? t("shell.busy")
                        : t("liveForum.loadMirrors")}
                    </Button>
                  </div>
                </div>

                {threadBuilds && (
                  <div className="mch-forum-builds">
                    {!threadBuilds.signedIn && (
                      <StatusBadge tone="negative">{t("liveForum.notSignedIn")}</StatusBadge>
                    )}
                    {threadBuilds.archivePassword && (
                      <StatusBadge tone="attention">
                        {t("liveForum.password", { password: threadBuilds.archivePassword })}
                      </StatusBadge>
                    )}
                    {threadBuilds.builds.map((b, bIdx) => (
                      <div key={bIdx} className="mch-forum-build-row">
                        <span className="mc-caption">
                          <strong>{b.label}</strong> ({b.platform} / {b.kind})
                        </span>
                        <div className="mch-forum-mirrors">
                          {b.mirrors.map((m, mIdx) =>
                            m.inAppSupported ? (
                              <Button
                                key={mIdx}
                                kind="accent"
                                disabled={startingDownload || activeForGame || busy}
                                onClick={() =>
                                  void startDownload(
                                    m.url,
                                    `${item.title} (${b.label})`,
                                    threadBuilds.archivePassword,
                                  )
                                }
                              >
                                {t("liveForum.download")} ({m.label})
                              </Button>
                            ) : (
                              <Button
                                key={mIdx}
                                kind="ghost"
                                onClick={() => void openExternalUrl(m.url)}
                              >
                                {m.label}
                              </Button>
                            ),
                          )}
                        </div>
                      </div>
                    ))}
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
