import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../../lib/i18n";
import { useProgress, type ProgressState } from "../../lib/liveStore";
import { isTauriRuntime } from "../../lib/tauri";
import { ProgressBar, Scrollbar } from "../../mooncellar-ui";
import type { TvHudPrompt } from "./TvShell";

export function TvLogsView({
  progress: progressProp,
  onCopy,
  onBack,
  onHudChange,
  actionSignal,
}: {
  progress?: ProgressState | null;
  onCopy: (text: string) => void;
  onBack: () => void;
  onHudChange: (prompts: TvHudPrompt[]) => void;
  actionSignal: { type: string; seq: number } | null;
}) {
  const { t } = useI18n();
  const liveProgress = useProgress();
  const progress = progressProp !== undefined ? progressProp : liveProgress;
  const [logs, setLogs] = useState<string[]>([]);
  const pendingRef = useRef<string[]>([]);
  const flushTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unsub: (() => void) | null = null;
    const flush = () => {
      flushTimerRef.current = null;
      if (pendingRef.current.length === 0) return;
      const batch = pendingRef.current;
      pendingRef.current = [];
      setLogs((prev) => {
        const combined = prev.length === 0 ? batch : prev.concat(batch);
        return combined.length > 300 ? combined.slice(-300) : combined;
      });
    };
    import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (disposed) return;
        const u = await listen<string>("mooncellarhub-log", (ev) => {
          if (!ev.payload) return;
          const lines = ev.payload.includes("\n") ? ev.payload.split("\n") : [ev.payload];
          for (const line of lines) {
            pendingRef.current.push(line);
          }
          if (flushTimerRef.current === null) {
            flushTimerRef.current = window.setTimeout(flush, 120);
          }
        });
        if (disposed) u();
        else unsub = u;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unsub?.();
      if (flushTimerRef.current !== null) {
        window.clearTimeout(flushTimerRef.current);
        flushTimerRef.current = null;
      }
      pendingRef.current = [];
    };
  }, []);

  const logText = useMemo(() => logs.join("\n"), [logs]);

  const handleClear = useCallback(() => {
    pendingRef.current = [];
    setLogs([]);
  }, []);

  useEffect(() => {
    if (!actionSignal) return;
    if (actionSignal.type === "action_x" && logs.length > 0) {
      onCopy(logText);
    } else if (actionSignal.type === "action_y" && logs.length > 0) {
      handleClear();
    } else if (actionSignal.type === "back") {
      onBack();
    }
  }, [actionSignal]);

  useEffect(() => {
    onHudChange([
      { key: "X", label: t("logs.copyLog") },
      { key: "Y", label: t("logs.clear") },
      { key: "B", label: t("tv.hudBack") },
      { key: "VIEW", label: t("tv.hudQuickMenu") },
    ]);
  }, [onHudChange, t]);

  return (
    <div className="mch-tv-logs">
      <div className="mch-tv-banner">
        <div className="mch-tv-banner__lead">
          <h1 className="mch-tv-banner__title">{t("logs.title", { count: logs.length })}</h1>
          <span className="mch-tv-chip mch-tv-chip--cyan">{logs.length}</span>
        </div>

        <div className="mch-tv-banner__actions">
          <button
            type="button"
            className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
            data-mc-focusable=""
            disabled={logs.length === 0}
            onClick={() => onCopy(logText)}
          >
            <span className="mch-gp-btn mch-gp-x">X</span>
            <span>{t("logs.copyLog")}</span>
          </button>
          <button
            type="button"
            className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
            data-mc-focusable=""
            disabled={logs.length === 0}
            onClick={handleClear}
          >
            <span className="mch-gp-btn mch-gp-y">Y</span>
            <span>{t("logs.clear")}</span>
          </button>
          <button
            type="button"
            className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
            data-mc-focusable=""
            onClick={onBack}
          >
            <span className="mch-gp-btn mch-gp-b">B</span>
            <span>{t("common.back")}</span>
          </button>
        </div>
      </div>

      {progress && (
        <div className="mch-tv-dl-stat" style={{ gap: 8 }}>
          <span className="mch-tv-dl-stat__label">{progress.label}</span>
          <ProgressBar fraction={progress.fraction} />
        </div>
      )}

      <div className="mch-tv-console">
        <Scrollbar type="absolute" scrollbarRight={10} contentClassName="mch-tv-console__content">
          {logs.length === 0 ? t("logs.empty") : logText}
        </Scrollbar>
      </div>
    </div>
  );
}
