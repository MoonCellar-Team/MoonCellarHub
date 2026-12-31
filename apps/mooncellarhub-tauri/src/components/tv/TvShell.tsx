import type { ReactNode } from "react";
import { useMemo } from "react";
import { formatSpeed, isActiveDownload } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { useDownloads } from "../../lib/liveStore";
import { BrandLogo } from "../../mooncellar-ui";
import "./tv.css";

export interface TvHudPrompt {
  key: "A" | "B" | "X" | "Y" | "MENU" | "VIEW" | "R3";
  label: string;
}

export interface TvNavItem {
  id: string;
  label: string;
  badge?: number;
}

export function TvShell({
  navItems,
  activeNavId,
  onSelectNav,
  quickOpen,
  onToggleQuick,
  onCloseQuick,
  onOpenDownloads,
  onOpenLogs,
  onOpenSettings,
  onOpenPackages,
  onSwitchToDesktop,
  onForceKillAll,
  runningCount,
  packageUpdatesCount,
  hudPrompts,
  gamepadName,
  runtimeLabel,
  children,
}: {
  navItems: TvNavItem[];
  activeNavId: string;
  onSelectNav: (id: string) => void;
  quickOpen: boolean;
  onToggleQuick: () => void;
  onCloseQuick: () => void;
  onOpenDownloads: () => void;
  onOpenLogs: () => void;
  onOpenSettings: () => void;
  onOpenPackages: () => void;
  onSwitchToDesktop: () => void;
  onForceKillAll: () => void;
  runningCount: number;
  packageUpdatesCount: number;
  hudPrompts: TvHudPrompt[];
  gamepadName: string | null;
  runtimeLabel: string;
  children: ReactNode;
}) {
  const { t } = useI18n();
  const downloads = useDownloads();

  const { activeCount, activeSpeed } = useMemo(() => {
    let count = 0;
    let speed = 0;
    for (const d of downloads) {
      if (isActiveDownload(d)) {
        count += 1;
        speed += d.speedBps || 0;
      }
    }
    return { activeCount: count, activeSpeed: speed };
  }, [downloads]);

  const renderGlyph = (key: TvHudPrompt["key"]) => {
    if (key === "A") return <span className="mch-gp-btn mch-gp-a">A</span>;
    if (key === "B") return <span className="mch-gp-btn mch-gp-b">B</span>;
    if (key === "X") return <span className="mch-gp-btn mch-gp-x">X</span>;
    if (key === "Y") return <span className="mch-gp-btn mch-gp-y">Y</span>;
    if (key === "MENU") return <span className="mch-gp-sys">☰</span>;
    if (key === "R3") return <span className="mch-gp-sys">R3</span>;
    return <span className="mch-gp-sys">VIEW</span>;
  };

  return (
    <div className="mch-tv-app">
      <header className="mch-tv-topbar">
        <div className="mch-tv-brand">
          <BrandLogo brand="mooncellarhub" variant="text" />
        </div>

        <nav className="mch-tv-nav-rail" aria-label={t("shell.sectionsAria")}>
          <span className="mch-gp-shoulder">LB</span>
          <div className="mch-tv-nav-tabs" role="tablist">
            {navItems.map((item) => {
              const active = item.id === activeNavId;
              return (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  className={`mch-tv-nav-tab${active ? " is-active" : ""}`}
                  onClick={() => onSelectNav(item.id)}
                >
                  <span>{item.label}</span>
                  {typeof item.badge === "number" && item.badge > 0 && (
                    <span className="mch-tv-nav-badge">{item.badge > 99 ? "99+" : item.badge}</span>
                  )}
                </button>
              );
            })}
          </div>
          <span className="mch-gp-shoulder">RB</span>
        </nav>

        <button
          type="button"
          className={`mch-tv-utility-pill${quickOpen ? " is-active" : ""}`}
          onClick={onToggleQuick}
          title={t("tv.quickUtilities")}
        >
          {activeCount > 0 && <span className="mch-tv-speed-dot" />}
          <span style={{ fontFamily: "var(--mc-font-mono)" }}>
            {activeCount > 0 && activeSpeed > 0
              ? formatSpeed(activeSpeed)
              : t("tv.quickUtilities")}
          </span>
          <span className="mch-gp-sys">VIEW</span>
        </button>
      </header>

      <main className="mch-tv-viewport">
        <div className="mch-tv-content">{children}</div>
      </main>

      {quickOpen && (
        <>
          <div
            className="mch-tv-overlay"
            style={{ background: "rgba(8, 10, 14, 0.35)" }}
            onClick={onCloseQuick}
          />
          <div className="mch-tv-quick-panel mc-modal" role="dialog" aria-label={t("tv.quickUtilities")}>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                paddingBottom: 8,
                borderBottom: "1px solid rgba(255,255,255,0.08)",
              }}
            >
              <span style={{ fontWeight: 800, fontSize: 14.5, color: "#fff" }}>
                {t("tv.quickUtilities")}
              </span>
              <span className="mch-gp-sys">VIEW</span>
            </div>

            <button
              type="button"
              className="mch-tv-drawer-btn mch-tv-focusable"
              data-mc-focusable=""
              onClick={() => {
                onCloseQuick();
                onOpenDownloads();
              }}
            >
              <span>↓ {t("downloads.title")}</span>
              {activeCount > 0 && (
                <span className="mch-tv-chip mch-tv-chip--cyan">
                  {activeSpeed > 0 ? formatSpeed(activeSpeed) : activeCount}
                </span>
              )}
            </button>

            <button
              type="button"
              className="mch-tv-drawer-btn mch-tv-focusable"
              data-mc-focusable=""
              onClick={() => {
                onCloseQuick();
                onOpenLogs();
              }}
            >
              <span>⚡ {t("tab.logs")}</span>
              <span style={{ fontSize: 12, color: "var(--color-text-muted)" }}>
                {t("tv.logsCount")}
              </span>
            </button>

            <button
              type="button"
              className="mch-tv-drawer-btn mch-tv-focusable"
              data-mc-focusable=""
              onClick={() => {
                onCloseQuick();
                onOpenSettings();
              }}
            >
              <span>⚙ {t("shell.settings")}</span>
            </button>

            {packageUpdatesCount > 0 && (
              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  onCloseQuick();
                  onOpenPackages();
                }}
              >
                <span>📦 {t("tab.packages")}</span>
                <span className="mch-tv-chip mch-tv-chip--attention">
                  {t("tv.updatesCount", { count: packageUpdatesCount })}
                </span>
              </button>
            )}

            <button
              type="button"
              className="mch-tv-drawer-btn mch-tv-focusable"
              data-mc-focusable=""
              onClick={() => {
                onCloseQuick();
                onSwitchToDesktop();
              }}
            >
              <span>🖥 {t("uiMode.switchToDesktop")}</span>
            </button>

            {runningCount > 0 && (
              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-drawer-btn--danger mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  onCloseQuick();
                  onForceKillAll();
                }}
              >
                <span>⏻ {t("tv.forceKillRunning")}</span>
                <span style={{ fontSize: 12 }}>
                  {t("tv.activeRunningCount", { count: runningCount })}
                </span>
              </button>
            )}
          </div>
        </>
      )}

      <footer className="mch-tv-hud">
        <div className="mch-tv-hud__prompts">
          {hudPrompts.map((p, idx) => (
            <span key={`${p.key}-${idx}`} className="mch-tv-hud__item">
              {renderGlyph(p.key)}
              <span>{p.label}</span>
            </span>
          ))}
        </div>
        <div className="mch-tv-hud__device">
          <span className="mch-tv-hud__dot" />
          <span>{gamepadName ? gamepadName.slice(0, 32) : runtimeLabel}</span>
        </div>
      </footer>
    </div>
  );
}
