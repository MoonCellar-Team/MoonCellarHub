import { useEffect, useState } from "react";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  SectionTitle,
  Select,
  StatusBadge,
} from "../mooncellar-ui";
import type {
  ArtworkSyncResult,
  DownloadOutcome,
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
  busy,
  onOpenSettings,
  onCreateInEditor,
  onSaveLauncher,
  onReload,
  onNotify,
}: {
  config: MoonCellarConfig;
  busy: boolean;
  onOpenSettings: () => void;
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

  const [downloading, setDownloading] = useState(false);
  const [downloadOutcome, setDownloadOutcome] = useState<DownloadOutcome | null>(null);
  const [selectedExec, setSelectedExec] = useState("");
  const [launcherType, setLauncherType] = useState("umu");
  const [customInstallDir, setCustomInstallDir] = useState("");
  const [creatingLauncher, setCreatingLauncher] = useState(false);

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
    setDownloadOutcome(null);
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

  const startDownload = async (uri: string, hint?: string) => {
    if (!selected) return;
    setDownloading(true);
    setDownloadOutcome(null);
    try {
      const outcome = await invokeOrFallback<DownloadOutcome>(
        "mooncellar_download_release",
        {
          uri,
          destDir: customInstallDir.trim() || null,
          gameSlug: selected.slug,
          executableHint: hint ?? null,
        },
        () => ({
          status: "completed",
          installDir: "",
          executables: [],
        }),
      );
      setDownloadOutcome(outcome);
      if (outcome.executables.length > 0) {
        const first = outcome.executables[0];
        setSelectedExec(first);
        setLauncherType(first.toLowerCase().endsWith(".exe") ? "umu" : "linux");
      }
      onNotify(
        "MoonCellar",
        outcome.status === "handedOff"
          ? t("mc.downloadHandedOff")
          : t("mc.downloadCompleted"),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setDownloading(false);
    }
  };

  const rescanFolder = async (dir: string) => {
    if (!dir.trim()) return;
    try {
      const exes = await invokeOrFallback<string[]>(
        "mooncellar_scan_executables",
        { dir: dir.trim(), hint: null },
        () => [],
      );
      setDownloadOutcome((prev) =>
        prev ? { ...prev, executables: exes } : { status: "completed", installDir: dir, executables: exes },
      );
      if (exes.length > 0) {
        setSelectedExec(exes[0]);
        setLauncherType(exes[0].toLowerCase().endsWith(".exe") ? "umu" : "linux");
      }
    } catch (err) {
      onNotify(t("common.error"), String(err));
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
          workingDir: downloadOutcome?.installDir || undefined,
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
          if (!downloading && !creatingLauncher) setSelected(null);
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
                  disabled={downloading || busy}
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
                disabled={downloading || creatingLauncher}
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
                        return (
                          <Button
                            key={uIdx}
                            kind="accent"
                            disabled={downloading || busy}
                            onClick={() =>
                              void startDownload(uri, item.release.executableHint)
                            }
                          >
                            {downloading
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

            {downloadOutcome && (
              <Box>
                <div className="mc-row mc-row--between">
                  <StatusBadge
                    tone={downloadOutcome.status === "completed" ? "positive" : "attention"}
                  >
                    {downloadOutcome.status === "completed"
                      ? t("mc.downloadCompleted")
                      : t("mc.downloadHandedOff")}
                  </StatusBadge>
                  <Button
                    kind="ghost"
                    onClick={() => void rescanFolder(downloadOutcome.installDir)}
                  >
                    {t("mc.rescanFolder")}
                  </Button>
                </div>
                {downloadOutcome.message && (
                  <p className="mc-caption">{downloadOutcome.message}</p>
                )}
                <div className="mch-grid-2">
                  <div className="mch-field-col">
                    <span className="mch-field-label">{t("mc.selectExecutable")}</span>
                    {downloadOutcome.executables.length > 0 ? (
                      <Select
                        value={selectedExec}
                        options={downloadOutcome.executables.map((p) => ({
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
              </Box>
            )}
          </div>
        )}
      </Modal>
    </>
  );
}
