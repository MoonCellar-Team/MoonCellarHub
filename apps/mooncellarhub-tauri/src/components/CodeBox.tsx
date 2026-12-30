import { useI18n } from "../lib/i18n";
import { CodeBox as UiCodeBox } from "../mooncellar-ui";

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
  return (
    <UiCodeBox
      value={value}
      placeholder={placeholder}
      onCopy={onCopy}
      copyLabel={copyLabel ?? t("common.copy")}
    />
  );
}
