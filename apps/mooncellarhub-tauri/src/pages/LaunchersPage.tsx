import { useEffect, useMemo, useRef, useState } from "react";
import { ImportModal } from "../components/ImportModal";
import { useI18n } from "../lib/i18n";
import {
  Box,
  Button,
  Icon,
  Input,
  Modal,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  FaugusImportOptions,
  FaugusSource,
  Launcher,
  LegacyHluSource,
  LegacyImportOptions,
} from "../types";

export function LaunchersPage({
  launchers,
  launcherIcons,
  faugusSources,
  legacyHlu,
  busy,
  onCreate,
  onEdit,
  onRun,
  onGenerate,
  onDelete,
  onImportFaugus,
  onImportLegacy,
  onNotify,
}: {
  launchers: Launcher[];
  launcherIcons: Record<string, string>;
  faugusSources: FaugusSource[];
  legacyHlu: LegacyHluSource | null;
  busy: boolean;
  onCreate: () => void;
  onEdit: (launcher: Launcher) => void;
  onRun: (name: string) => void;
  onGenerate: (kind: "scripts" | "desktop" | "all", only?: string) => void;
  onDelete: (name: string, scripts: boolean, desktop: boolean) => void;
  onImportFaugus: (options: FaugusImportOptions) => Promise<void>;
  onImportLegacy: (options: LegacyImportOptions) => Promise<void>;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<Launcher | null>(null);
  const [delScripts, setDelScripts] = useState(true);
  const [delDesktop, setDelDesktop] = useState(true);
  const [importOpen, setImportOpen] = useState(false);
  const [importMode, setImportMode] = useState<0 | 1>(0);
  const [openMenu, setOpenMenu] = useState<"import" | "build" | null>(null);
  const toolbarRef = useRef<HTMLDivElement>(null);

  const faugusCount = useMemo(
    () => faugusSources.reduce((acc, s) => acc + s.gamesCount, 0),
    [faugusSources],
  );
  const legacyCount = legacyHlu?.launchersCount ?? 0;

  useEffect(() => {
    if (!openMenu) return;
    const onPointerDown = (event: PointerEvent) => {
      if (toolbarRef.current && !toolbarRef.current.contains(event.target as Node)) {
        setOpenMenu(null);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpenMenu(null);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return launchers;
    return launchers.filter(
      (l) =>
        l.name.toLowerCase().includes(q) ||
        l.info.type.toLowerCase().includes(q) ||
        (l.info.category ?? "").toLowerCase().includes(q),
    );
  }, [launchers, query]);

  return (
    <>
      <Box>
        <div className="mc-row" ref={toolbarRef}>
          <Button kind="accent" onClick={onCreate} disabled={busy}>
            {t("launchers.new")}
          </Button>

          <div className="mch-popover-anchor">
            <Button
              onClick={() => setOpenMenu((m) => (m === "import" ? null : "import"))}
              disabled={busy}
            >
              {t("launchers.import")} ▾
            </Button>
            {openMenu === "import" && (
              <div className="mch-popover" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setImportMode(0);
                    setImportOpen(true);
                  }}
                >
                  <span>{t("launchers.importFromFaugus")}</span>
                  {faugusCount > 0 && <span className="mch-popover__badge">{faugusCount}</span>}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    setImportMode(1);
                    setImportOpen(true);
                  }}
                >
                  <span>{t("launchers.importFromHlu")}</span>
                  {legacyCount > 0 && <span className="mch-popover__badge">{legacyCount}</span>}
                </button>
              </div>
            )}
          </div>

          <div className="mch-popover-anchor">
            <Button
              onClick={() => setOpenMenu((m) => (m === "build" ? null : "build"))}
              disabled={busy}
            >
              {t("launchers.build")} ▾
            </Button>
            {openMenu === "build" && (
              <div className="mch-popover" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    onGenerate("all");
                  }}
                >
                  <span>{t("launchers.buildAll")}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    onGenerate("scripts");
                  }}
                >
                  <span>{t("launchers.scriptsAll")}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  data-mc-focusable=""
                  className="mch-popover__item"
                  onClick={() => {
                    setOpenMenu(null);
                    onGenerate("desktop");
                  }}
                >
                  <span>{t("launchers.desktopAll")}</span>
                </button>
              </div>
            )}
          </div>
        </div>

        <Input
          value={query}
          onChange={setQuery}
          placeholder={t("launchers.searchPlaceholder")}
        />

        {filtered.length === 0 ? (
          <p className="mc-caption">
            {launchers.length === 0
              ? t("launchers.empty")
              : t("launchers.emptyFilter")}
          </p>
        ) : (
          <div className="mch-list">
            {filtered.map((launcher) => {
              const iconSrc = launcherIcons[launcher.name];
              return (
                <div key={launcher.name} className="mch-list-row">
                  {iconSrc ? (
                    <img className="mch-icon-thumb" src={iconSrc} alt="" draggable={false} />
                  ) : (
                    <div className="mch-icon-thumb">HUB</div>
                  )}
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{launcher.name}</span>
                      <StatusBadge tone="accent">{launcher.info.type}</StatusBadge>
                      {launcher.info.category && <StatusBadge>{launcher.info.category}</StatusBadge>}
                      {launcher.settings.length > 0 && (
                        <StatusBadge tone="positive">
                          {t("launchers.settingsCount", { count: launcher.settings.length })}
                        </StatusBadge>
                      )}
                    </div>
                    <span className="mch-list-row__sub">
                      {launcher.info.exec ||
                        launcher.info.rom ||
                        launcher.info.id ||
                        launcher.info.executable ||
                        "—"}
                    </span>
                  </div>
                  <div className="mc-row">
                    <Button kind="accent" onClick={() => onRun(launcher.name)} disabled={busy}>
                      <Icon name="play" size={14} />
                      {t("launchers.run")}
                    </Button>
                    <Button onClick={() => onEdit(launcher)} disabled={busy}>
                      {t("launchers.edit")}
                    </Button>
                    <Button onClick={() => onGenerate("all", launcher.name)} disabled={busy}>
                      {t("launchers.build")}
                    </Button>
                    <Button
                      kind="danger"
                      onClick={() => {
                        setDeleteTarget(launcher);
                        setDelScripts(true);
                        setDelDesktop(true);
                      }}
                      disabled={busy}
                    >
                      {t("common.delete")}
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Box>

      <Modal
        open={Boolean(deleteTarget)}
        title={t("launchers.deleteTitle", { name: deleteTarget?.name ?? "" })}
        onClose={() => setDeleteTarget(null)}
        footer={
          <>
            <Button
              kind="danger"
              onClick={() => {
                if (!deleteTarget) return;
                onDelete(deleteTarget.name, delScripts, delDesktop);
                setDeleteTarget(null);
              }}
            >
              {t("common.delete")}
            </Button>
            <Button kind="ghost" onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
          </>
        }
      >
        <p className="mc-caption">
          {t("launchers.deleteDesc")}
        </p>
        <ToggleSwitch
          label={t("launchers.deleteScript")}
          checked={delScripts}
          onChange={setDelScripts}
        />
        <ToggleSwitch
          label={t("launchers.deleteDesktop")}
          checked={delDesktop}
          onChange={setDelDesktop}
        />
      </Modal>

      <ImportModal
        open={importOpen}
        initialMode={importMode}
        faugusSources={faugusSources}
        legacyHlu={legacyHlu}
        busy={busy}
        onClose={() => setImportOpen(false)}
        onImportFaugus={onImportFaugus}
        onImportLegacy={onImportLegacy}
        onNotify={onNotify}
      />
    </>
  );
}
