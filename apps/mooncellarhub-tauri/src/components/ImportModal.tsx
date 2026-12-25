import { useEffect, useState } from "react";
import { invokeOrFallback } from "../lib/tauri";
import {
  Button,
  Input,
  Modal,
  SectionTitle,
  Segmented,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import type {
  FaugusImportOptions,
  FaugusImportPreview,
  FaugusSource,
  LegacyHluSource,
  LegacyImportOptions,
  LegacyImportPreview,
} from "../types";

export function ImportModal({
  open,
  initialMode = 0,
  faugusSources,
  legacyHlu,
  busy,
  onClose,
  onImportFaugus,
  onImportLegacy,
  onNotify,
}: {
  open: boolean;
  initialMode?: 0 | 1;
  faugusSources: FaugusSource[];
  legacyHlu: LegacyHluSource | null;
  busy: boolean;
  onClose: () => void;
  onImportFaugus: (options: FaugusImportOptions) => Promise<void>;
  onImportLegacy: (options: LegacyImportOptions) => Promise<void>;
  onNotify: (title: string, text: string) => void;
}) {
  const [mode, setMode] = useState<number>(initialMode);

  // Faugus state
  const [faugusDataDir, setFaugusDataDir] = useState("");
  const [faugusConfigDir, setFaugusConfigDir] = useState<string | null>(null);
  const [faugusPreview, setFaugusPreview] = useState<FaugusImportPreview | null>(null);
  const [faugusSelected, setFaugusSelected] = useState<Record<string, boolean>>({});
  const [faugusOverwrite, setFaugusOverwrite] = useState(false);
  const [faugusIncludeHidden, setFaugusIncludeHidden] = useState(false);
  const [faugusIncludeSteam, setFaugusIncludeSteam] = useState(false);
  const [faugusImportIcons, setFaugusImportIcons] = useState(true);
  const [faugusRegisterPrefixes, setFaugusRegisterPrefixes] = useState(true);
  const [faugusGenerateFiles, setFaugusGenerateFiles] = useState(true);

  // Legacy HLU state
  const [legacyDir, setLegacyDir] = useState("~/.local/share/Hist");
  const [legacyPreview, setLegacyPreview] = useState<LegacyImportPreview | null>(null);
  const [legacySelected, setLegacySelected] = useState<Record<string, boolean>>({});
  const [legacyOverwrite, setLegacyOverwrite] = useState(false);
  const [legacyPrefixes, setLegacyPrefixes] = useState(true);
  const [legacyRunners, setLegacyRunners] = useState(true);
  const [legacyIcons, setLegacyIcons] = useState(true);
  const [legacyCatalog, setLegacyCatalog] = useState(true);
  const [legacyGenerateFiles, setLegacyGenerateFiles] = useState(true);

  const [loadingFaugus, setLoadingFaugus] = useState(false);
  const [loadingLegacy, setLoadingLegacy] = useState(false);

  const scanFaugus = async (dataDir: string, configDir: string | null) => {
    if (!dataDir.trim()) return;
    setLoadingFaugus(true);
    try {
      const preview = await invokeOrFallback<FaugusImportPreview | null>(
        "faugus_preview_import",
        { dataDir: dataDir.trim(), configDir },
        () => null,
      );
      setFaugusPreview(preview);
      if (preview) {
        const nextSel: Record<string, boolean> = {};
        for (const g of preview.games) {
          if (!g.hidden && !g.isSteam && !g.alreadyExists) {
            nextSel[g.gameid] = true;
          }
        }
        setFaugusSelected(nextSel);
      }
    } catch (err) {
      setFaugusPreview(null);
      onNotify("Faugus импорт", String(err));
    } finally {
      setLoadingFaugus(false);
    }
  };

  const scanLegacy = async (sourceDir: string) => {
    if (!sourceDir.trim()) return;
    setLoadingLegacy(true);
    try {
      const preview = await invokeOrFallback<LegacyImportPreview | null>(
        "legacy_preview_import",
        { sourceDir: sourceDir.trim() },
        () => null,
      );
      setLegacyPreview(preview);
      if (preview) {
        const nextSel: Record<string, boolean> = {};
        for (const l of preview.launchers) {
          if (!l.alreadyExists) {
            nextSel[l.name] = true;
          }
        }
        setLegacySelected(nextSel);
      }
    } catch (err) {
      setLegacyPreview(null);
      onNotify("HLU импорт", String(err));
    } finally {
      setLoadingLegacy(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setMode(initialMode);

    const nextFaugusData = faugusDataDir || faugusSources[0]?.dataDir || "";
    const nextFaugusCfg = faugusDataDir ? faugusConfigDir : (faugusSources[0]?.configDir ?? null);
    if (nextFaugusData) {
      if (!faugusDataDir) {
        setFaugusDataDir(nextFaugusData);
        setFaugusConfigDir(nextFaugusCfg);
      }
      scanFaugus(nextFaugusData, nextFaugusCfg);
    }

    const nextLegacyDir =
      legacyDir && legacyDir !== "~/.local/share/Hist"
        ? legacyDir
        : (legacyHlu?.dataDir ?? "");
    if (nextLegacyDir) {
      if (nextLegacyDir !== legacyDir) {
        setLegacyDir(nextLegacyDir);
      }
      scanLegacy(nextLegacyDir);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, initialMode]);

  const visibleFaugusGames = (faugusPreview?.games ?? []).filter(
    (g) => (faugusIncludeHidden || !g.hidden) && (faugusIncludeSteam || !g.isSteam),
  );
  const selectedFaugusIds = visibleFaugusGames
    .filter((g) => faugusSelected[g.gameid])
    .map((g) => g.gameid);

  const selectedLegacyNames = (legacyPreview?.launchers ?? [])
    .filter((l) => legacySelected[l.name])
    .map((l) => l.name);

  return (
    <Modal open={open} title="Импорт лаунчеров" onClose={onClose}>
      <Segmented
        items={["Faugus Launcher", "Старый HLU (hlu-js)"]}
        current={mode}
        onChange={setMode}
      />

      {mode === 0 && (
        <>
          <p className="mc-caption">
            Импортирует игры из Faugus Launcher как нативные UMU / Linux лаунчеры с сохранением
            префиксов, иконок, параметров запуска и переменных окружения. Оригинальные файлы Faugus не изменяются.
          </p>

          {faugusSources.length > 0 && (
            <div className="mc-row">
              {faugusSources.map((src) => (
                <Button
                  key={src.dataDir}
                  kind={faugusDataDir === src.dataDir ? "accent" : "default"}
                  onClick={() => {
                    setFaugusDataDir(src.dataDir);
                    setFaugusConfigDir(src.configDir);
                    scanFaugus(src.dataDir, src.configDir);
                  }}
                  disabled={loadingFaugus || busy}
                >
                  {src.label} ({src.gamesCount})
                </Button>
              ))}
            </div>
          )}

          <div className="mc-row">
            <Input
              value={faugusDataDir}
              onChange={(v) => {
                setFaugusDataDir(v);
                setFaugusConfigDir(null);
              }}
              placeholder="Путь к папке Faugus (где лежит games.json)"
            />
            <Button
              onClick={() => scanFaugus(faugusDataDir, faugusConfigDir)}
              disabled={loadingFaugus || busy || !faugusDataDir.trim()}
            >
              {loadingFaugus ? "Сканирование..." : "Сканировать"}
            </Button>
          </div>

          {faugusPreview && (
            <>
              <div className="mc-row mc-row--between">
                <SectionTitle>
                  Найдено игр: {visibleFaugusGames.length} (выбрано {selectedFaugusIds.length})
                </SectionTitle>
                <div className="mc-row">
                  <Button
                    kind="ghost"
                    onClick={() => {
                      const all: Record<string, boolean> = {};
                      for (const g of visibleFaugusGames) all[g.gameid] = true;
                      setFaugusSelected(all);
                    }}
                  >
                    Выбрать все
                  </Button>
                  <Button kind="ghost" onClick={() => setFaugusSelected({})}>
                    Снять все
                  </Button>
                </div>
              </div>

              <div className="mch-list" style={{ maxHeight: 220, overflowY: "auto" }}>
                {visibleFaugusGames.map((g) => (
                  <div key={g.gameid} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <ToggleSwitch
                        label={g.title}
                        checked={Boolean(faugusSelected[g.gameid])}
                        onChange={(checked) =>
                          setFaugusSelected((prev) => ({ ...prev, [g.gameid]: checked }))
                        }
                      />
                      <span className="mch-list-row__sub">
                        {g.resolvedType} · {g.runner} · {g.exec || "—"}
                      </span>
                    </div>
                    <div className="mc-row">
                      <StatusBadge tone="accent">{g.resolvedType}</StatusBadge>
                      {g.alreadyExists && <StatusBadge tone="attention">уже есть</StatusBadge>}
                      {g.hidden && <StatusBadge>скрыта</StatusBadge>}
                    </div>
                  </div>
                ))}
              </div>

              <div className="mch-grid-2">
                <ToggleSwitch
                  label="Импортировать иконки"
                  checked={faugusImportIcons}
                  onChange={setFaugusImportIcons}
                />
                <ToggleSwitch
                  label="Добавить префиксы и Proton"
                  checked={faugusRegisterPrefixes}
                  onChange={setFaugusRegisterPrefixes}
                />
                <ToggleSwitch
                  label="Перезаписывать существующие"
                  checked={faugusOverwrite}
                  onChange={setFaugusOverwrite}
                />
                <ToggleSwitch
                  label="Сразу собрать .sh и .desktop"
                  checked={faugusGenerateFiles}
                  onChange={setFaugusGenerateFiles}
                />
                <ToggleSwitch
                  label="Показывать скрытые игры"
                  checked={faugusIncludeHidden}
                  onChange={setFaugusIncludeHidden}
                />
                <ToggleSwitch
                  label="Включать Steam-игры"
                  checked={faugusIncludeSteam}
                  onChange={setFaugusIncludeSteam}
                />
              </div>

              <div className="mc-row">
                <Button
                  kind="accent"
                  disabled={busy || loadingFaugus || selectedFaugusIds.length === 0}
                  onClick={async () => {
                    await onImportFaugus({
                      dataDir: faugusPreview.dataDir,
                      configDir: faugusPreview.configDir,
                      selectedGameids: selectedFaugusIds,
                      overwrite: faugusOverwrite,
                      includeHidden: faugusIncludeHidden,
                      includeSteam: faugusIncludeSteam,
                      importIcons: faugusImportIcons,
                      registerPrefixes: faugusRegisterPrefixes,
                      generateFiles: faugusGenerateFiles,
                    });
                    onClose();
                  }}
                >
                  Импортировать из Faugus ({selectedFaugusIds.length})
                </Button>
                <Button kind="ghost" onClick={onClose}>
                  Закрыть
                </Button>
              </div>
            </>
          )}
        </>
      )}

      {mode === 1 && (
        <>
          <p className="mc-caption">
            Импортирует лаунчеры, префиксы, раннеры, иконки и каталог из старого скрипта{" "}
            <code>hlu-js</code> (<code>~/.local/share/Hist</code>). Исходная папка{" "}
            <code>Hist</code> остаётся нетронутой.
          </p>

          <div className="mc-row">
            <Input
              value={legacyDir}
              onChange={setLegacyDir}
              placeholder="/home/deck/.local/share/Hist"
            />
            <Button
              onClick={() => scanLegacy(legacyDir)}
              disabled={loadingLegacy || busy || !legacyDir.trim()}
            >
              {loadingLegacy ? "Сканирование..." : "Сканировать"}
            </Button>
          </div>

          {legacyPreview && (
            <>
              <div className="mc-row">
                <StatusBadge tone="accent">
                  Лаунчеры: {legacyPreview.source.launchersCount}
                </StatusBadge>
                <StatusBadge>
                  Префиксы: {legacyPreview.source.winePrefixesCount + legacyPreview.source.protonPrefixesCount}
                </StatusBadge>
                <StatusBadge>
                  Раннеры: {legacyPreview.source.wineRunnersCount + legacyPreview.source.protonRunnersCount}
                </StatusBadge>
                <StatusBadge>Иконки: {legacyPreview.source.iconsCount}</StatusBadge>
              </div>

              <div className="mc-row mc-row--between">
                <SectionTitle>
                  Лаунчеры ({selectedLegacyNames.length}/{legacyPreview.launchers.length})
                </SectionTitle>
                <div className="mc-row">
                  <Button
                    kind="ghost"
                    onClick={() => {
                      const all: Record<string, boolean> = {};
                      for (const l of legacyPreview.launchers) all[l.name] = true;
                      setLegacySelected(all);
                    }}
                  >
                    Выбрать все
                  </Button>
                  <Button kind="ghost" onClick={() => setLegacySelected({})}>
                    Снять все
                  </Button>
                </div>
              </div>

              <div className="mch-list" style={{ maxHeight: 200, overflowY: "auto" }}>
                {legacyPreview.launchers.map((l) => (
                  <div key={l.name} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <ToggleSwitch
                        label={l.name}
                        checked={Boolean(legacySelected[l.name])}
                        onChange={(checked) =>
                          setLegacySelected((prev) => ({ ...prev, [l.name]: checked }))
                        }
                      />
                      <span className="mch-list-row__sub">
                        {l.kind} · {l.category} · {l.exec || "—"}
                      </span>
                    </div>
                    <div className="mc-row">
                      <StatusBadge tone="accent">{l.kind}</StatusBadge>
                      {l.alreadyExists && <StatusBadge tone="attention">уже есть</StatusBadge>}
                    </div>
                  </div>
                ))}
              </div>

              <div className="mch-grid-2">
                <ToggleSwitch
                  label="Импортировать префиксы"
                  checked={legacyPrefixes}
                  onChange={setLegacyPrefixes}
                />
                <ToggleSwitch
                  label="Импортировать раннеры"
                  checked={legacyRunners}
                  onChange={setLegacyRunners}
                />
                <ToggleSwitch
                  label="Импортировать иконки"
                  checked={legacyIcons}
                  onChange={setLegacyIcons}
                />
                <ToggleSwitch
                  label="Копировать settings/packages"
                  checked={legacyCatalog}
                  onChange={setLegacyCatalog}
                />
                <ToggleSwitch
                  label="Перезаписывать существующие"
                  checked={legacyOverwrite}
                  onChange={setLegacyOverwrite}
                />
                <ToggleSwitch
                  label="Сразу собрать .sh и .desktop"
                  checked={legacyGenerateFiles}
                  onChange={setLegacyGenerateFiles}
                />
              </div>

              <div className="mc-row">
                <Button
                  kind="accent"
                  disabled={
                    busy ||
                    loadingLegacy ||
                    (selectedLegacyNames.length === 0 && !legacyPrefixes && !legacyRunners && !legacyCatalog)
                  }
                  onClick={async () => {
                    await onImportLegacy({
                      sourceDir: legacyPreview.source.dataDir,
                      selectedNames: selectedLegacyNames,
                      overwrite: legacyOverwrite,
                      importPrefixes: legacyPrefixes,
                      importRunners: legacyRunners,
                      importIcons: legacyIcons,
                      importCatalog: legacyCatalog,
                      generateFiles: legacyGenerateFiles,
                    });
                    onClose();
                  }}
                >
                  Импортировать из HLU ({selectedLegacyNames.length})
                </Button>
                <Button kind="ghost" onClick={onClose}>
                  Закрыть
                </Button>
              </div>
            </>
          )}
        </>
      )}
    </Modal>
  );
}
