import { useEffect, useMemo, useState } from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  ProgressBar,
  SectionTitle,
  Select,
  StatusBadge,
} from "../mooncellar-ui";
import type {
  ArtworkSyncResult,
  DownloadTask,
  Launcher,
  MatchedRelease,
  MoonCellarConfig,
  MoonCellarGame,
  MoonCellarSearchResult,
} from "../types";

const LAUNCHER_TYPE_OPTIONS = [
  { value: "umu", label: "UMU (Proton)", sub: "Windows .exe via umu-run" },
  { value: "proton", label: "Proton", sub: "Windows .exe via Proton" },
  { value: "wine", label: "Wine", sub: "Windows .exe via Wine" },
  { value: "linux", label: "Linux", sub: "Native Linux binary / script" },
];

export function MoonCellarPage({
  config,
  downloads,
  busy,
  onOpenSettings,
  onOpenDownloads,
  onCancelDownload,
  onRescanDownload,
  onCreateInEditor,
  onSaveLauncher,
  onReload,
  onNotify,
}: {
  config: MoonCellarConfig;
  downloads: DownloadTask[];
  busy: boolean;
  onOpenSettings: () => void;
  onOpenDownloads: () => void;
  onCancelDownload: (id: string) => Promise<void>;
  onRescanDownload: (id: string) => Promise<DownloadTask | null>;
  onCreateInEditor: (game: MoonCellarGame) => void;
  onSaveLauncher: (launcher: Launcher) => Promise<void>;
  onReload: () => Promise<void>;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [page, setPage] = useState(1);
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<MoonCellarGame[]>([]);
  const [total, setTotal] = useState(0);

  const [selected, setSelected] = useState<MoonCellarGame | null>(null);
  const [releases, setReleases] = useState<MatchedRelease[]>([]);
  const [matchingLoading, setMatchingLoading] = useState(false);

  const [startingDownload, setStartingDownload] = useState(false);
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [selectedExec, setSelectedExec] = useState("");
  const [launcherType, setLauncherType] = useState("umu");
  const [customInstallDir, setCustomInstallDir] = useState("");
  const [creatingLauncher, setCreatingLauncher] = useState(false);

  const currentTask = useMemo(() => {
    if (!selected) return null;
    if (activeTaskId) {
      const exact = downloads.find((d) => d.id === activeTaskId);
      if (exact) return exact;
    }
    return downloads.find((d) => d.gameSlug === selected.slug) ?? null;
  }, [activeTaskId, downloads, selected]);

  useEffect(() => {
    if (
      currentTask &&
      currentTask.executables.length > 0 &&
      !selectedExec
    ) {
      const first = currentTask.executables[0];
      setSelectedExec(first);
      setLauncherType(first.toLowerCase().endsWith(".exe") ? "umu" : "linux");
    }
  }, [currentTask, selectedExec]);

  const search = async (nextQuery: string, nextPage: number) => {
    setLoading(true);
    try {
      const res = await invokeOrFallback<MoonCellarSearchResult>(
        "mooncellar_search_games",
        { query: nextQuery.trim(), page: nextPage, take: 24 },
        () => ({ results: [], total: 0 }),
      );
      setResults(res.results);
      setTotal(res.total);
      setPage(nextPage);
    } catch (err) {
      onNotify("MoonCellar", String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void search("", 1);
  }, []);

  const openGame = async (game: MoonCellarGame) => {
    setSelected(game);
    setActiveTaskId(null);
    setSelectedExec("");
    setCustomInstallDir("");
    setMatchingLoading(true);
    try {
      const matched = await invokeOrFallback<MatchedRelease[]>(
        "mooncellar_match_releases",
        { game },
        () => [],
      );
      setReleases(matched);
    } catch (err) {
      onNotify("MoonCellar", String(err));
      setReleases([]);
    } finally {
      setMatchingLoading(false);
    }
  };

  const startDownload = async (uri: string, releaseTitle: string, hint?: string) => {
    if (!selected) return;
    setStartingDownload(true);
    try {
      const task = await invokeOrFallback<DownloadTask>(
        "mooncellar_start_download",
        {
          gameId: selected.id,
          gameSlug: selected.slug,
          gameName: selected.name,
          gameCover: selected.cover ?? null,
          releaseTitle,
          uri,
          destDir: customInstallDir.trim() || null,
          executableHint: hint ?? null,
        },
        () => ({
          id: "mock",
          gameSlug: selected.slug,
          gameName: selected.name,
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
          : t("downloads.started", { name: selected.name }),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setStartingDownload(false);
    }
  };

  const rescanCurrentTask = async () => {
    if (!currentTask) return;
    const updated = await onRescanDownload(currentTask.id);
    if (updated && updated.executables.length > 0) {
      setSelectedExec(updated.executables[0]);
      setLauncherType(
        updated.executables[0].toLowerCase().endsWith(".exe") ? "umu" : "linux",
      );
    }
  };

  const finalizeLauncher = async () => {
    if (!selected) return;
    setCreatingLauncher(true);
    try {
      const launcher: Launcher = {
        name: selected.name,
        info: {
          type: launcherType,
          exec: selectedExec.trim() || undefined,
          workingDir: currentTask?.installDir || undefined,
          category: "Games",
          mooncellarId: selected.id,
          mooncellarSlug: selected.slug,
          mooncellarName: selected.name,
          mooncellarPrivate: false,
        },
        settings: [],
      };
      await onSaveLauncher(launcher);
      try {
        const syncRes = await invokeOrFallback<ArtworkSyncResult>(
          "mooncellar_sync_artwork",
          {
            launcherName: selected.name,
            gameInput: selected.slug,
            existingSgdbId: null,
            overwrite: true,
            fallbackSgdb: true,
          },
          () => ({ fromMooncellar: [], fromSgdb: [] }),
        );
        if (syncRes.sgdbId) {
          await onSaveLauncher({
            ...launcher,
            info: { ...launcher.info, sgdbId: syncRes.sgdbId },
          });
        }
      } catch {
        // Artwork sync failure should not fail launcher creation.
      }
      await onReload();
      onNotify("MoonCellar", t("mc.launcherCreated", { name: selected.name }));
      setSelected(null);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setCreatingLauncher(false);
    }
  };

  const openGameOnWeb = (slug: string) => {
    const base = (config.webBaseUrl || "https://mooncellar.space").replace(/\/+$/, "");
    void invokeOrFallback("open_external_url", { url: `${base}/games/${slug}` }, () => {
      window.open(`${base}/games/${slug}`, "_blank", "noopener,noreferrer");
    });
  };

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("mc.catalogTitle")}</SectionTitle>
            <p className="mc-caption">{t("mc.catalogCaption")}</p>
          </div>
          <div className="mc-row">
            <StatusBadge tone={config.sources.some((s) => s.enabled) ? "positive" : "attention"}>
              {t("mc.sourcesTitle")}: {config.sources.filter((s) => s.enabled).length}
            </StatusBadge>
            <Button kind="ghost" onClick={onOpenSettings}>
              {t("shell.settings")}
            </Button>
          </div>
        </div>

        <div className="mc-row">
          <Input
            value={query}
            onChange={setQuery}
            placeholder={t("mc.searchPlaceholder")}
            onKeyDown={(e) => {
              if (e.key === "Enter") void search(query, 1);
            }}
          />
          <Button
            kind="accent"
            disabled={loading}
            onClick={() => void search(query, 1)}
          >
            {t("mc.searchAction")}
          </Button>
        </div>

        {results.length === 0 && !loading ? (
          <p className="mc-caption">{t("mc.noGamesFound")}</p>
        ) : (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(170px, 1fr))",
              gap: 12,
            }}
          >
            {results.map((game) => (
              <div
                key={game.id}
                role="button"
                tabIndex={0}
                onClick={() => void openGame(game)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    void openGame(game);
                  }
                }}
                style={{
                  cursor: "pointer",
                  borderRadius: 10,
                  overflow: "hidden",
                  border: "1px solid var(--mc-border, rgba(255,255,255,0.1))",
                  background: "var(--mc-surface-2, rgba(255,255,255,0.03))",
                  display: "flex",
                  flexDirection: "column",
                }}
              >
                <div
                  style={{
                    aspectRatio: "3 / 4",
                    background: "rgba(0,0,0,0.25)",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    overflow: "hidden",
                  }}
                >
                  {game.cover ? (
                    <img
                      src={game.cover}
                      alt={game.name}
                      loading="lazy"
                      style={{ width: "100%", height: "100%", objectFit: "cover" }}
                    />
                  ) : (
                    <span className="mc-caption">{game.name}</span>
                  )}
                </div>
                <div style={{ padding: "8px 10px" }}>
                  <div
                    className="mch-list-row__title"
                    style={{
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                    title={game.name}
                  >
                    {game.name}
                  </div>
                  <div className="mch-list-row__sub">
                    {game.releaseYear ? `${game.releaseYear} · ` : ""}
                    {game.slug}
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}

        <div className="mc-row mc-row--between">
          <span className="mc-caption">{t("mc.pageOf", { page, total })}</span>
          <div className="mc-row">
            <Button
              kind="ghost"
              disabled={loading || page <= 1}
              onClick={() => void search(query, page - 1)}
            >
              {t("mc.prevPage")}
            </Button>
            <Button
              kind="ghost"
              disabled={loading || page * 24 >= total}
              onClick={() => void search(query, page + 1)}
            >
              {t("mc.nextPage")}
            </Button>
          </div>
        </div>
      </Box>

      <Modal
        open={Boolean(selected)}
        title={selected?.name ?? ""}
        size="wide"
        onClose={() => {
          if (!startingDownload && !creatingLauncher) setSelected(null);
        }}
        footer={
          selected && (
            <div className="mc-row mc-row--between" style={{ width: "100%" }}>
              <div className="mc-row">
                <Button kind="ghost" onClick={() => openGameOnWeb(selected.slug)}>
                  {t("mc.openOnSite")}
                </Button>
                <Button
                  kind="ghost"
                  disabled={startingDownload || busy}
                  onClick={() => {
                    const g = selected;
                    setSelected(null);
                    onCreateInEditor(g);
                  }}
                >
                  {t("mc.createLauncherDirect")}
                </Button>
              </div>
              <Button
                kind="ghost"
                disabled={startingDownload || creatingLauncher}
                onClick={() => setSelected(null)}
              >
                {t("common.close")}
              </Button>
            </div>
          )
        }
      >
        {selected && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div className="mc-row" style={{ alignItems: "flex-start", gap: 14 }}>
              {selected.cover && (
                <img
                  src={selected.cover}
                  alt=""
                  style={{ width: 96, height: 128, objectFit: "cover", borderRadius: 8 }}
                />
              )}
              <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
                <div className="mch-list-row__sub">
                  {selected.slug} · {selected.id}
                  {selected.steamAppId ? ` · Steam ${selected.steamAppId}` : ""}
                </div>
                {selected.summary && (
                  <p className="mc-caption" style={{ maxHeight: 96, overflow: "auto" }}>
                    {selected.summary}
                  </p>
                )}
              </div>
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">{t("mc.installDirLabel")}</span>
              <Input
                value={customInstallDir}
                onChange={setCustomInstallDir}
                placeholder={
                  config.defaultDownloadDir || t("mc.defaultDownloadDirPlaceholder")
                }
              />
            </div>

            <SectionTitle>{t("mc.releasesTitle")}</SectionTitle>
            {matchingLoading ? (
              <p className="mc-caption">{t("shell.busy")}</p>
            ) : releases.length === 0 ? (
              <p className="mc-caption">{t("mc.noReleasesMatched")}</p>
            ) : (
              <div className="mch-list" style={{ maxHeight: 240, overflow: "auto" }}>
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
                        const activeForGame =
                          currentTask !== null && isActiveDownload(currentTask);
                        return (
                          <Button
                            key={uIdx}
                            kind="accent"
                            disabled={startingDownload || activeForGame || busy}
                            onClick={() =>
                              void startDownload(
                                uri,
                                item.release.title,
                                item.release.executableHint,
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
                          : isActiveDownload(currentTask)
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
                    {isActiveDownload(currentTask) && (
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
                        setSelected(null);
                        onOpenDownloads();
                      }}
                    >
                      {t("downloads.openPage")}
                    </Button>
                    {!isActiveDownload(currentTask) && (
                      <Button kind="ghost" onClick={() => void rescanCurrentTask()}>
                        {t("mc.rescanFolder")}
                      </Button>
                    )}
                  </div>
                </div>

                {isActiveDownload(currentTask) && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <ProgressBar fraction={currentTask.progress} />
                    <div className="mc-row mc-row--between" style={{ flexWrap: "wrap", gap: 8 }}>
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

                {currentTask.message && (
                  <p className="mc-caption">{currentTask.message}</p>
                )}

                {(currentTask.status === "completed" || currentTask.status === "handedOff") && (
                  <>
                    <div className="mch-grid-2">
                      <div className="mch-field-col">
                        <span className="mch-field-label">{t("mc.selectExecutable")}</span>
                        {currentTask.executables.length > 0 ? (
                          <Select
                            value={selectedExec}
                            options={currentTask.executables.map((p) => ({
                              value: p,
                              label: p.split("/").pop() || p,
                              sub: p,
                            }))}
                            placeholder={t("common.selectPlaceholder")}
                            searchPlaceholder={t("common.search")}
                            resetLabel={t("common.reset")}
                            emptyLabel={t("common.nothingFound")}
                            onChange={(val) => {
                              setSelectedExec(val);
                              setLauncherType(val.toLowerCase().endsWith(".exe") ? "umu" : "linux");
                            }}
                          />
                        ) : (
                          <Input
                            value={selectedExec}
                            onChange={setSelectedExec}
                            placeholder={t("editor.execPlaceholder")}
                          />
                        )}
                      </div>
                      <div className="mch-field-col">
                        <span className="mch-field-label">{t("mc.selectLauncherType")}</span>
                        <Select
                          value={launcherType}
                          options={LAUNCHER_TYPE_OPTIONS}
                          placeholder={t("common.selectPlaceholder")}
                          searchPlaceholder={t("common.search")}
                          resetLabel={t("common.reset")}
                          emptyLabel={t("common.nothingFound")}
                          onChange={setLauncherType}
                        />
                      </div>
                    </div>
                    <div className="mc-row">
                      <Button
                        kind="accent"
                        disabled={creatingLauncher || !selectedExec.trim()}
                        onClick={() => void finalizeLauncher()}
                      >
                        {t("mc.createLauncherFromDownload")}
                      </Button>
                    </div>
                  </>
                )}
              </Box>
            )}
          </div>
        )}
      </Modal>
    </>
  );
}
