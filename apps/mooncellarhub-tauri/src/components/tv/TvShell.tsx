import type { ReactNode } from "react";
import { useEffect, useMemo, useRef } from "react";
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

type QuickIconName = "downloads" | "logs" | "settings" | "packages" | "desktop" | "power";

function QuickMenuIcon({ name }: { name: QuickIconName }) {
  const common = {
    width: 16,
    height: 16,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.85,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className: "mch-tv-drawer-btn__icon",
    "aria-hidden": true,
  };

  switch (name) {
    case "downloads":
      return (
        <svg {...common}>
          <path d="M12 4v11" />
          <path d="m7.5 11.5 4.5 4.5 4.5-4.5" />
          <path d="M5 19.5h14" />
        </svg>
      );
    case "logs":
      return (
        <svg {...common}>
          <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
          <path d="m8 10 2.5 2L8 14" />
          <path d="M13 14h3.5" />
        </svg>
      );
    case "settings":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c0 .69.4 1.31 1.03 1.58.15.06.31.1.48.1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z" />
        </svg>
      );
    case "packages":
      return (
        <svg {...common}>
          <path d="m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Z" />
          <path d="M12 12 20 7.5" />
          <path d="M12 12v9" />
          <path d="M12 12 4 7.5" />
        </svg>
      );
    case "desktop":
      return (
        <svg {...common}>
          <rect x="3" y="4.5" width="18" height="12" rx="2" />
          <path d="M8.5 20h7" />
          <path d="M12 16.5V20" />
        </svg>
      );
    case "power":
      return (
        <svg {...common}>
          <path d="M12 3.5v8" />
          <path d="M6.8 6.8a7.5 7.5 0 1 0 10.4 0" />
        </svg>
      );
  }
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
  void runtimeLabel;
  const downloads = useDownloads();
  const quickPanelRef = useRef<HTMLDivElement | null>(null);
  const prevFocusRef = useRef<HTMLElement | null>(null);

  // Move gamepad focus into Quick Menu on open, and restore previous focus on close.
  useEffect(() => {
    if (quickOpen) {
      const prev =
        document.querySelector<HTMLElement>("[data-mc-focused='true']") ??
        (document.activeElement instanceof HTMLElement ? document.activeElement : null);
      if (prev && !quickPanelRef.current?.contains(prev)) {
        prevFocusRef.current = prev;
      }
      const raf = requestAnimationFrame(() => {
        const panel = quickPanelRef.current;
        if (!panel) return;
        const first = panel.querySelector<HTMLElement>("[data-mc-focusable]:not([disabled])");
        if (!first) return;
        document.querySelectorAll("[data-mc-focused='true']").forEach((el) => {
          el.removeAttribute("data-mc-focused");
        });
        first.setAttribute("data-mc-focused", "true");
        first.focus({ preventScroll: true });
      });
      return () => cancelAnimationFrame(raf);
    }

    const prev = prevFocusRef.current;
    prevFocusRef.current = null;
    if (prev && prev.isConnected && prev.hasAttribute("data-mc-focusable")) {
      document.querySelectorAll("[data-mc-focused='true']").forEach((el) => {
        el.removeAttribute("data-mc-focused");
      });
      prev.setAttribute("data-mc-focused", "true");
      prev.focus({ preventScroll: true });
    }
  }, [quickOpen]);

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
  const quickTotalBadge = activeCount + packageUpdatesCount + runningCount;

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
          {quickTotalBadge > 0 && (
            <span className="mch-tv-nav-badge">
              {quickTotalBadge > 99 ? "99+" : quickTotalBadge}
            </span>
          )}
          <GamepadGlyph button="VIEW" />
        </button>
      </header>

      {quickOpen && (
        <>
          <div
            className="mch-tv-overlay"
            style={{ background: "rgba(8, 10, 14, 0.35)" }}
            onClick={onCloseQuick}
          />
          <div
            ref={quickPanelRef}
            className="mch-tv-quick-panel mc-modal"
            role="dialog"
            aria-label={t("tv.quickUtilities")}
          >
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
              <span className="mch-tv-drawer-btn__label">
                <QuickMenuIcon name="downloads" />
                <span>{t("downloads.title")}</span>
              </span>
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
              <span className="mch-tv-drawer-btn__label">
                <QuickMenuIcon name="logs" />
                <span>{t("tab.logs")}</span>
              </span>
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
              <span className="mch-tv-drawer-btn__label">
                <QuickMenuIcon name="settings" />
                <span>{t("shell.settings")}</span>
              </span>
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
                <span className="mch-tv-drawer-btn__label">
                  <QuickMenuIcon name="packages" />
                  <span>{t("tab.packages")}</span>
                </span>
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
              <span className="mch-tv-drawer-btn__label">
                <QuickMenuIcon name="desktop" />
                <span>{t("uiMode.switchToDesktop")}</span>
              </span>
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
                <span className="mch-tv-drawer-btn__label">
                  <QuickMenuIcon name="power" />
                  <span>{t("tv.forceKillRunning")}</span>
                </span>
                <span style={{ fontSize: 12 }}>
                  {t("tv.activeRunningCount", { count: runningCount })}
                </span>
              </button>
            )}
          </div>
        </>
      )}

      <main className="mch-tv-viewport">
        <div className="mch-tv-content">{children}</div>
      </main>

      <TvHud
        prompts={hudPrompts}
        deviceLabel={gamepadName ? gamepadName.slice(0, 32) : t("tv.noGamepad")}
        connected={Boolean(gamepadName)}
      />
    </div>
  );
}
