import { Button } from "../mooncellar-ui";

export function CodeBox({
  value,
  placeholder = "—",
  onCopy,
  copyLabel = "Копировать",
}: {
  value: string;
  placeholder?: string;
  onCopy?: (text: string) => void;
  copyLabel?: string;
}) {
  const hasValue = Boolean(value.trim());
  return (
    <div className="mch-code-wrap">
      <div className="mch-code-box">{hasValue ? value : placeholder}</div>
      {onCopy && (
        <Button onClick={() => onCopy(value)} disabled={!hasValue}>
          {copyLabel}
        </Button>
      )}
    </div>
  );
}
