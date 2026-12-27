import { useI18n } from "../lib/i18n";
import { Button } from "../mooncellar-ui";

export function CodeBox({
  value,
  placeholder = "—",
  onCopy,
  copyLabel,
}: {
  value: string;
  placeholder?: string;
  onCopy?: (text: string) => void;
  copyLabel?: string;
}) {
  const { t } = useI18n();
  const hasValue = Boolean(value.trim());
  return (
    <div className="mch-code-wrap">
      <div className="mch-code-box">{hasValue ? value : placeholder}</div>
      {onCopy && (
        <Button onClick={() => onCopy(value)} disabled={!hasValue}>
          {copyLabel ?? t("common.copy")}
        </Button>
      )}
    </div>
  );
}
