import type { ReactNode } from "react";
import { useMemo } from "react";
import { formatSpeed, isActiveDownload } from "../../lib/downloads";
import { useI18n } from "../../lib/i18n";
import { useDownloads } from "../../lib/liveStore";
import { BrandLogo, GamepadGlyph, TvHud, type TvHudPrompt } from "../../mooncellar-ui";
import "./tv.css";

export type { TvHudPrompt };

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

  return (
    <div className="mch-tv-app">
      <header className="mch-tv-topbar">
        <div className="mch-tv-brand">
          <BrandLogo brand="mooncellarhub" variant="text" />
        </div>

        <nav className="mch-tv-nav-rail" aria-label={t("shell.sectionsAria")}>
          <GamepadGlyph button="LB" />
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
          <GamepadGlyph button="RB" />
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
          <GamepadGlyph button="VIEW" />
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
            <div className="mch-tv-quick-panel__head">
              <span>{t("tv.quickUtilities")}</span>
              <GamepadGlyph button="VIEW" />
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

      <TvHud
        prompts={hudPrompts}
        deviceLabel={gamepadName ? gamepadName.slice(0, 32) : runtimeLabel}
        connected={Boolean(gamepadName)}
      />
    </div>
  );
}
