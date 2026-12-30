import { useState, type KeyboardEventHandler } from "react";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";

function FolderGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z" />
    </svg>
  );
}

function FileGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z" />
      <path d="M14 2v6h6" />
    </svg>
  );
}

export function PathPicker({
  value,
  onChange,
  mode = "dir",
  prefixLabel,
  placeholder,
  buttonLabel,
  title,
  disabled = false,
  compact = false,
  className,
  onKeyDown,
}: {
  value: string;
  onChange: (next: string) => void;
  mode?: "dir" | "file";
  prefixLabel?: string;
  placeholder?: string;
  buttonLabel?: string;
  title?: string;
  disabled?: boolean;
  compact?: boolean;
  className?: string;
  onKeyDown?: KeyboardEventHandler<HTMLInputElement>;
}) {
  const { t } = useI18n();
  const [picking, setPicking] = useState(false);

  const browse = async () => {
    if (disabled || picking) return;
    setPicking(true);
    try {
      const picked = await invokeOrFallback<string | null>(
        "pick_path",
        {
          mode,
          initialPath: value.trim() || null,
          title: title ?? (mode === "dir" ? t("common.selectFolder") : t("common.selectFile")),
        },
        () => null,
      );
      if (picked && picked.trim()) {
        onChange(picked.trim());
      }
    } catch {
      // ignore cancelled or unavailable native picker
    } finally {
      setPicking(false);
    }
  };

  return (
    <div
      className={`mch-path-picker${compact ? " mch-path-picker--compact" : ""}${className ? ` ${className}` : ""}`}
    >
      <div className="mch-path-picker__field">
        <span className="mch-path-picker__icon">
          {mode === "dir" ? <FolderGlyph size={14} /> : <FileGlyph size={14} />}
        </span>
        {prefixLabel && <span className="mch-path-picker__prefix">{prefixLabel}</span>}
        <input
          type="text"
          data-mc-focusable=""
          className="mch-path-picker__input"
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          spellCheck={false}
          title={value || placeholder}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={onKeyDown}
        />
      </div>
      <button
        type="button"
        data-mc-focusable=""
        className="mch-path-picker__btn"
        disabled={disabled || picking}
        onClick={() => void browse()}
      >
        {picking ? "…" : buttonLabel ?? t("common.change")}
      </button>
    </div>
  );
}
