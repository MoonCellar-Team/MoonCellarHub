import { useEffect, useRef } from "react";
import { useI18n } from "../../lib/i18n";
import { useProgress, type ProgressState } from "../../lib/liveStore";
import { useLiveLogs } from "../../lib/useLiveLogs";
import { GamepadGlyph, ProgressBar, Scrollbar, type TvHudPrompt } from "../../mooncellar-ui";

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
  const { logs, logText, clear: handleClear } = useLiveLogs();
  const latestActionRef = useRef({ logsLen: 0, logText: "", onCopy, onBack, handleClear });
  latestActionRef.current = { logsLen: logs.length, logText, onCopy, onBack, handleClear };

  useEffect(() => {
    if (!actionSignal) return;
    const { logsLen, logText: text, onCopy: copy, onBack: back, handleClear: clearLogs } =
      latestActionRef.current;
    if (actionSignal.type === "action_x" && logsLen > 0) {
      copy(text);
    } else if (actionSignal.type === "action_y" && logsLen > 0) {
      clearLogs();
    } else if (actionSignal.type === "back") {
      back();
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
            <GamepadGlyph button="X" />
            <span>{t("logs.copyLog")}</span>
          </button>
          <button
            type="button"
            className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
            data-mc-focusable=""
            disabled={logs.length === 0}
            onClick={handleClear}
          >
            <GamepadGlyph button="Y" />
            <span>{t("logs.clear")}</span>
          </button>
          <button
            type="button"
            className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
            data-mc-focusable=""
            onClick={onBack}
          >
            <GamepadGlyph button="B" />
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
