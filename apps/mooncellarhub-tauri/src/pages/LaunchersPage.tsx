import { useMemo, useState } from "react";
import { ImportModal } from "../components/ImportModal";
import {
  Box,
  Button,
  Icon,
  Input,
  Modal,
  SectionTitle,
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
  const [query, setQuery] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<Launcher | null>(null);
  const [delScripts, setDelScripts] = useState(true);
  const [delDesktop, setDelDesktop] = useState(true);
  const [importOpen, setImportOpen] = useState(false);
  const [importMode, setImportMode] = useState<0 | 1>(0);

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
        <div className="mc-row mc-row--between">
          <SectionTitle>Лаунчеры ({launchers.length})</SectionTitle>
          <div className="mc-row">
            <Button kind="accent" onClick={onCreate} disabled={busy}>
              Новый лаунчер
            </Button>
            <Button
              onClick={() => {
                setImportMode(faugusSources.length > 0 ? 0 : legacyHlu ? 1 : 0);
                setImportOpen(true);
              }}
              disabled={busy}
            >
              Импорт
            </Button>
            <Button onClick={() => onGenerate("scripts")} disabled={busy}>
              Скрипты (все)
            </Button>
            <Button onClick={() => onGenerate("desktop")} disabled={busy}>
              .desktop (все)
            </Button>
            <Button onClick={() => onGenerate("all")} disabled={busy}>
              Собрать всё
            </Button>
          </div>
        </div>

        <Input
          value={query}
          onChange={setQuery}
          placeholder="Поиск по названию, типу (wine/proton/umu/legendary/retroarch/linux) или категории..."
        />

        {(faugusSources.length > 0 || (legacyHlu && legacyHlu.launchersCount > 0)) && (
          <div className="mc-row mc-row--between">
            <span className="mc-caption">
              Обнаружены внешние библиотеки:
              {faugusSources.length > 0 &&
                ` Faugus (${faugusSources.reduce((acc, s) => acc + s.gamesCount, 0)} игр)`}
              {faugusSources.length > 0 && legacyHlu && legacyHlu.launchersCount > 0 ? " ·" : ""}
              {legacyHlu &&
                legacyHlu.launchersCount > 0 &&
                ` старый HLU (${legacyHlu.launchersCount} лаунчеров)`}
            </span>
            <div className="mc-row">
              {faugusSources.length > 0 && (
                <Button
                  kind="ghost"
                  onClick={() => {
                    setImportMode(0);
                    setImportOpen(true);
                  }}
                  disabled={busy}
                >
                  Импорт из Faugus
                </Button>
              )}
              {legacyHlu && legacyHlu.launchersCount > 0 && (
                <Button
                  kind="ghost"
                  onClick={() => {
                    setImportMode(1);
                    setImportOpen(true);
                  }}
                  disabled={busy}
                >
                  Импорт из HLU
                </Button>
              )}
            </div>
          </div>
        )}

        {filtered.length === 0 ? (
          <p className="mc-caption">
            {launchers.length === 0
              ? "Лаунчеров пока нет. Нажмите «Новый лаунчер», чтобы добавить первую игру."
              : "Ничего не найдено по текущему фильтру."}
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
                          {launcher.settings.length} настр.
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
                      Запуск
                    </Button>
                    <Button onClick={() => onEdit(launcher)} disabled={busy}>
                      Изменить
                    </Button>
                    <Button onClick={() => onGenerate("all", launcher.name)} disabled={busy}>
                      Собрать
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
                      Удалить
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
        title={`Удалить «${deleteTarget?.name ?? ""}»?`}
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
              Удалить
            </Button>
            <Button kind="ghost" onClick={() => setDeleteTarget(null)}>
              Отмена
            </Button>
          </>
        }
      >
        <p className="mc-caption">
          Запись будет удалена из launchers.json. Дополнительно можно очистить сгенерированные файлы:
        </p>
        <ToggleSwitch
          label="Удалить сгенерированный .sh скрипт"
          checked={delScripts}
          onChange={setDelScripts}
        />
        <ToggleSwitch
          label="Удалить ярлык .desktop"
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
