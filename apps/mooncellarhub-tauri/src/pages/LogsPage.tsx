import { useEffect, useState } from "react";
import { useI18n } from "../lib/i18n";
import { isTauriRuntime } from "../lib/tauri";
import { Box, Button, ProgressBar, Scrollbar, SectionTitle } from "../mooncellar-ui";

export function LogsPage({
  progress,
  onCopy,
  onBack,
}: {
  progress: { fraction: number; label: string } | null;
  onCopy: (text: string) => void;
  onBack: () => void;
}) {
  const { t } = useI18n();
  const [logs, setLogs] = useState<string[]>([]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unsub: (() => void) | null = null;
    import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (disposed) return;
        const u = await listen<string>("mooncellarhub-log", (ev) => {
          setLogs((prev) => [...prev.slice(-300), ev.payload]);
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
    };
  }, []);

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>{t("logs.title", { count: logs.length })}</SectionTitle>
        <div className="mc-row">
          <Button onClick={() => onCopy(logs.join("\n"))} disabled={logs.length === 0}>
            {t("logs.copyLog")}
          </Button>
          <Button kind="ghost" onClick={() => setLogs([])} disabled={logs.length === 0}>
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
            : logs.join("\n")}
        </Scrollbar>
      </div>
    </Box>
  );
}
