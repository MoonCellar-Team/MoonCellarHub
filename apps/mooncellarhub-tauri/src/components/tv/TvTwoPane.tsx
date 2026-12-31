import type { ReactNode } from "react";

export interface TvPaneItem {
  id: string;
  label: string;
  badge?: string | number;
  tone?: "accent" | "attention" | "positive";
}

export function TvTwoPane({
  title,
  subtitle,
  items,
  activeId,
  onSelect,
  headerActions,
  railFooter,
  children,
}: {
  title: string;
  subtitle?: string;
  items: TvPaneItem[];
  activeId: string;
  onSelect: (id: string) => void;
  headerActions?: ReactNode;
  railFooter?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="mch-tv-twopane">
      <aside className="mch-tv-pane-rail" aria-label={title}>
        <div className="mch-tv-pane-rail__head">
          <div className="mch-tv-pane-rail__title">{title}</div>
          {subtitle && <div className="mch-tv-pane-rail__sub">{subtitle}</div>}
        </div>

        <div className="mch-tv-pane-rail__hint">
          <span className="mch-gp-trigger">LT</span>
          <span className="mch-tv-pane-rail__hint-line" />
          <span className="mch-gp-trigger">RT</span>
        </div>

        <div className="mch-tv-pane-tabs" role="tablist" aria-orientation="vertical">
          {items.map((item) => {
            const active = item.id === activeId;
            return (
              <button
                key={item.id}
                type="button"
                role="tab"
                aria-selected={active}
                className={`mch-tv-pane-tab mch-tv-focusable${active ? " is-active" : ""}`}
                data-mc-focusable=""
                onClick={() => onSelect(item.id)}
              >
                <span className="mch-tv-pane-tab__label">{item.label}</span>
                {item.badge !== undefined && item.badge !== "" && item.badge !== 0 && (
                  <span
                    className={`mch-tv-pane-badge${
                      item.tone ? ` mch-tv-pane-badge--${item.tone}` : ""
                    }`}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {railFooter && <div className="mch-tv-pane-rail__footer">{railFooter}</div>}
      </aside>

      <section className="mch-tv-pane-body">
        {headerActions && <div className="mch-tv-pane-body__bar">{headerActions}</div>}
        <div className="mch-tv-pane-body__content">{children}</div>
      </section>
    </div>
  );
}
