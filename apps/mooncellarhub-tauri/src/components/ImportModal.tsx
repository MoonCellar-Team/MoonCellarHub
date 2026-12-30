import { useEffect, useState } from "react";
import { PathPicker } from "./PathPicker";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Button,
  Modal,
  Scrollbar,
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
  LutrisImportOptions,
  LutrisImportPreview,
  LutrisSource,
  WlibImportOptions,
  WlibImportPreview,
  WlibSource,
} from "../types";

export function ImportModal({
  open,
  initialMode = 0,
  faugusSources,
  lutrisSources,
  wlibSources,
  legacyHlu,
  busy,
  onClose,
  onImportFaugus,
  onImportLutris,
  onImportWlib,
  onImportLegacy,
  onNotify,
}: {
  open: boolean;
  initialMode?: 0 | 1 | 2 | 3;
  faugusSources: FaugusSource[];
  lutrisSources: LutrisSource[];
  wlibSources: WlibSource[];
  legacyHlu: LegacyHluSource | null;
  busy: boolean;
  onClose: () => void;
  onImportFaugus: (options: FaugusImportOptions) => Promise<void>;
  onImportLutris: (options: LutrisImportOptions) => Promise<void>;
  onImportWlib: (options: WlibImportOptions) => Promise<void>;
  onImportLegacy: (options: LegacyImportOptions) => Promise<void>;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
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

  // Lutris state
  const [lutrisDataDir, setLutrisDataDir] = useState("");
  const [lutrisConfigDir, setLutrisConfigDir] = useState<string | null>(null);
  const [lutrisPreview, setLutrisPreview] = useState<LutrisImportPreview | null>(null);
  const [lutrisSelected, setLutrisSelected] = useState<Record<number, boolean>>({});
  const [lutrisOverwrite, setLutrisOverwrite] = useState(false);
  const [lutrisIncludeHidden, setLutrisIncludeHidden] = useState(false);
  const [lutrisIncludeSteam, setLutrisIncludeSteam] = useState(false);
  const [lutrisImportIcons, setLutrisImportIcons] = useState(true);
  const [lutrisImportPlaytime, setLutrisImportPlaytime] = useState(true);
  const [lutrisRegisterPrefixes, setLutrisRegisterPrefixes] = useState(true);
  const [lutrisGenerateFiles, setLutrisGenerateFiles] = useState(true);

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

  // wLib state
  const [wlibDataDir, setWlibDataDir] = useState("");
  const [wlibPreview, setWlibPreview] = useState<WlibImportPreview | null>(null);
  const [wlibSelected, setWlibSelected] = useState<Record<number, boolean>>({});
  const [wlibOverwrite, setWlibOverwrite] = useState(false);
  const [wlibImportIcons, setWlibImportIcons] = useState(true);
  const [wlibImportPlaytime, setWlibImportPlaytime] = useState(true);
  const [wlibRegisterPrefixes, setWlibRegisterPrefixes] = useState(true);
  const [wlibGenerateFiles, setWlibGenerateFiles] = useState(true);

  const [loadingFaugus, setLoadingFaugus] = useState(false);
  const [loadingLutris, setLoadingLutris] = useState(false);
  const [loadingWlib, setLoadingWlib] = useState(false);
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
      onNotify(t("task.importFaugus"), String(err));
    } finally {
      setLoadingFaugus(false);
    }
  };

  const scanLutris = async (dataDir: string, configDir: string | null) => {
    if (!dataDir.trim()) return;
    setLoadingLutris(true);
    try {
      const preview = await invokeOrFallback<LutrisImportPreview | null>(
        "lutris_preview_import",
        { dataDir: dataDir.trim(), configDir },
        () => null,
      );
      setLutrisPreview(preview);
      if (preview) {
        const nextSel: Record<number, boolean> = {};
        for (const g of preview.games) {
          if (g.supported && !g.hidden && !g.isSteam && !g.alreadyExists) {
            nextSel[g.id] = true;
          }
        }
        setLutrisSelected(nextSel);
      }
    } catch (err) {
      setLutrisPreview(null);
      onNotify(t("task.importLutris"), String(err));
    } finally {
      setLoadingLutris(false);
    }
  };

  const scanWlib = async (dataDir: string) => {
    if (!dataDir.trim()) return;
    setLoadingWlib(true);
    try {
      const preview = await invokeOrFallback<WlibImportPreview | null>(
        "wlib_preview_import",
        { dataDir: dataDir.trim() },
        () => null,
      );
      setWlibPreview(preview);
      if (preview) {
        const nextSel: Record<number, boolean> = {};
        for (const g of preview.games) {
          if (g.supported && !g.alreadyExists) {
            nextSel[g.id] = true;
          }
        }
        setWlibSelected(nextSel);
      }
    } catch (err) {
      setWlibPreview(null);
      onNotify(t("task.importWlib"), String(err));
    } finally {
      setLoadingWlib(false);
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
      onNotify(t("task.importLegacy"), String(err));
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

    const nextLutrisData = lutrisDataDir || lutrisSources[0]?.dataDir || "";
    const nextLutrisCfg = lutrisDataDir ? lutrisConfigDir : (lutrisSources[0]?.configDir ?? null);
    if (nextLutrisData) {
      if (!lutrisDataDir) {
        setLutrisDataDir(nextLutrisData);
        setLutrisConfigDir(nextLutrisCfg);
      }
      scanLutris(nextLutrisData, nextLutrisCfg);
    }

    const nextWlibData = wlibDataDir || wlibSources[0]?.dataDir || "";
    if (nextWlibData) {
      if (!wlibDataDir) {
        setWlibDataDir(nextWlibData);
      }
      scanWlib(nextWlibData);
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

  const visibleLutrisGames = (lutrisPreview?.games ?? []).filter(
    (g) => (lutrisIncludeHidden || !g.hidden) && (lutrisIncludeSteam || !g.isSteam),
  );
  const selectedLutrisIds = visibleLutrisGames
    .filter((g) => g.supported && lutrisSelected[g.id])
    .map((g) => g.id);

  const selectedWlibIds = (wlibPreview?.games ?? [])
    .filter((g) => g.supported && wlibSelected[g.id])
    .map((g) => g.id);

  const selectedLegacyNames = (legacyPreview?.launchers ?? [])
    .filter((l) => legacySelected[l.name])
    .map((l) => l.name);

  const footer =
    mode === 0 && faugusPreview ? (
      <>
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
          {t("import.importFromFaugusCount", { count: selectedFaugusIds.length })}
        </Button>
        <Button kind="ghost" onClick={onClose}>
          {t("common.close")}
        </Button>
      </>
    ) : mode === 1 && lutrisPreview ? (
      <>
        <Button
          kind="accent"
          disabled={busy || loadingLutris || selectedLutrisIds.length === 0}
          onClick={async () => {
            await onImportLutris({
              dataDir: lutrisPreview.dataDir,
              configDir: lutrisPreview.configDir,
              selectedIds: selectedLutrisIds,
              overwrite: lutrisOverwrite,
              includeHidden: lutrisIncludeHidden,
              includeSteam: lutrisIncludeSteam,
              importIcons: lutrisImportIcons,
              importPlaytime: lutrisImportPlaytime,
              registerPrefixes: lutrisRegisterPrefixes,
              generateFiles: lutrisGenerateFiles,
            });
            onClose();
          }}
        >
          {t("import.importFromLutrisCount", { count: selectedLutrisIds.length })}
        </Button>
        <Button kind="ghost" onClick={onClose}>
          {t("common.close")}
        </Button>
      </>
    ) : mode === 2 && legacyPreview ? (
      <>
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
          {t("import.importFromHluCount", { count: selectedLegacyNames.length })}
        </Button>
        <Button kind="ghost" onClick={onClose}>
          {t("common.close")}
        </Button>
      </>
    ) : mode === 3 && wlibPreview ? (
      <>
        <Button
          kind="accent"
          disabled={busy || loadingWlib || selectedWlibIds.length === 0}
          onClick={async () => {
            await onImportWlib({
              dataDir: wlibPreview.dataDir,
              selectedIds: selectedWlibIds,
              overwrite: wlibOverwrite,
              importIcons: wlibImportIcons,
              importPlaytime: wlibImportPlaytime,
              registerPrefixes: wlibRegisterPrefixes,
              generateFiles: wlibGenerateFiles,
            });
            onClose();
          }}
        >
          {t("import.wlibTab")} ({selectedWlibIds.length})
        </Button>
        <Button kind="ghost" onClick={onClose}>
          {t("common.close")}
        </Button>
      </>
    ) : (
      <Button kind="ghost" onClick={onClose}>
        {t("common.close")}
      </Button>
    );

  return (
    <Modal open={open} title={t("import.title")} size="wide" footer={footer} onClose={onClose}>
      <Segmented
        items={[
          t("import.tabFaugus"),
          t("import.tabLutris"),
          t("import.tabLegacy"),
          t("import.wlibTab"),
        ]}
        current={mode}
        onChange={setMode}
      />

      {mode === 0 && (
        <>
          <p className="mc-caption">
            {t("import.faugusDesc")}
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
            <PathPicker
              mode="dir"
              value={faugusDataDir}
              onChange={(v) => {
                setFaugusDataDir(v);
                setFaugusConfigDir(null);
              }}
              placeholder={t("import.faugusPathPlaceholder")}
            />
            <Button
              onClick={() => scanFaugus(faugusDataDir, faugusConfigDir)}
              disabled={loadingFaugus || busy || !faugusDataDir.trim()}
            >
              {loadingFaugus ? t("common.scanning") : t("common.scan")}
            </Button>
          </div>

          {faugusPreview && (
            <>
              <div className="mc-row mc-row--between">
                <SectionTitle>
                  {t("import.faugusFound", {
                    total: visibleFaugusGames.length,
                    selected: selectedFaugusIds.length,
                  })}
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
                    {t("common.selectAll")}
                  </Button>
                  <Button kind="ghost" onClick={() => setFaugusSelected({})}>
                    {t("common.clearAll")}
                  </Button>
                </div>
              </div>

              <Scrollbar maxHeight={220} contentClassName="mch-list">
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
                      {g.alreadyExists && <StatusBadge tone="attention">{t("common.alreadyExists")}</StatusBadge>}
                      {g.hidden && <StatusBadge>{t("common.hidden")}</StatusBadge>}
                    </div>
                  </div>
                ))}
              </Scrollbar>

              <div className="mch-grid-2">
                <ToggleSwitch
                  label={t("import.importIcons")}
                  checked={faugusImportIcons}
                  onChange={setFaugusImportIcons}
                />
                <ToggleSwitch
                  label={t("import.registerPrefixes")}
                  checked={faugusRegisterPrefixes}
                  onChange={setFaugusRegisterPrefixes}
                />
                <ToggleSwitch
                  label={t("import.overwrite")}
                  checked={faugusOverwrite}
                  onChange={setFaugusOverwrite}
                />
                <ToggleSwitch
                  label={t("import.generateFiles")}
                  checked={faugusGenerateFiles}
                  onChange={setFaugusGenerateFiles}
                />
                <ToggleSwitch
                  label={t("import.showHidden")}
                  checked={faugusIncludeHidden}
                  onChange={setFaugusIncludeHidden}
                />
                <ToggleSwitch
                  label={t("import.includeSteam")}
                  checked={faugusIncludeSteam}
                  onChange={setFaugusIncludeSteam}
                />
              </div>
            </>
          )}
        </>
      )}

      {mode === 1 && (
        <>
          <p className="mc-caption">{t("import.lutrisDesc")}</p>

          {lutrisSources.length > 0 && (
            <div className="mc-row">
              {lutrisSources.map((src) => (
                <Button
                  key={src.dataDir}
                  kind={lutrisDataDir === src.dataDir ? "accent" : "default"}
                  onClick={() => {
                    setLutrisDataDir(src.dataDir);
                    setLutrisConfigDir(src.configDir);
                    scanLutris(src.dataDir, src.configDir);
                  }}
                >
                  {src.label} ({src.supportedCount}/{src.gamesCount})
                </Button>
              ))}
            </div>
          )}

          <div className="mc-row">
            <PathPicker
              mode="dir"
              value={lutrisDataDir}
              onChange={(val) => {
                setLutrisDataDir(val);
                setLutrisConfigDir(null);
              }}
              placeholder={t("import.lutrisPathPlaceholder")}
            />
            <Button
              onClick={() => scanLutris(lutrisDataDir, lutrisConfigDir)}
              disabled={loadingLutris || busy || !lutrisDataDir.trim()}
            >
              {loadingLutris ? t("common.scanning") : t("common.scan")}
            </Button>
          </div>

          {lutrisPreview && (
            <>
              <div className="mc-row mc-row--between">
                <SectionTitle>
                  {t("import.lutrisFound", {
                    total: visibleLutrisGames.length,
                    selected: selectedLutrisIds.length,
                  })}
                </SectionTitle>
                <div className="mc-row">
                  <Button
                    kind="ghost"
                    onClick={() => {
                      const all: Record<number, boolean> = {};
                      for (const g of visibleLutrisGames) {
                        if (g.supported) all[g.id] = true;
                      }
                      setLutrisSelected(all);
                    }}
                  >
                    {t("common.selectAll")}
                  </Button>
                  <Button kind="ghost" onClick={() => setLutrisSelected({})}>
                    {t("common.clearAll")}
                  </Button>
                </div>
              </div>

              <Scrollbar maxHeight={220} contentClassName="mch-list">
                {visibleLutrisGames.map((g) => (
                  <div key={g.id} className="mch-list-row">
                    <div className="mch-list-row__main">
                      {g.supported ? (
                        <ToggleSwitch
                          label={g.title}
                          checked={Boolean(lutrisSelected[g.id])}
                          onChange={(checked) =>
                            setLutrisSelected((prev) => ({ ...prev, [g.id]: checked }))
                          }
                        />
                      ) : (
                        <span className="mch-list-row__title">{g.title}</span>
                      )}
                      <span className="mch-list-row__sub">
                        {g.resolvedType} · {g.runnerVersion || g.lutrisRunner} · {g.exec || "—"}
                      </span>
                    </div>
                    <div className="mc-row">
                      {g.supported ? (
                        <StatusBadge tone="accent">{g.resolvedType}</StatusBadge>
                      ) : (
                        <StatusBadge tone="attention">{t("import.unsupported")}</StatusBadge>
                      )}
                      {g.alreadyExists && (
                        <StatusBadge tone="attention">{t("common.alreadyExists")}</StatusBadge>
                      )}
                      {g.hidden && <StatusBadge>{t("common.hidden")}</StatusBadge>}
                    </div>
                  </div>
                ))}
              </Scrollbar>

              <div className="mch-grid-2">
                <ToggleSwitch
                  label={t("import.importIcons")}
                  checked={lutrisImportIcons}
                  onChange={setLutrisImportIcons}
                />
                <ToggleSwitch
                  label={t("import.importPlaytime")}
                  checked={lutrisImportPlaytime}
                  onChange={setLutrisImportPlaytime}
                />
                <ToggleSwitch
                  label={t("import.registerPrefixes")}
                  checked={lutrisRegisterPrefixes}
                  onChange={setLutrisRegisterPrefixes}
                />
                <ToggleSwitch
                  label={t("import.overwrite")}
                  checked={lutrisOverwrite}
                  onChange={setLutrisOverwrite}
                />
                <ToggleSwitch
                  label={t("import.generateFiles")}
                  checked={lutrisGenerateFiles}
                  onChange={setLutrisGenerateFiles}
                />
                <ToggleSwitch
                  label={t("import.showHidden")}
                  checked={lutrisIncludeHidden}
                  onChange={setLutrisIncludeHidden}
                />
                <ToggleSwitch
                  label={t("import.includeSteam")}
                  checked={lutrisIncludeSteam}
                  onChange={setLutrisIncludeSteam}
                />
              </div>
            </>
          )}
        </>
      )}

      {mode === 2 && (
        <>
          <p className="mc-caption">
            {t("import.legacyDescPrefix")}
            <code>~/.local/share/Hist</code>
            {t("import.legacyDescSuffix")}
          </p>

          <div className="mc-row">
            <PathPicker
              mode="dir"
              value={legacyDir}
              onChange={setLegacyDir}
              placeholder="~/.local/share/Hist"
            />
            <Button
              onClick={() => scanLegacy(legacyDir)}
              disabled={loadingLegacy || busy || !legacyDir.trim()}
            >
              {loadingLegacy ? t("common.scanning") : t("common.scan")}
            </Button>
          </div>

          {legacyPreview && (
            <>
              <div className="mc-row">
                <StatusBadge tone="accent">
                  {t("import.badgeLaunchers", { count: legacyPreview.source.launchersCount })}
                </StatusBadge>
                <StatusBadge>
                  {t("import.badgePrefixes", {
                    count:
                      legacyPreview.source.winePrefixesCount +
                      legacyPreview.source.protonPrefixesCount,
                  })}
                </StatusBadge>
                <StatusBadge>
                  {t("import.badgeRunners", {
                    count:
                      legacyPreview.source.wineRunnersCount +
                      legacyPreview.source.protonRunnersCount,
                  })}
                </StatusBadge>
                <StatusBadge>
                  {t("import.badgeIcons", { count: legacyPreview.source.iconsCount })}
                </StatusBadge>
              </div>

              <div className="mc-row mc-row--between">
                <SectionTitle>
                  {t("import.legacyLaunchersHeader", {
                    selected: selectedLegacyNames.length,
                    total: legacyPreview.launchers.length,
                  })}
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
                    {t("common.selectAll")}
                  </Button>
                  <Button kind="ghost" onClick={() => setLegacySelected({})}>
                    {t("common.clearAll")}
                  </Button>
                </div>
              </div>

              <Scrollbar maxHeight={200} contentClassName="mch-list">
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
                      {l.alreadyExists && <StatusBadge tone="attention">{t("common.alreadyExists")}</StatusBadge>}
                    </div>
                  </div>
                ))}
              </Scrollbar>

              <div className="mch-grid-2">
                <ToggleSwitch
                  label={t("import.importPrefixes")}
                  checked={legacyPrefixes}
                  onChange={setLegacyPrefixes}
                />
                <ToggleSwitch
                  label={t("import.importRunners")}
                  checked={legacyRunners}
                  onChange={setLegacyRunners}
                />
                <ToggleSwitch
                  label={t("import.importIcons")}
                  checked={legacyIcons}
                  onChange={setLegacyIcons}
                />
                <ToggleSwitch
                  label={t("import.copyCatalog")}
                  checked={legacyCatalog}
                  onChange={setLegacyCatalog}
                />
                <ToggleSwitch
                  label={t("import.overwrite")}
                  checked={legacyOverwrite}
                  onChange={setLegacyOverwrite}
                />
                <ToggleSwitch
                  label={t("import.generateFiles")}
                  checked={legacyGenerateFiles}
                  onChange={setLegacyGenerateFiles}
                />
              </div>
            </>
          )}
        </>
      )}

      {mode === 3 && (
        <>
          <p className="mc-caption">{t("import.wlibHint")}</p>

          {wlibSources.length > 0 && (
            <div className="mc-row">
              {wlibSources.map((src) => (
                <Button
                  key={src.dataDir}
                  kind={wlibDataDir === src.dataDir ? "accent" : "default"}
                  onClick={() => {
                    setWlibDataDir(src.dataDir);
                    scanWlib(src.dataDir);
                  }}
                  disabled={loadingWlib || busy}
                >
                  {src.label} ({src.installedCount})
                </Button>
              ))}
            </div>
          )}

          <div className="mc-row">
            <PathPicker
              mode="dir"
              value={wlibDataDir}
              onChange={setWlibDataDir}
              placeholder={t("import.wlibDir")}
            />
            <Button
              kind="ghost"
              onClick={() => void scanWlib(wlibDataDir)}
              disabled={loadingWlib || busy || !wlibDataDir.trim()}
            >
              {loadingWlib ? t("common.scanning") : t("common.scan")}
            </Button>
          </div>

          {wlibPreview && (
            <>
              {wlibPreview.games.length === 0 ? (
                <p className="mc-caption">{t("import.wlibNoGames")}</p>
              ) : (
                <>
                  <div className="mc-row mc-row--between">
                    <SectionTitle>
                      {selectedWlibIds.length} / {wlibPreview.games.length}
                    </SectionTitle>
                    <div className="mc-row">
                      <Button
                        kind="ghost"
                        onClick={() => {
                          const all: Record<number, boolean> = {};
                          for (const g of wlibPreview.games) {
                            if (g.supported) all[g.id] = true;
                          }
                          setWlibSelected(all);
                        }}
                      >
                        {t("common.selectAll")}
                      </Button>
                      <Button kind="ghost" onClick={() => setWlibSelected({})}>
                        {t("common.clearAll")}
                      </Button>
                    </div>
                  </div>

                  <Scrollbar maxHeight={220} contentClassName="mch-list">
                    {wlibPreview.games.map((g) => (
                      <div key={g.id} className="mch-list-row">
                        <div className="mch-list-row__main">
                          {g.supported ? (
                            <ToggleSwitch
                              label={g.title}
                              checked={Boolean(wlibSelected[g.id])}
                              onChange={(checked) =>
                                setWlibSelected((prev) => ({ ...prev, [g.id]: checked }))
                              }
                            />
                          ) : (
                            <span className="mch-list-row__title">{g.title}</span>
                          )}
                          <span className="mch-list-row__sub">
                            {g.engine ? `${g.engine} · ` : ""}
                            {g.exec}
                          </span>
                        </div>
                        <div className="mc-row">
                          <StatusBadge tone={g.supported ? "accent" : "negative"}>
                            {g.resolvedType}
                          </StatusBadge>
                          {(g.sandboxEnabled || g.blockNetwork) && (
                            <StatusBadge tone="attention">
                              {t("import.wlibSandboxWarn")}
                            </StatusBadge>
                          )}
                          {g.alreadyExists && (
                            <StatusBadge tone="attention">
                              {t("common.alreadyExists")}
                            </StatusBadge>
                          )}
                        </div>
                      </div>
                    ))}
                  </Scrollbar>

                  <div className="mch-grid-2">
                    <ToggleSwitch
                      label={t("import.importIcons")}
                      checked={wlibImportIcons}
                      onChange={setWlibImportIcons}
                    />
                    <ToggleSwitch
                      label={t("import.importPlaytime")}
                      checked={wlibImportPlaytime}
                      onChange={setWlibImportPlaytime}
                    />
                    <ToggleSwitch
                      label={t("import.registerPrefixes")}
                      checked={wlibRegisterPrefixes}
                      onChange={setWlibRegisterPrefixes}
                    />
                    <ToggleSwitch
                      label={t("import.overwrite")}
                      checked={wlibOverwrite}
                      onChange={setWlibOverwrite}
                    />
                    <ToggleSwitch
                      label={t("import.generateFiles")}
                      checked={wlibGenerateFiles}
                      onChange={setWlibGenerateFiles}
                    />
                  </div>
                </>
              )}
            </>
          )}
        </>
      )}
    </Modal>
  );
}
