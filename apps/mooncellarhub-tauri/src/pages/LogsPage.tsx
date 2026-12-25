import { Box, Button, ProgressBar, Scrollbar, SectionTitle } from "../mooncellar-ui";

export function LogsPage({
  logs,
  progress,
  onCopy,
  onClear,
}: {
  logs: string[];
  progress: { fraction: number; label: string } | null;
  onCopy: (text: string) => void;
  onClear: () => void;
}) {
  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>Журнал выполнения ({logs.length})</SectionTitle>
        <div className="mc-row">
          <Button onClick={() => onCopy(logs.join("\n"))} disabled={logs.length === 0}>
            Копировать лог
          </Button>
          <Button kind="ghost" onClick={onClear} disabled={logs.length === 0}>
            Очистить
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
            ? "Лог пока пуст. Здесь отображается вывод запускаемых команд, установок и генерации."
            : logs.join("\n")}
        </Scrollbar>
      </div>
    </Box>
  );
}
