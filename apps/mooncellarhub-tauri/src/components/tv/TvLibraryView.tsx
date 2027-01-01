import { useEffect, useMemo, useState } from "react";
import { useI18n } from "../../lib/i18n";
import { artworkSrc } from "../../lib/tauri";
import type { TvLibraryViewMode } from "../../lib/uiMode";
import { GamepadGlyph, type TvHudPrompt } from "../../mooncellar-ui";
import type {
  Launcher,
  LauncherArtwork,
  LauncherExportStatus,
  RunningLauncher,
} from "../../types";

function formatHours(seconds: number): string {
  if (!seconds || seconds < 60) return "< 1m";
  if (seconds < 3600) return `${Math.round(seconds / 60)}m`;
  return `${(seconds / 3600).toFixed(1)} h`;
}

function makeInitials(name: string): string {
  const words = name
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) return words[0].slice(0, 3).toUpperCase();
  return words
    .slice(0, 3)
    .map((w) => w[0])
    .join("")
    .toUpperCase();
}

export function TvLibraryView({
  launchers,
  launcherArtwork,
  launcherExports,
  artworkRev,
  artworkRevs,
  launcherPlaytime,
  runningLaunchers,
  viewMode,
  onCycleViewMode,
  onCreate,
  onEdit,
  onRun,
  onStop,
  onToggleFavorite,
  onGenerate,
  onDelete,
  onHudChange,
  actionSignal,
}: {
  launchers: Launcher[];
  launcherArtwork: Record<string, LauncherArtwork>;
  launcherExports: Record<string, LauncherExportStatus>;
  artworkRev: number;
  artworkRevs: Record<string, number>;
  launcherPlaytime: Record<string, number>;
  runningLaunchers: RunningLauncher[];
  viewMode: TvLibraryViewMode;
  onCycleViewMode: (delta?: number) => void;
  onCreate: () => void;
  onEdit: (launcher: Launcher) => void;
  onRun: (name: string) => void;
  onStop: (name: string) => void;
  onToggleFavorite: (name: string, favorite: boolean) => void;
  onGenerate: (kind: "scripts" | "desktop" | "steam", only?: string) => void;
  onDelete: (name: string, scripts: boolean, desktop: boolean, prefix?: boolean) => void;
  onHudChange: (prompts: TvHudPrompt[]) => void;
  actionSignal: { type: string; seq: number } | null;
}) {
  const { t } = useI18n();
  const [subtabIdx, setSubtabIdx] = useState(0);
  const [focusedName, setFocusedName] = useState<string | null>(null);
  const [drawerLauncher, setDrawerLauncher] = useState<Launcher | null>(null);

  const runningMap = useMemo(() => {
    const map = new Map<string, RunningLauncher>();
    for (const r of runningLaunchers) map.set(r.name, r);
    return map;
  }, [runningLaunchers]);

  const categories = useMemo(() => {
    const cats = Array.from(
      new Set(launchers.map((l) => (l.info.category ?? "").trim()).filter(Boolean)),
    ).sort((a, b) => a.localeCompare(b));
    return [
      { id: "__all__", label: t("tv.allGames", { count: launchers.length }) },
      {
        id: "__fav__",
        label: t("tv.favorites", {
          count: launchers.filter((l) => Boolean(l.info.favorite)).length,
        }),
      },
      ...cats.map((c) => ({ id: c, label: c })),
    ];
  }, [launchers, t]);

  const safeSubtabIdx = Math.min(subtabIdx, Math.max(0, categories.length - 1));
  const activeCat = categories[safeSubtabIdx]?.id ?? "__all__";

  const filtered = useMemo(() => {
    const base =
      activeCat === "__all__"
        ? launchers
        : activeCat === "__fav__"
          ? launchers.filter((l) => Boolean(l.info.favorite))
          : launchers.filter((l) => (l.info.category ?? "").trim() === activeCat);
    return [...base].sort((a, b) => {
      const af = a.info.favorite ? 1 : 0;
      const bf = b.info.favorite ? 1 : 0;
      if (af !== bf) return bf - af;
      return a.name.localeCompare(b.name);
    });
  }, [launchers, activeCat]);

  const focusedLauncher = useMemo(() => {
    if (focusedName) {
      const found = filtered.find((l) => l.name === focusedName);
      if (found) return found;
    }
    return filtered[0] ?? null;
  }, [filtered, focusedName]);

  // React to gamepad signals from App (X, Y, LT, RT, Menu, Back)
  useEffect(() => {
    if (!actionSignal) return;
    if (actionSignal.type === "prev_subtab") {
      setSubtabIdx((i) => (i - 1 + categories.length) % categories.length);
    } else if (actionSignal.type === "next_subtab") {
      setSubtabIdx((i) => (i + 1) % categories.length);
    } else if (actionSignal.type === "menu") {
      if (drawerLauncher) {
        setDrawerLauncher(null);
      } else if (focusedLauncher) {
        setDrawerLauncher(focusedLauncher);
      }
    } else if (actionSignal.type === "back" && drawerLauncher) {
      setDrawerLauncher(null);
    } else if (actionSignal.type === "action_x" && focusedLauncher && !drawerLauncher) {
      onEdit(focusedLauncher);
    } else if (actionSignal.type === "action_y" && focusedLauncher && !drawerLauncher) {
      onToggleFavorite(focusedLauncher.name, !focusedLauncher.info.favorite);
    }
  }, [actionSignal]);

  // Keep dynamic bottom HUD synced
  useEffect(() => {
    if (drawerLauncher) {
      onHudChange([
        { key: "A", label: t("tv.hudSelect") },
        { key: "B", label: t("tv.hudBack") },
      ]);
      return;
    }
    if (focusedLauncher) {
      const isRunning = runningMap.has(focusedLauncher.name);
      onHudChange([
        { key: "A", label: isRunning ? t("tv.hudStop") : t("tv.hudPlay") },
        { key: "X", label: t("tv.hudEdit") },
        { key: "Y", label: t("tv.hudFavorite") },
        { key: "MENU", label: t("tv.hudActions") },
        { key: "R3", label: t("tv.hudView") },
        { key: "VIEW", label: t("tv.hudQuickMenu") },
      ]);
    } else {
      onHudChange([
        { key: "A", label: t("tv.addNewGame") },
        { key: "R3", label: t("tv.hudView") },
        { key: "VIEW", label: t("tv.hudQuickMenu") },
      ]);
    }
  }, [drawerLauncher, focusedLauncher, runningMap, onHudChange, t]);

  const viewLabel =
    viewMode === "posters"
      ? t("tv.viewPosters")
      : viewMode === "banners"
        ? t("tv.viewBanners")
        : t("tv.viewList");

  const heroArt = focusedLauncher ? launcherArtwork[focusedLauncher.name] : undefined;
  const heroRev = focusedLauncher
    ? artworkRev + (artworkRevs[focusedLauncher.name] ?? 0)
    : artworkRev;
  const heroBgSrc =
    artworkSrc(heroArt?.hero, heroRev) ||
    artworkSrc(heroArt?.banner, heroRev) ||
    artworkSrc(heroArt?.poster, heroRev);
  const heroRunning = focusedLauncher ? runningMap.get(focusedLauncher.name) : undefined;
  const heroExport = focusedLauncher ? launcherExports[focusedLauncher.name] : undefined;
  const heroSeconds = focusedLauncher ? (launcherPlaytime[focusedLauncher.name] ?? 0) : 0;

  return (
    <>
      <div className="mch-tv-library">
        <div className="mch-tv-library__head">
          <div className="mch-tv-subbar">
        <div className="mch-tv-subtabs">
          <GamepadGlyph button="LT" />
          {categories.map((cat, idx) => (
            <button
              key={cat.id}
              type="button"
              className={`mch-tv-subtab${idx === safeSubtabIdx ? " is-active" : ""}`}
              onClick={() => setSubtabIdx(idx)}
            >
              {cat.label}
            </button>
          ))}
          <GamepadGlyph button="RT" />
        </div>

        <div className="mch-tv-subbar-right">
          <button
            type="button"
            className="mch-tv-view-switcher"
            tabIndex={-1}
            onClick={() => onCycleViewMode(1)}
          >
            <GamepadGlyph button="R3" />
            <span className="mch-tv-view-switcher__arrow">◀</span>
            <span>{viewLabel}</span>
            <span className="mch-tv-view-switcher__arrow">▶</span>
          </button>
        </div>
      </div>

      {focusedLauncher && (
        <section className="mch-tv-hero">
          {heroBgSrc && (
            <img className="mch-tv-hero__backdrop" src={heroBgSrc} alt="" aria-hidden="true" />
          )}
          <div className="mch-tv-hero__scrim" />
          <div className="mch-tv-hero__info">
            <div
              className={`mch-tv-hero__eyebrow${heroRunning ? " mch-tv-hero__eyebrow--running" : ""}`}
            >
              <span>● {heroRunning ? t("tv.runningNow") : t("tv.readyToLaunch")}</span>
              <span>·</span>
              <span>{(focusedLauncher.info.type || "native").toUpperCase()}</span>
            </div>
            <h1 className="mch-tv-hero__title">{focusedLauncher.name}</h1>
            <div className="mch-tv-hero__meta">
              <span className="mch-tv-chip mch-tv-chip--positive">
                {t("tv.playtime", { value: formatHours(heroSeconds) })}
              </span>
              <span className="mch-tv-chip">
                {heroExport?.steam
                  ? t("tv.exportedSteam")
                  : heroExport?.desktop
                    ? t("tv.exportedDesktop")
                    : t("tv.notExported")}
              </span>
              {focusedLauncher.info.category && (
                <span className="mch-tv-chip mch-tv-chip--cyan">
                  {focusedLauncher.info.category}
                </span>
              )}
            </div>
          </div>

          <div className="mch-tv-hero__actions">
            <button
              type="button"
              className={`mch-tv-cta ${heroRunning ? "mch-tv-cta--stop" : "mch-tv-cta--play"}`}
              onClick={() =>
                heroRunning ? onStop(focusedLauncher.name) : onRun(focusedLauncher.name)
              }
            >
              <GamepadGlyph button="A" />
              <span>{heroRunning ? t("tv.stopGame") : t("tv.playNow")}</span>
            </button>
            <button
              type="button"
              className="mch-tv-cta mch-tv-cta--secondary"
              onClick={() => onEdit(focusedLauncher)}
            >
              <GamepadGlyph button="X" />
              <span>{t("tv.hudEdit")}</span>
            </button>
            <button
              type="button"
              className="mch-tv-cta mch-tv-cta--secondary"
              onClick={() => setDrawerLauncher(focusedLauncher)}
            >
              <GamepadGlyph button="MENU" />
              <span>{t("tv.actions")}</span>
            </button>
          </div>
        </section>
      )}
        </div>

        <div className="mch-tv-library__scroll">
      {filtered.length === 0 && (
        <p className="mc-caption" style={{ fontSize: 15 }}>
          {t("tv.noLaunchers")}
        </p>
      )}

      <div
        className={`mch-tv-grid${
          viewMode === "banners" ? " is-banners" : viewMode === "list" ? " is-list" : ""
        }`}
      >
        {filtered.map((launcher) => {
          const art = launcherArtwork[launcher.name];
          const rev = artworkRev + (artworkRevs[launcher.name] ?? 0);
          const imgSrc =
            viewMode === "posters"
              ? artworkSrc(art?.poster, rev) || artworkSrc(art?.banner, rev)
              : artworkSrc(art?.banner, rev) ||
                artworkSrc(art?.hero, rev) ||
                artworkSrc(art?.poster, rev);
          const isRunning = runningMap.has(launcher.name);
          const isFav = Boolean(launcher.info.favorite);
          const exportInfo = launcherExports[launcher.name];
          const seconds = launcherPlaytime[launcher.name] ?? 0;
          const isSelected = focusedLauncher?.name === launcher.name;

          return (
            <button
              key={launcher.name}
              type="button"
              className={`mch-tv-card mch-tv-focusable${isSelected ? " is-selected" : ""}`}
              data-mc-focusable=""
              onFocus={() => setFocusedName(launcher.name)}
              onClick={(e) => {
                if (e.detail > 0) {
                  document.querySelectorAll("[data-mc-focused='true']").forEach((prev) => {
                    if (prev !== e.currentTarget) prev.removeAttribute("data-mc-focused");
                  });
                  e.currentTarget.setAttribute("data-mc-focused", "true");
                  setFocusedName(launcher.name);
                  return;
                }
                if (isRunning) onStop(launcher.name);
                else onRun(launcher.name);
              }}
            >
              <div className="mch-tv-card__art">
                {imgSrc && <img className="mch-tv-card__img" src={imgSrc} alt="" loading="lazy" />}
                <div className="mch-tv-card__art-top">
                  <span className="mch-tv-card__runner">
                    {launcher.info.type || "native"}
                  </span>
                  {isFav && <span className="mch-tv-card__fav">★</span>}
                </div>
                {!imgSrc && (
                  <div className="mch-tv-card__emblem">{makeInitials(launcher.name)}</div>
                )}
              </div>

              <div className="mch-tv-card__body">
                <div className="mch-tv-card__title">{launcher.name}</div>
                <div className="mch-tv-card__sub">
                  {isRunning ? (
                    <span className="mch-tv-card__running">{t("tv.runningNow")}</span>
                  ) : (
                    <span>{formatHours(seconds)}</span>
                  )}
                  <span style={{ fontFamily: "var(--mc-font-mono)" }}>
                    {exportInfo?.steam ? "Steam ✓" : exportInfo?.desktop ? "Desktop" : "Local"}
                  </span>
                </div>
              </div>
            </button>
          );
        })}

        <button
          type="button"
          className="mch-tv-card mch-tv-focusable"
          data-mc-focusable=""
          onClick={onCreate}
        >
          <div
            className="mch-tv-card__art"
            style={{
              background: "rgba(105, 81, 238, 0.14)",
              justifyContent: "center",
              alignItems: "center",
            }}
          >
            <div style={{ fontSize: 34, fontWeight: 300, color: "#9b8aff" }}>＋</div>
          </div>
          <div className="mch-tv-card__body">
            <div className="mch-tv-card__title">{t("tv.addNewGame")}</div>
            <div className="mch-tv-card__sub">
              <span>{t("tv.addNewGameSub")}</span>
            </div>
          </div>
        </button>
      </div>
        </div>
      </div>

      {drawerLauncher && (
        <div
          className="mch-tv-overlay"
          onClick={(e) => {
            if (e.target === e.currentTarget) setDrawerLauncher(null);
          }}
        >
          <div className="mch-tv-drawer mc-modal" role="dialog" aria-label={t("tv.gameActions")}>
            <div className="mch-tv-drawer__head">
              <span className="mch-tv-drawer__eyebrow">{t("tv.gameActions")} · ☰</span>
              <h2 className="mch-tv-drawer__title">{drawerLauncher.name}</h2>
            </div>

            <div className="mch-tv-drawer__list">
              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  const target = drawerLauncher;
                  setDrawerLauncher(null);
                  if (runningMap.has(target.name)) onStop(target.name);
                  else onRun(target.name);
                }}
              >
                <span>
                  {runningMap.has(drawerLauncher.name) ? `■ ${t("tv.stopGame")}` : `▶ ${t("tv.playNow")}`}
                </span>
                <GamepadGlyph button="A" />
              </button>

              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  const target = drawerLauncher;
                  setDrawerLauncher(null);
                  onEdit(target);
                }}
              >
                <span>✎ {t("tv.hudEdit")}</span>
                <GamepadGlyph button="X" />
              </button>

              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  const target = drawerLauncher;
                  setDrawerLauncher(null);
                  onToggleFavorite(target.name, !target.info.favorite);
                }}
              >
                <span>★ {t("tv.hudFavorite")}</span>
                <GamepadGlyph button="Y" />
              </button>

              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  const name = drawerLauncher.name;
                  setDrawerLauncher(null);
                  onGenerate("steam", name);
                }}
              >
                <span>⊞ {t("tv.exportedSteam")}</span>
              </button>

              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  const name = drawerLauncher.name;
                  setDrawerLauncher(null);
                  onGenerate("desktop", name);
                }}
              >
                <span>❏ {t("tv.exportedDesktop")}</span>
              </button>

              <button
                type="button"
                className="mch-tv-drawer-btn mch-tv-drawer-btn--danger mch-tv-focusable"
                data-mc-focusable=""
                onClick={() => {
                  const name = drawerLauncher.name;
                  setDrawerLauncher(null);
                  onDelete(name, true, true, false);
                }}
              >
                <span>✕ {t("common.delete")}</span>
              </button>
            </div>

            <div
              style={{
                marginTop: "auto",
                fontSize: 12.5,
                color: "var(--color-text-muted)",
                display: "flex",
                alignItems: "center",
                gap: 8,
              }}
            >
              <GamepadGlyph button="B" />
              <span>{t("tv.closeDrawer")}</span>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
