import { useEffect, useMemo, useRef, useState } from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { formatPlatformShort } from "../../lib/platforms";
import { invokeOrFallback } from "../../lib/tauri";
import {
  Box,
  Button,
  GamepadGlyph,
  LoadingState,
  Modal,
  ProgressBar,
  StatusBadge,
  type TvHudPrompt,
} from "../../mooncellar-ui";
import type { DownloadSource, DownloadTask, MatchedRelease, MoonCellarGame } from "../../types";
import { PathPicker } from "../PathPicker";
import { useTvFocusTrap } from "../tv/useTvFocusTrap";
import { ForumResultsList } from "./ForumResultsList";
import { buildBrowserSearchUrl, mooncellarStatusLabel, openExternalUrl } from "./helpers";
import { InternetArchiveResultsList } from "./InternetArchiveResultsList";
import { TorrentApiResultsList } from "./TorrentApiResultsList";

function DownloadGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
      <polyline points="7 10 12 15 17 10" />
      <line x1="12" y1="15" x2="12" y2="3" />
    </svg>
  );
}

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
  onDeletedFiles,
  onNotify,
  tvMode = false,
  tvActionSignal,
  onTvHudChange,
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
  onDeletedFiles?: () => void;
  onNotify: (title: string, text: string) => void;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const [releases, setReleases] = useState<MatchedRelease[]>([]);
  const [matchingLoading, setMatchingLoading] = useState(false);
  const [selectedPane, setSelectedPane] = useState<SelectedPane>({ kind: "all" });
  const [summaryOpen, setSummaryOpen] = useState(false);
  const summaryBtnRef = useRef<HTMLButtonElement | null>(null);
  const summaryPopoverRef = useRef<HTMLDivElement | null>(null);
  const tvDialogRef = useRef<HTMLDivElement | null>(null);
  const tvConfirmRef = useRef<HTMLDivElement | null>(null);
  const [customInstallDir, setCustomInstallDir] = useState("");
  const [startingDownload, setStartingDownload] = useState(false);
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);
  const [deletingFiles, setDeletingFiles] = useState(false);
  const [focusedBrowserSearch, setFocusedBrowserSearch] = useState(false);
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;
  const gameRef = useRef(game);
  gameRef.current = game;
  const gameId = game?.id ?? null;

  useEffect(() => {
    if (!summaryOpen || tvMode) return;
    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (summaryPopoverRef.current?.contains(target)) return;
      if (summaryBtnRef.current?.contains(target)) return;
      setSummaryOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setSummaryOpen(false);
      }
    };
    document.addEventListener("mousedown", onMouseDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onMouseDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [summaryOpen, tvMode]);

  const liveSources = useMemo(
    () =>
      sources.filter(
        (s) =>
          s.enabled &&
          (s.kind === "xenforo" ||
            s.kind === "torrentApi" ||
            (s.kind === "internetArchive" && s.itemCount === 0)),
      ),
    [sources],
  );

  const browserSearchSources = useMemo(
    () => sources.filter((s) => s.enabled && s.kind === "browserSearch"),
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

  const allPanes = useMemo<SelectedPane[]>(
    () => [
      { kind: "all" },
      ...matchedSourceGroups.map((g) => ({ kind: "source" as const, sourceName: g.name })),
      ...liveSources.map((s) => ({ kind: "live" as const, sourceId: s.id })),
    ],
    [matchedSourceGroups, liveSources],
  );

  // TV mode: auto-focus inside Releases modal on open and restore focus on close
  useTvFocusTrap(Boolean(tvMode && gameId), tvDialogRef, [
    ".mch-tv-releases__pane [data-mc-focusable]:not([disabled])",
    ".mch-tv-releases__rail [data-mc-focusable]:not([disabled])",
  ]);

  // TV mode: auto-focus inside Delete confirmation dialog and restore on close
  useTvFocusTrap(Boolean(tvMode && gameId && confirmDeleteOpen), tvConfirmRef);

  // TV mode: handle gamepad actions (B back, LT/RT source switch, Y summary toggle)
  useEffect(() => {
    if (!tvMode || !game || !tvActionSignal) return;
    if (tvActionSignal.type === "back") {
      if (confirmDeleteOpen) {
        if (!deletingFiles) setConfirmDeleteOpen(false);
        return;
      }
      if (summaryOpen) {
        setSummaryOpen(false);
        return;
      }
      if (!startingDownload) onClose();
      return;
    }
    if (confirmDeleteOpen) return;

    if (tvActionSignal.type === "prev_subtab" || tvActionSignal.type === "next_subtab") {
      if (allPanes.length <= 1) return;
      const curIdx = allPanes.findIndex((p) => {
        if (p.kind !== selectedPane.kind) return false;
        if (p.kind === "source" && selectedPane.kind === "source") {
          return p.sourceName === selectedPane.sourceName;
        }
        if (p.kind === "live" && selectedPane.kind === "live") {
          return p.sourceId === selectedPane.sourceId;
        }
        return true;
      });
      const delta = tvActionSignal.type === "next_subtab" ? 1 : -1;
      const nextIdx = curIdx < 0 ? 0 : (curIdx + delta + allPanes.length) % allPanes.length;
      const nextPane = allPanes[nextIdx];
      if (nextPane) setSelectedPane(nextPane);
    } else if (tvActionSignal.type === "action_y" && game.summary) {
      setSummaryOpen((v) => !v);
    }
  }, [tvActionSignal]);

  // TV mode: keep active source scrolled into view and sync focus on LT/RT switch
  useEffect(() => {
    if (!tvMode || !gameId) return;
    const raf = requestAnimationFrame(() => {
      const dialog = tvDialogRef.current;
      if (!dialog) return;
      const rail = dialog.querySelector<HTMLElement>(".mch-tv-releases__rail");
      const activeBtn = rail?.querySelector<HTMLElement>(
        ".mch-tv-releases__source-btn.is-active",
      );
      if (activeBtn) {
        activeBtn.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
      }
      const pane = dialog.querySelector<HTMLElement>(".mch-tv-releases__pane");
      if (pane) pane.scrollTop = 0;

      const curFocused = dialog.querySelector<HTMLElement>("[data-mc-focused='true']");
      const focusInRail = Boolean(curFocused && rail?.contains(curFocused));
      const focusMissing = !curFocused || !curFocused.isConnected;

      const target = focusInRail
        ? activeBtn
        : focusMissing
          ? (pane?.querySelector<HTMLElement>("[data-mc-focusable]:not([disabled])") ?? activeBtn)
          : null;

      if (target) {
        document.querySelectorAll("[data-mc-focused='true']").forEach((el) => {
          el.removeAttribute("data-mc-focused");
        });
        target.setAttribute("data-mc-focused", "true");
        target.focus({ preventScroll: true });
      }
    });
    return () => cancelAnimationFrame(raf);
  }, [gameId, selectedPane, tvMode]);

  // TV mode: update bottom HUD prompts while modal is open
  useEffect(() => {
    if (!tvMode || !game || !onTvHudChange) return;
    if (confirmDeleteOpen) {
      onTvHudChange([
        { key: "A", label: t("tv.hudSelect") },
        { key: "B", label: t("tv.hudBack") },
      ]);
      return;
    }
    const prompts: TvHudPrompt[] = [
      {
        key: "A",
        label: focusedBrowserSearch ? t("liveForum.openBrowser") : t("tv.hudSelect"),
      },
    ];
    if (allPanes.length > 1) {
      prompts.push({ key: "LT", label: t("mc.sourcesTitle") });
      prompts.push({ key: "RT", label: t("mc.sourcesTitle") });
    }
    if (game.summary) {
      prompts.push({ key: "Y", label: t("mc.detailsToggle") });
    }
    prompts.push({ key: "B", label: t("tv.hudBack") });
    onTvHudChange(prompts);
  }, [allPanes.length, confirmDeleteOpen, focusedBrowserSearch, game, onTvHudChange, t, tvMode]);

  useEffect(() => {
    setSelectedPane({ kind: "all" });
    setSummaryOpen(false);
    setCustomInstallDir("");
    setActiveTaskId(null);
    setReleases([]);
    setFocusedBrowserSearch(false);

    const currentGame = gameRef.current;
    if (!gameId || !currentGame) {
      setMatchingLoading(false);
      return;
    }

    let cancelled = false;
    setMatchingLoading(true);
    void invokeOrFallback<MatchedRelease[]>(
      "mooncellar_match_releases",
      { game: currentGame },
      () => [],
    )
      .then((matched) => {
        if (!cancelled) setReleases(matched);
      })
      .catch((err) => {
        if (!cancelled) {
          onNotifyRef.current("MoonCellar", String(err));
          setReleases([]);
        }
      })
      .finally(() => {
        if (!cancelled) setMatchingLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [gameId]);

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
  const isDownloadActive = currentTask ? isActiveDownload(currentTask) : false;

  const handleOpenFolder = (dir: string) => {
    void invokeOrFallback("open_folder_path", { path: dir }, () => {});
  };

  const handleConfirmDeleteDownloadedDir = async () => {
    if (!game || !downloadedDir || deletingFiles) return;
    setDeletingFiles(true);
    try {
      await invokeOrFallback("mooncellar_delete_downloaded_dir", { path: downloadedDir }, () => []);
      setConfirmDeleteOpen(false);
      onDeletedFiles?.();
      onNotifyRef.current(
        t("downloads.title"),
        t("downloads.deleteFilesDeleted", { name: game.name }),
      );
    } catch (err) {
      onNotifyRef.current(t("common.error"), String(err));
    } finally {
      setDeletingFiles(false);
    }
  };

  if (tvMode) {
    if (!game) return null;
    const heroArt =
      game.bannerImage ||
      game.backgroundImage ||
      game.artworks?.[0] ||
      game.screenshots?.[0] ||
      game.cover ||
      null;

    return (
      <div
        className="mch-tv-modal-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget && !startingDownload && !confirmDeleteOpen) {
            onClose();
          }
        }}
      >
        <div
          ref={tvDialogRef}
          className={`mch-tv-releases-modal${confirmDeleteOpen ? "" : " mc-modal"}`}
          role="dialog"
          aria-modal="true"
          aria-label={game.name}
        >
          <div className="mch-tv-releases__hero">
            {heroArt && (
              <img
                className="mch-tv-releases__hero-bg"
                src={heroArt}
                alt=""
                aria-hidden="true"
                decoding="async"
              />
            )}
            <div className="mch-tv-releases__hero-scrim" />

            <div className="mch-tv-releases__hero-inner">
              <div className="mch-tv-releases__hero-lead">
                {game.cover && (
                  <img
                    src={game.cover}
                    alt=""
                    className="mch-tv-releases__cover"
                    decoding="async"
                  />
                )}
                <div className="mch-tv-releases__hero-meta">
                  <div className="mch-tv-releases__hero-badges">
                    {game.releaseYear && (
                      <span className="mch-tv-chip">{game.releaseYear}</span>
                    )}
                    {communityRating != null && (
                      <span className="mch-tv-chip">★ {communityRating.toFixed(1)}</span>
                    )}
                    {userRating != null && (
                      <span className="mch-tv-chip mch-tv-chip--accent">★ {userRating}</span>
                    )}
                    {statusKey && (
                      <span className="mch-tv-chip mch-tv-chip--positive">
                        {mooncellarStatusLabel(statusKey, t)}
                      </span>
                    )}
                    {game.platforms &&
                      game.platforms.slice(0, 4).map((platform) => (
                        <span className="mch-tv-card__runner" key={platform} title={platform}>
                          {formatPlatformShort(platform)}
                        </span>
                      ))}
                  </div>
                  <h2 className="mch-tv-releases__title">{game.name}</h2>
                  <div className="mch-tv-releases__sub">
                    {game.genres && game.genres.length > 0 && (
                      <span>{game.genres.join(" · ")}</span>
                    )}
                    {releases.length > 0 && (
                      <span>
                        {game.genres && game.genres.length > 0 ? " · " : ""}
                        {t("mc.releasesSummary", {
                          count: releases.length,
                          sources: matchedSourceGroups.length,
                        })}
                      </span>
                    )}
                  </div>
                </div>
              </div>

              <div className="mch-tv-releases__hero-actions">
                {game.summary && (
                  <button
                    type="button"
                    data-mc-focusable=""
                    className={`mch-tv-cta mch-tv-cta--secondary mch-tv-focusable${summaryOpen ? " is-active" : ""}`}
                    aria-expanded={summaryOpen}
                    onClick={() => setSummaryOpen((v) => !v)}
                  >
                    <GamepadGlyph button="Y" />
                    <span>
                      {t("mc.detailsToggle")} {summaryOpen ? "▴" : "▾"}
                    </span>
                  </button>
                )}
                {downloadedDir && (
                  <button
                    type="button"
                    data-mc-focusable=""
                    className="mch-tv-cta mch-tv-cta--play mch-tv-focusable"
                    disabled={startingDownload || busy}
                    onClick={() => {
                      onClose();
                      onCreateLauncher(game, downloadedDir);
                    }}
                  >
                    <span>{t("mc.createLauncherDirect")}</span>
                  </button>
                )}
                <button
                  type="button"
                  data-mc-focusable=""
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  onClick={() => onOpenOnWeb(game.slug)}
                >
                  <span>{t("mc.openOnSite")}</span>
                </button>
                <button
                  type="button"
                  data-mc-focusable=""
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  disabled={startingDownload}
                  onClick={onClose}
                >
                  <GamepadGlyph button="B" />
                  <span>{t("common.close")}</span>
                </button>
              </div>
            </div>
          </div>

          {summaryOpen && game.summary && (
            <div className="mch-tv-releases__summary">
              <p className="mch-mc-detail__summary">{game.summary}</p>
            </div>
          )}

          <div className="mch-tv-releases__strip">
            <div className="mch-tv-releases__install">
              <PathPicker
                mode="dir"
                compact
                prefixLabel={t("mc.installToPrefix")}
                value={customInstallDir}
                onChange={setCustomInstallDir}
                placeholder={defaultDownloadDir || t("mc.defaultDownloadDirPlaceholder")}
                title={t("mc.installDirLabel")}
              />
            </div>

            {downloadedDir && !isDownloadActive && (
              <div className="mch-tv-releases__downloaded">
                <span className="mch-tv-releases__downloaded-path" title={downloadedDir}>
                  {t("mc.downloadedFolder")}: {downloadedDir}
                </span>
                <div className="mc-row" style={{ gap: "var(--gap-x2)" }}>
                  <Button kind="ghost" onClick={() => handleOpenFolder(downloadedDir)}>
                    {t("downloads.openFolder")}
                  </Button>
                  <Button kind="danger" onClick={() => setConfirmDeleteOpen(true)}>
                    {t("downloads.deleteFiles")}
                  </Button>
                </div>
              </div>
            )}
          </div>

          {currentTask && (
            <div className="mch-tv-releases__task">
              <div className="mc-row mc-row--between" style={{ gap: "var(--gap-x3)", flexWrap: "wrap" }}>
                <div className="mc-row" style={{ gap: "var(--gap-x2)" }}>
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
                  {activeForGame && (
                    <span className="mc-caption" style={{ fontFamily: "var(--mc-font-mono)" }}>
                      {(Math.max(0, Math.min(1, currentTask.progress)) * 100).toFixed(1)}%
                      {currentTask.totalBytes > 0
                        ? ` · ${formatBytes(currentTask.downloadedBytes)} / ${formatBytes(currentTask.totalBytes)}`
                        : ""}
                      {currentTask.status === "downloading" && currentTask.speedBps > 0
                        ? ` · ${formatSpeed(currentTask.speedBps)}`
                        : ""}
                      {currentTask.status === "downloading" && currentTask.etaSecs
                        ? ` · ${formatEta(currentTask.etaSecs)}`
                        : ""}
                    </span>
                  )}
                </div>

                <div className="mc-row" style={{ gap: "var(--gap-x2)" }}>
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
              {activeForGame && <ProgressBar fraction={currentTask.progress} />}
              {currentTask.message && <p className="mc-caption">{currentTask.message}</p>}
            </div>
          )}

          <div className="mch-tv-releases__workspace">
            <aside className="mch-tv-releases__rail" aria-label={t("mc.sourcesTitle")}>
              <div className="mch-tv-releases__rail-head">
                <GamepadGlyph button="LT" />
                <span className="mch-tv-releases__rail-title">{t("mc.sourcesTitle")}</span>
                <GamepadGlyph button="RT" />
              </div>

              <button
                type="button"
                data-mc-focusable=""
                className={`mch-tv-releases__source-btn mch-tv-focusable${selectedPane.kind === "all" ? " is-active" : ""}`}
                onClick={() => setSelectedPane({ kind: "all" })}
              >
                <span className="mch-tv-releases__source-name">{t("mc.allSources")}</span>
                <span className="mch-tv-chip">{releases.length}</span>
              </button>

              {matchedSourceGroups.map((group) => {
                const isActive =
                  selectedPane.kind === "source" && selectedPane.sourceName === group.name;
                return (
                  <button
                    key={group.name}
                    type="button"
                    data-mc-focusable=""
                    className={`mch-tv-releases__source-btn mch-tv-focusable${isActive ? " is-active" : ""}`}
                    title={group.name}
                    onClick={() => setSelectedPane({ kind: "source", sourceName: group.name })}
                  >
                    <span className="mch-tv-releases__source-name">{group.name}</span>
                    <span className="mch-tv-chip">{group.count}</span>
                  </button>
                );
              })}

              {liveSources.length > 0 && (
                <>
                  <div className="mch-mc-source-rail__divider" />
                  <span className="mch-tv-releases__rail-subhead">{t("mc.liveProviders")}</span>
                  {liveSources.map((src) => {
                    const isActive =
                      selectedPane.kind === "live" && selectedPane.sourceId === src.id;
                    const label = src.name || src.location;
                    return (
                      <button
                        key={src.id}
                        type="button"
                        data-mc-focusable=""
                        className={`mch-tv-releases__source-btn mch-tv-focusable${isActive ? " is-active" : ""}`}
                        title={label}
                        onClick={() => setSelectedPane({ kind: "live", sourceId: src.id })}
                      >
                        <span className="mch-tv-releases__source-name">{label}</span>
                        <span className="mch-tv-chip mch-tv-chip--cyan">{t("mc.sourceLive")}</span>
                      </button>
                    );
                  })}
                </>
              )}

              {browserSearchSources.length > 0 && (
                <>
                  <div className="mch-mc-source-rail__divider" />
                  <span className="mch-tv-releases__rail-subhead">{t("mc.searchInBrowser")}</span>
                  {browserSearchSources.map((src) => {
                    const label = src.name || src.location;
                    const targetUrl = buildBrowserSearchUrl(src.location, game.name);
                    return (
                      <button
                        key={src.id}
                        type="button"
                        data-mc-focusable=""
                        className="mch-tv-releases__source-btn mch-tv-focusable"
                        title={targetUrl}
                        onFocus={() => setFocusedBrowserSearch(true)}
                        onBlur={() => setFocusedBrowserSearch(false)}
                        onClick={() => void openExternalUrl(targetUrl)}
                      >
                        <span className="mch-tv-releases__source-name">{label}</span>
                        <span className="mch-tv-chip" aria-hidden="true">↗</span>
                      </button>
                    );
                  })}
                </>
              )}
            </aside>

            <div className="mch-tv-releases__pane">
              {selectedPane.kind !== "live" && (
                matchingLoading ? (
                  <div className="mch-tv-catalog__empty">
                    <LoadingState label={t("shell.busy")} />
                  </div>
                ) : visibleReleases.length === 0 ? (
                  <div className="mch-tv-catalog__empty">
                    <p>{t("mc.noReleasesMatched")}</p>
                  </div>
                ) : (
                  <div className="mch-tv-releases__list">
                    {visibleReleases.map((item, idx) => {
                      const uris = item.release.uris.slice(0, 2);
                      if (uris.length === 1) {
                        const uri = uris[0];
                        const isMagnet =
                          uri.toLowerCase().startsWith("magnet:") ||
                          uri.toLowerCase().includes(".torrent");
                        return (
                          <button
                            key={`${item.sourceId}-${idx}`}
                            type="button"
                            data-mc-focusable=""
                            className="mch-tv-release-row mch-tv-releases__row mch-tv-focusable"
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
                            <div className="mch-tv-release-row__info">
                              <div className="mch-tv-releases__row-title">{item.release.title}</div>
                              <div className="mch-tv-releases__row-sub">
                                {item.release.platform && (
                                  <span
                                    className="mch-tv-card__runner"
                                    title={item.release.platform}
                                  >
                                    {formatPlatformShort(item.release.platform)}
                                  </span>
                                )}
                                <span>
                                  {item.sourceName}
                                  {item.release.fileSize ? ` · ${item.release.fileSize}` : ""}
                                  {item.release.uploadDate ? ` · ${item.release.uploadDate}` : ""}
                                </span>
                              </div>
                            </div>
                            <span className="mch-tv-releases__dl-pill">
                              <DownloadGlyph size={15} />
                              <span>
                                {activeForGame
                                  ? t("mc.downloading")
                                  : isMagnet
                                    ? t("mc.downloadTorrent")
                                    : t("mc.downloadAndInstall")}
                              </span>
                            </span>
                          </button>
                        );
                      }

                      return (
                        <div
                          className="mch-tv-releases__row mch-tv-releases__row--multi"
                          key={`${item.sourceId}-${idx}`}
                        >
                          <div className="mch-tv-release-row__info">
                            <div className="mch-tv-releases__row-title">{item.release.title}</div>
                            <div className="mch-tv-releases__row-sub">
                              {item.release.platform && (
                                <span
                                  className="mch-tv-card__runner"
                                  title={item.release.platform}
                                >
                                  {formatPlatformShort(item.release.platform)}
                                </span>
                              )}
                              <span>
                                {item.sourceName}
                                {item.release.fileSize ? ` · ${item.release.fileSize}` : ""}
                                {item.release.uploadDate ? ` · ${item.release.uploadDate}` : ""}
                              </span>
                            </div>
                          </div>
                          <div className="mc-row mch-mc-release-actions">
                            {uris.map((uri, uIdx) => {
                              const isMagnet =
                                uri.toLowerCase().startsWith("magnet:") ||
                                uri.toLowerCase().includes(".torrent");
                              return (
                                <button
                                  key={uIdx}
                                  type="button"
                                  data-mc-focusable=""
                                  className="mch-tv-releases__dl-btn mch-tv-focusable"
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
                                  <DownloadGlyph size={14} />
                                  <span>
                                    {activeForGame
                                      ? t("mc.downloading")
                                      : isMagnet
                                        ? t("mc.downloadTorrent")
                                        : t("mc.downloadAndInstall")}
                                  </span>
                                </button>
                              );
                            })}
                          </div>
                        </div>
                      );
                    })}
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
                ) : src.kind === "internetArchive" ? (
                  <InternetArchiveResultsList
                    key={`${game.id}:${src.id}`}
                    source={src}
                    game={game}
                    active={selectedPane.kind === "live" && selectedPane.sourceId === src.id}
                    tvMode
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
        </div>

        {confirmDeleteOpen && downloadedDir && (
          <div
            className="mch-tv-modal-backdrop mch-tv-modal-backdrop--confirm"
            onClick={(e) => {
              if (e.target === e.currentTarget && !deletingFiles) setConfirmDeleteOpen(false);
            }}
          >
            <div
              ref={tvConfirmRef}
              className="mch-tv-confirm-modal mc-modal"
              role="dialog"
              aria-modal="true"
              aria-label={t("downloads.deleteFilesTitle")}
            >
              <h3 className="mch-tv-confirm-modal__title">{t("downloads.deleteFilesTitle")}</h3>
              <p className="mch-tv-confirm-modal__text">
                {t("downloads.deleteFilesPrompt", { name: game.name })}
              </p>
              <span className="mch-tv-releases__downloaded-path">{downloadedDir}</span>
              <div className="mch-tv-confirm-modal__actions">
                <button
                  type="button"
                  data-mc-focusable=""
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-drawer-btn--danger mch-tv-focusable"
                  disabled={deletingFiles}
                  onClick={() => void handleConfirmDeleteDownloadedDir()}
                >
                  <GamepadGlyph button="A" />
                  <span>
                    {deletingFiles ? t("downloads.deleting") : t("downloads.deleteFiles")}
                  </span>
                </button>
                <button
                  type="button"
                  data-mc-focusable=""
                  className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                  disabled={deletingFiles}
                  onClick={() => setConfirmDeleteOpen(false)}
                >
                  <GamepadGlyph button="B" />
                  <span>{t("common.cancel")}</span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    );
  }

  return (
    <>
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
            <span className="mc-caption mch-mc-footer-summary">
              {releases.length > 0
                ? t("mc.releasesSummary", {
                    count: releases.length,
                    sources: matchedSourceGroups.length,
                  })
                : ""}
            </span>
            <div className="mc-row">
              <button
                type="button"
                data-mc-focusable=""
                className="mch-mc-footer-btn mch-mc-footer-btn--outline-accent"
                onClick={() => onOpenOnWeb(game.slug)}
              >
                {t("mc.openOnSite")}
              </button>
              <button
                type="button"
                data-mc-focusable=""
                className={`mch-mc-footer-btn${downloadedDir ? " mch-mc-footer-btn--accent" : ""}`}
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
              </button>
              <button
                type="button"
                data-mc-focusable=""
                className="mch-mc-footer-btn"
                disabled={startingDownload}
                onClick={onClose}
              >
                {t("common.close")}
              </button>
            </div>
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
                    ref={summaryBtnRef}
                    type="button"
                    className="mch-mc-summary-toggle"
                    aria-expanded={summaryOpen}
                    onClick={() => setSummaryOpen((v) => !v)}
                  >
                    {t("mc.detailsToggle")} {summaryOpen ? "▴" : "▾"}
                  </button>
                )}
              </div>
            </div>
            <div className="mch-mc-detail__install">
              <PathPicker
                mode="dir"
                compact
                prefixLabel={t("mc.installToPrefix")}
                value={customInstallDir}
                onChange={setCustomInstallDir}
                placeholder={defaultDownloadDir || t("mc.defaultDownloadDirPlaceholder")}
                title={t("mc.installDirLabel")}
              />
            </div>
            {summaryOpen && game.summary && (
              <div
                ref={summaryPopoverRef}
                className="mch-popover mch-mc-summary-popover"
                role="dialog"
                aria-label={t("mc.detailsToggle")}
              >
                <p className="mch-mc-detail__summary">{game.summary}</p>
              </div>
            )}
          </div>

          {downloadedDir && !isDownloadActive && (
            <div className="mc-row mc-row--between" style={{ gap: "var(--gap-x2)", flexWrap: "wrap" }}>
              <span className="mc-caption mch-download-card__dir" title={downloadedDir}>
                {t("mc.downloadedFolder")}: {downloadedDir}
              </span>
              <div className="mc-row" style={{ gap: "var(--gap-x2)" }}>
                <Button kind="ghost" onClick={() => handleOpenFolder(downloadedDir)}>
                  {t("downloads.openFolder")}
                </Button>
                <Button kind="danger" onClick={() => setConfirmDeleteOpen(true)}>
                  {t("downloads.deleteFiles")}
                </Button>
              </div>
            </div>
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

              {browserSearchSources.length > 0 && (
                <>
                  <div className="mch-mc-source-rail__divider" />
                  <span className="mch-mc-source-rail__heading">{t("mc.searchInBrowser")}</span>
                  {browserSearchSources.map((src) => {
                    const label = src.name || src.location;
                    const targetUrl = buildBrowserSearchUrl(src.location, game.name);
                    return (
                      <button
                        key={src.id}
                        type="button"
                        data-mc-focusable=""
                        className="mch-mc-source-tab"
                        title={targetUrl}
                        onClick={() => void openExternalUrl(targetUrl)}
                      >
                        <span className="mch-mc-source-tab__name">{label}</span>
                        <span className="mch-mc-source-tab__count" aria-hidden="true">↗</span>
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
                            {item.release.platform && (
                              <span
                                className="mch-mc-platform-tag"
                                title={item.release.platform}
                              >
                                {formatPlatformShort(item.release.platform)}
                              </span>
                            )}
                            <span>
                              {item.sourceName}
                              {item.release.fileSize ? ` · ${item.release.fileSize}` : ""}
                              {item.release.uploadDate ? ` · ${item.release.uploadDate}` : ""}
                            </span>
                          </span>
                        </div>
                        <div className="mc-row mch-mc-release-actions">
                          {item.release.uris.slice(0, 2).map((uri, uIdx) => {
                            const isMagnet =
                              uri.toLowerCase().startsWith("magnet:") ||
                              uri.toLowerCase().includes(".torrent");
                            return (
                              <button
                                key={uIdx}
                                type="button"
                                data-mc-focusable=""
                                className="mch-mc-dl-btn"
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
                                <DownloadGlyph size={14} />
                                <span>
                                  {activeForGame
                                    ? t("mc.downloading")
                                    : isMagnet
                                      ? t("mc.downloadTorrent")
                                      : t("mc.downloadAndInstall")}
                                </span>
                              </button>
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
                ) : src.kind === "internetArchive" ? (
                  <InternetArchiveResultsList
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

    <Modal
      open={confirmDeleteOpen && Boolean(game && downloadedDir)}
      title={t("downloads.deleteFilesTitle")}
      onClose={() => {
        if (!deletingFiles) setConfirmDeleteOpen(false);
      }}
      footer={
        <div className="mc-row">
          <Button
            kind="danger"
            disabled={deletingFiles}
            onClick={() => void handleConfirmDeleteDownloadedDir()}
          >
            {deletingFiles ? t("downloads.deleting") : t("downloads.deleteFiles")}
          </Button>
          <Button
            kind="ghost"
            disabled={deletingFiles}
            onClick={() => setConfirmDeleteOpen(false)}
          >
            {t("common.cancel")}
          </Button>
        </div>
      }
    >
      {game && downloadedDir && (
        <div className="mch-list">
          <p className="mc-caption">
            {t("downloads.deleteFilesPrompt", { name: game.name })}
          </p>
          <span className="mc-caption mch-download-card__dir">{downloadedDir}</span>
        </div>
      )}
    </Modal>
    </>
  );
}
