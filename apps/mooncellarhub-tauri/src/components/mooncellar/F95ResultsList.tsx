import { useCallback, useEffect, useState } from "react";
import { useI18n } from "../../lib/i18n";
import { invokeOrFallback } from "../../lib/tauri";
import { Button, LoadingState, StatusBadge } from "../../mooncellar-ui";
import type { DownloadTask, F95SearchItem, F95ThreadBuilds, MoonCellarGame } from "../../types";
import { openExternalUrl } from "./helpers";

export function F95ResultsList({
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
  const [results, setResults] = useState<F95SearchItem[]>([]);
  const [searched, setSearched] = useState(false);
  const [buildsLoading, setBuildsLoading] = useState<number | null>(null);
  const [buildsByThread, setBuildsByThread] = useState<Record<number, F95ThreadBuilds>>({});

  useEffect(() => {
    setResults([]);
    setSearched(false);
    setBuildsByThread({});
    setBuildsLoading(null);
  }, [game.id]);

  const search = useCallback(
    async (refresh = false) => {
      setLoading(true);
      try {
        const items = await invokeOrFallback<F95SearchItem[]>(
          "f95_search",
          { query: game.name, refresh },
          () => [],
        );
        setResults(items);
        setSearched(true);
      } catch (err) {
        onNotify(t("f95.tab"), String(err));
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

  const loadThreadBuilds = async (threadId: number) => {
    setBuildsLoading(threadId);
    try {
      const builds = await invokeOrFallback<F95ThreadBuilds | null>(
        "f95_thread_builds",
        { threadUrlOrId: String(threadId) },
        () => null,
      );
      if (builds) {
        setBuildsByThread((prev) => ({ ...prev, [threadId]: builds }));
      }
    } catch (err) {
      onNotify(t("f95.tab"), String(err));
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
        "f95_start_download",
        {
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
        onNotify(t("f95.tab"), t("downloads.started", { name: game.name }));
      }
    } catch (err) {
      onNotify(t("f95.tab"), String(err));
    } finally {
      onStartingDownloadChange(false);
    }
  };

  if (!active) return null;

  return (
    <>
      <div className="mc-row">
        <Button kind="ghost" disabled={loading || busy} onClick={() => void search(true)}>
          {loading ? t("shell.busy") : t("f95.search")}
        </Button>
      </div>
      {loading ? (
        <LoadingState label={t("shell.busy")} />
      ) : results.length === 0 ? (
        <p className="mc-caption">{t("f95.noResults")}</p>
      ) : (
        <div className="mch-list mch-mc-scroll-list mch-mc-scroll-list--lg">
          {results.map((item) => {
            const threadBuilds = buildsByThread[item.threadId];
            return (
              <div key={item.threadId} className="mch-f95-thread">
                <div className="mch-list-row mch-f95-thread__row">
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
                      {t("f95.openBrowser")}
                    </Button>
                    <Button
                      kind="accent"
                      disabled={buildsLoading === item.threadId || busy}
                      onClick={() => void loadThreadBuilds(item.threadId)}
                    >
                      {buildsLoading === item.threadId ? t("shell.busy") : t("f95.loadMirrors")}
                    </Button>
                  </div>
                </div>

                {threadBuilds && (
                  <div className="mch-f95-builds">
                    {!threadBuilds.signedIn && (
                      <StatusBadge tone="negative">{t("f95.notSignedIn")}</StatusBadge>
                    )}
                    {threadBuilds.archivePassword && (
                      <StatusBadge tone="attention">
                        {t("f95.password", { password: threadBuilds.archivePassword })}
                      </StatusBadge>
                    )}
                    {threadBuilds.builds.map((b, bIdx) => (
                      <div key={bIdx} className="mch-f95-build-row">
                        <span className="mc-caption">
                          <strong>{b.label}</strong> ({b.platform} / {b.kind})
                        </span>
                        <div className="mch-f95-mirrors">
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
                                {t("f95.download")} ({m.label})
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
