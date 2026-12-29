export function SubTabs({
  items,
  current,
  onChange,
  ariaLabel,
}: {
  items: string[];
  current: number;
  onChange: (index: number) => void;
  ariaLabel?: string;
}) {
  return (
    <div className="mch-subtabs" role="tablist" aria-label={ariaLabel}>
      {items.map((label, idx) => (
        <button
          key={label}
          type="button"
          role="tab"
          aria-selected={idx === current}
          data-mc-focusable=""
          className={`mch-subtabs__item${idx === current ? " mch-subtabs__item--active" : ""}`}
          onClick={() => onChange(idx)}
        >
          {label}
        </button>
      ))}
    </div>
  );
}
