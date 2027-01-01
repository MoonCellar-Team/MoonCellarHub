import { useEffect, useMemo, useState } from "react";
import {
  canDeleteDownloadFiles,
  formatBytes,
  formatEta,
  formatSpeed,
  isActiveDownload,
  isGameDownload,
} from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { useDownloads } from "../../lib/liveStore";
import { GamepadGlyph, type TvHudPrompt } from "../../mooncellar-ui";
import type { DownloadTask } from "../../types";

export function TvDownloadsView({
  onCancel,
  onRemove,
  onDeleteFiles,
  onClearFinished,
  onRescan,
  onCreateLauncher,
  onHudChange,
  actionSignal,
}: {
  onCancel: (id: string) => Promise<void>;
  onRemove: (id: string) => Promise<void>;
  onDeleteFiles: (task: DownloadTask) => Promise<void>;
  onClearFinished: () => Promise<void>;
  onRescan: (id: string) => Promise<DownloadTask | null>;
  onCreateLauncher: (task: DownloadTask) => void;
  onHudChange: (prompts: TvHudPrompt[]) => void;
  actionSignal: { type: string; seq: number } | null;
}) {
  const { t } = useI18n();
  const downloads = useDownloads();
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [drawerTask, setDrawerTask] = useState<DownloadTask | null>(null);

  const { activeList, completedReady, totalSpeed } = useMemo(() => {
    const active = downloads.filter(isActiveDownload);
    const speed = active.reduce((acc, item) => acc + (item.speedBps || 0), 0);
    const ready = downloads.filter((d) => d.status === "completed" && isGameDownload(d)).length;
    return { activeList: active, completedReady: ready, totalSpeed: speed };
  }, [downloads]);

  const focusedTask = useMemo(() => {
    if (focusedId) {
      const found = downloads.find((d) => d.id === focusedId);
      if (found) return found;
    }
    return downloads[0] ?? null;
  }, [downloads, focusedId]);

  useEffect(() => {
    if (!actionSignal) return;
    if (actionSignal.type === "menu") {
      if (drawerTask) setDrawerTask(null);
      else if (focusedTask) setDrawerTask(focusedTask);
    } else if (actionSignal.type === "back" && drawerTask) {
      setDrawerTask(null);
    } else if (actionSignal.type === "action_y" && !drawerTask) {
      void onClearFinished();
    }
  }, [actionSignal]);

  useEffect(() => {
    if (drawerTask) {
      onHudChange([
        { key: "A", label: t("tv.hudSelect") },
        { key: "B", label: t("tv.hudBack") },
      ]);
      return;
    }
    if (focusedTask) {
      const active = isActiveDownload(focusedTask);
      const canCreate = focusedTask.status === "completed" && isGameDownload(focusedTask);
      onHudChange([
        ...(canCreate
          ? [{ key: "A" as const, label: t("tv.hudCreateLauncher") }]
          : active
            ? [{ key: "A" as const, label: t("tv.hudCancelDownload") }]
            : []),
        { key: "MENU", label: t("tv.hudActions") },
        { key: "Y", label: t("tv.hudClearFinished") },
        { key: "VIEW", label: t("tv.hudQuickMenu") },
      ]);
    } else {
      onHudChange([{ key: "VIEW", label: t("tv.hudQuickMenu") }]);
    }
  }, [drawerTask, focusedTask, onHudChange, t]);

  return (
    <>
      <div className="mch-tv-dl-summary">
        <div className="mch-tv-dl-stat">
          <span className="mch-tv-dl-stat__label">{t("tv.activeSpeed")}</span>
          <span className="mch-tv-dl-stat__val" style={{ color: "var(--color-cyan)" }}>
            {totalSpeed > 0 ? formatSpeed(totalSpeed) : "0 B/s"}
          </span>
        </div>
        <div className="mch-tv-dl-stat">
          <span className="mch-tv-dl-stat__label">{t("tv.activeTasks")}</span>
          <span className="mch-tv-dl-stat__val">
            {t("tv.runningCount", { count: activeList.length })}
          </span>
        </div>
        <div className="mch-tv-dl-stat">
          <span className="mch-tv-dl-stat__label">{t("tv.completedReady")}</span>
          <span className="mch-tv-dl-stat__val" style={{ color: "var(--color-positive)" }}>
            {t("tv.readyCount", { count: completedReady })}
          </span>
        </div>
      </div>

      {downloads.length === 0 ? (
        <p className="mc-caption" style={{ fontSize: 15 }}>
          {t("tv.noDownloads")}
        </p>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {downloads.map((task) => {
            const active = isActiveDownload(task);
            const pct = Math.max(0, Math.min(100, Math.round(task.progress || 0)));
            const canCreate = task.status === "completed" && isGameDownload(task);
            const progressText = [
              task.totalBytes > 0
                ? `${formatBytes(task.downloadedBytes)} / ${formatBytes(task.totalBytes)}`
                : task.downloadedBytes > 0
                  ? formatBytes(task.downloadedBytes)
                  : null,
              active && task.etaSecs ? `ETA ${formatEta(task.etaSecs)}` : null,
              task.message || null,
            ]
              .filter(Boolean)
              .join(" · ");

            return (
              <button
                key={task.id}
                type="button"
                className={`mch-tv-dl-card mch-tv-focusable${focusedId === task.id ? " is-selected" : ""}`}
                data-mc-focusable=""
                onFocus={() => setFocusedId(task.id)}
                onClick={(e) => {
                  if (e.detail > 0) {
                    document.querySelectorAll("[data-mc-focused='true']").forEach((prev) => {
                      if (prev !== e.currentTarget) prev.removeAttribute("data-mc-focused");
                    });
                    e.currentTarget.setAttribute("data-mc-focused", "true");
                    setFocusedId(task.id);
                  }
                  if (canCreate) onCreateLauncher(task);
                  else if (active) void onCancel(task.id);
                  else setDrawerTask(task);
                }}
              >
                <div className="mch-tv-dl-card__top">
                  <div style={{ display: "flex", flexDirection: "column", gap: 3, minWidth: 0 }}>
                    <span
                      style={{
                        fontSize: 15,
                        fontWeight: 700,
                        color: "var(--color-text-primary)",
                      }}
                    >
                      {task.gameName}
                      {task.releaseTitle ? ` — ${task.releaseTitle}` : ""}
                    </span>
                    <span
                      style={{
                        fontSize: 12.5,
                        color: "var(--color-text-muted)",
                        fontFamily: "var(--mc-font-mono)",
                      }}
                    >
                      {progressText || task.installDir || task.status}
                    </span>
                  </div>

                  <div style={{ display: "flex", alignItems: "center", gap: 10, flexShrink: 0 }}>
                    {active && task.speedBps > 0 && (
                      <span className="mch-tv-chip mch-tv-chip--cyan">
                        {formatSpeed(task.speedBps)}
                      </span>
                    )}
                    <span
                      className={`mch-tv-chip ${
                        task.status === "completed"
                          ? "mch-tv-chip--positive"
                          : "mch-tv-chip--accent"
                      }`}
                    >
                      {task.status === "completed" ? "100%" : `${pct}%`}
                    </span>
                  </div>
                </div>

                <div className="mch-tv-dl-progress">
                  <div
                    className={`mch-tv-dl-progress__fill${
                      task.status === "completed" ? " mch-tv-dl-progress__fill--done" : ""
                    }`}
                    style={{ width: `${task.status === "completed" ? 100 : pct}%` }}
                  />
                </div>
              </button>
            );
          })}
        </div>
      )}

      {drawerTask && (
        <div
          className="mch-tv-overlay"
          onClick={(e) => {
            if (e.target === e.currentTarget) setDrawerTask(null);
          }}
        >
          <div className="mch-tv-drawer mc-modal" role="dialog" aria-label={t("tv.actions")}>
            <div className="mch-tv-drawer__head">
              <span className="mch-tv-drawer__eyebrow">{t("downloads.title")} · ☰</span>
              <h2 className="mch-tv-drawer__title">{drawerTask.gameName}</h2>
            </div>

            <div className="mch-tv-drawer__list">
              {drawerTask.status === "completed" && isGameDownload(drawerTask) && (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={() => {
                    const target = drawerTask;
                    setDrawerTask(null);
                    onCreateLauncher(target);
                  }}
                >
                  <span>＋ {t("tv.hudCreateLauncher")}</span>
                  <GamepadGlyph button="A" />
                </button>
              )}

              {isActiveDownload(drawerTask) ? (
                <button
                  type="button"
                  className="mch-tv-drawer-btn mch-tv-drawer-btn--danger mch-tv-focusable"
                  data-mc-focusable=""
                  onClick={() => {
                    const id = drawerTask.id;
                    setDrawerTask(null);
                    void onCancel(id);
                  }}
                >
                  <span>■ {t("tv.hudCancelDownload")}</span>
                </button>
              ) : (
                <>
                  <button
                    type="button"
                    className="mch-tv-drawer-btn mch-tv-focusable"
                    data-mc-focusable=""
                    onClick={() => {
                      const id = drawerTask.id;
                      setDrawerTask(null);
                      void onRescan(id);
                    }}
                  >
                    <span>↻ {t("mc.rescanFolder")}</span>
                  </button>

                  <button
                    type="button"
                    className="mch-tv-drawer-btn mch-tv-focusable"
                    data-mc-focusable=""
                    onClick={() => {
                      const id = drawerTask.id;
                      setDrawerTask(null);
                      void onRemove(id);
                    }}
                  >
                    <span>✕ {t("common.remove")}</span>
                  </button>

                  {canDeleteDownloadFiles(drawerTask) && (
                    <button
                      type="button"
                      className="mch-tv-drawer-btn mch-tv-drawer-btn--danger mch-tv-focusable"
                      data-mc-focusable=""
                      onClick={() => {
                        const target = drawerTask;
                        setDrawerTask(null);
                        void onDeleteFiles(target);
                      }}
                    >
                      <span>🗑 {t("downloads.deleteFiles")}</span>
                    </button>
                  )}
                </>
              )}
            </div>

            <div
              style={{
                marginTop: "auto",
                fontSize: 12.5,
                color: "var(--color-text-muted)",
                display: "flex",
                alignItems: "center",
                gap: 8,
              }}
            >
              <GamepadGlyph button="B" />
              <span>{t("tv.closeDrawer")}</span>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
