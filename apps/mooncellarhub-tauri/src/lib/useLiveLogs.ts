import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isTauriRuntime } from "./tauri";

const MAX_LOG_LINES = 300;
const FLUSH_INTERVAL_MS = 120;

export function useLiveLogs() {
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
        return combined.length > MAX_LOG_LINES ? combined.slice(-MAX_LOG_LINES) : combined;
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
            flushTimerRef.current = window.setTimeout(flush, FLUSH_INTERVAL_MS);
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

  const clear = useCallback(() => {
    pendingRef.current = [];
    setLogs([]);
  }, []);

  return { logs, logText, clear };
}
