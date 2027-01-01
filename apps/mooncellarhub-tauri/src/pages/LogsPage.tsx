import { useI18n } from "../lib/i18n";
import { useProgress, type ProgressState } from "../lib/liveStore";
import { useLiveLogs } from "../lib/useLiveLogs";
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
  const { logs, logText, clear } = useLiveLogs();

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
            onClick={clear}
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
