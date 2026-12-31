import { useEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../lib/i18n";
import { useProgress, type ProgressState } from "../lib/liveStore";
import { isTauriRuntime } from "../lib/tauri";
import { Box, Button, ProgressBar, Scrollbar, SectionTitle } from "../mooncellar-ui";

export function LogsPage({
  progress: progressProp,
  onCopy,
  onBack,
}: {
  progress?: ProgressState | null;
  onCopy: (text: string) => void;
  onBack: () => void;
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
        if (disposed) {
          u();
        } else {
          unsub = u;
        }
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

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>{t("logs.title", { count: logs.length })}</SectionTitle>
        <div className="mc-row">
          <Button onClick={() => onCopy(logText)} disabled={logs.length === 0}>
            {t("logs.copyLog")}
          </Button>
          <Button
            kind="ghost"
            onClick={() => {
              pendingRef.current = [];
              setLogs([]);
            }}
            disabled={logs.length === 0}
          >
            {t("logs.clear")}
          </Button>
          <Button kind="ghost" onClick={onBack}>
            {t("common.back")}
          </Button>
        </div>
      </div>

      {progress && (
        <div className="mch-field-col">
          <span className="mc-caption">{progress.label}</span>
          <ProgressBar fraction={progress.fraction} />
        </div>
      )}

      <div className="mch-console mch-console--tall">
        <Scrollbar type="absolute" scrollbarRight={8} contentClassName="mch-console__content">
          {logs.length === 0
            ? t("logs.empty")
            : logText}
        </Scrollbar>
      </div>
    </Box>
  );
}
