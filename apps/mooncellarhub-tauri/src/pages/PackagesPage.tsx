import { Fragment, useCallback, useEffect, useMemo, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import type { TvHudPrompt } from "../components/tv/TvShell";
import { TvTwoPane } from "../components/tv/TvTwoPane";
import { isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { useDownloads } from "../lib/liveStore";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  LoadingState,
  Modal,
  SectionTitle,
  Segmented,
  StatusBadge,
  SubTabs,
} from "../mooncellar-ui";
import type {
  Aria2cStatus,
  DownloadTask,
  LegendaryStatus,
  LuxtorpedaStatus,
  PackageUpdatesReport,
  PackagesFile,
  ProtonRelease,
  ReleaseAsset,
  RetroCoreCatalog,
  RetroCoreCatalogItem,
  UmuStatus,
  WinetricksStatus,
} from "../types";

const PROTON_SOURCES: Array<{ id: string; label: string; latestName: string }> = [
  { id: "ge", label: "GE-Proton", latestName: "Proton-GE Latest" },
  { id: "cachyos", label: "Proton-CachyOS", latestName: "Proton-CachyOS Latest" },
  { id: "dw", label: "DW-Proton", latestName: "DW-Proton Latest" },
  { id: "wineland", label: "Proton-Wineland", latestName: "Proton-Wineland Latest" },
];

const DEDICATED_RELEASE_PACKAGES = new Set(["Luxtorpeda", "GE-Proton"]);

export function PackagesPage({
  packages,
  umu,
  luxtorpeda,
  legendary,
  winetricks,
  aria2c,
  busy,
  downloads: downloadsProp,
  retroCatalogRev = 0,
  packageUpdates = null,
  checkingPackageUpdates = false,
  retroUpdatesCount = 0,
  onCheckPackageUpdates,
  onRetroUpdatesCountChange,
  initialSection = 0,
  onUpdateSettings,
  onInstallGit,
  onInstallLatest,
  onFetchReleases,
  onInstallRelease,
  onUmuInstall,
  onUmuInstallComponents,
  onUmuSetupAll,
  onUmuFetchProtonReleases,
  onUmuInstallProtonLatest,
  onUmuInstallProtonRelease,
  onUmuRemoveProton,
  onLuxtorpedaFetchReleases,
  onLuxtorpedaInstallLatest,
  onLuxtorpedaInstallRelease,
  onLegendaryInstall,
  onWinetricksInstall,
  onAria2cInstall,
  onCancelDownload,
  onOpenDownloads,
  onReload,
  onCopy,
  onNotify,
  tvMode = false,
  tvActionSignal = null,
  onTvHudChange,
}: {
  packages: PackagesFile;
  umu: UmuStatus;
  luxtorpeda: LuxtorpedaStatus;
  legendary: LegendaryStatus;
  winetricks: WinetricksStatus;
  aria2c: Aria2cStatus;
  busy: boolean;
  downloads?: DownloadTask[];
  retroCatalogRev?: number;
  packageUpdates?: PackageUpdatesReport | null;
  checkingPackageUpdates?: boolean;
  retroUpdatesCount?: number;
  onCheckPackageUpdates?: (refresh: boolean) => void | Promise<void>;
  onRetroUpdatesCountChange?: (count: number) => void;
  initialSection?: number;
  onUpdateSettings: () => void;
  onInstallGit: (name: string) => void;
  onInstallLatest: (name: string) => void;
  onFetchReleases: (name: string) => Promise<ReleaseAsset[]>;
  onInstallRelease: (name: string, asset: ReleaseAsset) => void;
  onUmuInstall: (force: boolean) => void;
  onUmuInstallComponents: (force: boolean) => void;
  onUmuSetupAll: (force: boolean) => void;
  onUmuFetchProtonReleases: (source: string) => Promise<ProtonRelease[]>;
  onUmuInstallProtonLatest: (source: string) => void;
  onUmuInstallProtonRelease: (source: string, release: ProtonRelease, asLatest: boolean) => void;
  onUmuRemoveProton: (path: string) => void;
  onLuxtorpedaFetchReleases: () => Promise<ReleaseAsset[]>;
  onLuxtorpedaInstallLatest: () => void;
  onLuxtorpedaInstallRelease: (asset: ReleaseAsset) => void;
  onLegendaryInstall: () => void | Promise<void>;
  onWinetricksInstall: () => void | Promise<void>;
  onAria2cInstall: () => void | Promise<void>;
  onCancelDownload: (id: string) => void | Promise<void>;
  onOpenDownloads: () => void;
  onReload: () => Promise<void>;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const liveDownloads = useDownloads();
  const downloads = downloadsProp ?? liveDownloads;
  const [sectionIdx, setSectionIdx] = useState(initialSection);
  const [releases, setReleases] = useState<Record<string, ReleaseAsset[]>>({});
  const [luxReleases, setLuxReleases] = useState<ReleaseAsset[] | null>(null);
  const [loadingLux, setLoadingLux] = useState(false);
  const [protonModalSourceId, setProtonModalSourceId] = useState<string | null>(null);
  const [protonReleases, setProtonReleases] = useState<Record<string, ProtonRelease[]>>({});
  const [loadingProton, setLoadingProton] = useState(false);
  const [retroCatalog, setRetroCatalog] = useState<RetroCoreCatalog | null>(null);
  const [retroLoading, setRetroLoading] = useState(false);
  const [retroRemovingId, setRetroRemovingId] = useState<string | null>(null);
  const [retroQuery, setRetroQuery] = useState("");
  const [retroFilterTab, setRetroFilterTab] = useState(0); // 0 = all, 1 = installed, 2 = updates

  useEffect(() => {
    setSectionIdx(initialSection);
  }, [initialSection]);

  const umuUpdatesCount = packageUpdates?.umuUpdatesCount ?? 0;
  const protonUpdatesCount = packageUpdates?.protonUpdatesCount ?? 0;
  const toolsUpdatesCount = packageUpdates?.toolsUpdatesCount ?? 0;
  const catalogUpdatesCount = packageUpdates?.catalogUpdatesCount ?? 0;
  const effectiveRetroUpdatesCount = retroCatalog
    ? retroCatalog.updatesAvailableCount
    : retroUpdatesCount;
  const totalUpdatesCount =
    (packageUpdates?.totalUpdatesCount ?? 0) + effectiveRetroUpdatesCount;

  const formatSectionTab = (label: string, count: number) =>
    count > 0 ? `${label} (${count})` : label;

  const sections = [
    formatSectionTab(t("packages.sectionUmu"), umuUpdatesCount),
    formatSectionTab(t("packages.sectionProton"), protonUpdatesCount),
    formatSectionTab(t("packages.sectionTools"), toolsUpdatesCount),
    formatSectionTab(t("packages.sectionCatalog"), catalogUpdatesCount),
    formatSectionTab(t("packages.sectionRetroCores"), effectiveRetroUpdatesCount),
  ];

  const loadRetroCatalog = useCallback(
    async (forceRefresh: boolean) => {
      setRetroLoading(true);
      try {
        const catalog = await invokeOrFallback<RetroCoreCatalog>(
          "retroarch_list_cores_catalog",
          { refresh: forceRefresh },
          () => ({
            arch: "x86_64",
            coresDir: "~/.config/retroarch/cores",
            infoDir: "",
            checkedAt: 0,
            updatesAvailableCount: 0,
            cores: [],
          }),
        );
        setRetroCatalog(catalog);
        onRetroUpdatesCountChange?.(catalog.updatesAvailableCount);
        if (forceRefresh) {
          const installedCount = catalog.cores.filter((c) => c.installed).length;
          if (catalog.updatesAvailableCount > 0) {
            onNotify(
              t("packages.sectionRetroCores"),
              t("packages.retroCoresCheckDoneUpdates", { count: catalog.updatesAvailableCount }),
            );
          } else if (installedCount > 0) {
            onNotify(t("packages.sectionRetroCores"), t("packages.retroCoresAllUpToDate"));
          }
        }
      } catch (err) {
        onNotify(t("packages.sectionRetroCores"), String(err));
      } finally {
        setRetroLoading(false);
      }
    },
    [onNotify, onRetroUpdatesCountChange, t],
  );

  useEffect(() => {
    if (sectionIdx === 4 && !retroCatalog && !retroLoading) {
      void loadRetroCatalog(false);
    }
  }, [sectionIdx, retroCatalog, retroLoading, loadRetroCatalog]);

  useEffect(() => {
    if (retroCatalogRev > 0 && sectionIdx === 4) {
      void loadRetroCatalog(false);
    }
  }, [retroCatalogRev, sectionIdx, loadRetroCatalog]);

  const activeRetroDownloads = useMemo(
    () => downloads.filter((d) => d.kind === "retroarch" && isActiveDownload(d)),
    [downloads],
  );

  const batchRetroTask = useMemo(
    () => activeRetroDownloads.find((d) => d.gameSlug === "retroarch-batch-update") ?? null,
    [activeRetroDownloads],
  );

  const activeRetroBySlug = useMemo(() => {
    const map = new Map<string, DownloadTask>();
    for (const d of activeRetroDownloads) {
      map.set(d.gameSlug, d);
    }
    return map;
  }, [activeRetroDownloads]);

  const installRetroCore = async (core: RetroCoreCatalogItem) => {
    try {
      await invokeOrFallback<DownloadTask | null>(
        "retroarch_install_core",
        { coreId: core.id, displayName: core.displayName },
        () => null,
      );
      onNotify(
        t("downloads.title"),
        t("downloads.queued", { name: core.displayName }),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    }
  };

  const removeRetroCore = async (core: RetroCoreCatalogItem) => {
    setRetroRemovingId(core.id);
    try {
      await invokeOrFallback<string>("retroarch_remove_core", { coreId: core.id }, () => core.id);
      onNotify(
        t("packages.sectionRetroCores"),
        t("packages.retroCoresRemoveOk", { name: core.displayName }),
      );
      await Promise.all([loadRetroCatalog(false), onReload()]);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setRetroRemovingId(null);
    }
  };

  const outdatedRetroCores = useMemo(
    () => (retroCatalog?.cores ?? []).filter((c) => c.updateAvailable),
    [retroCatalog],
  );

  const installedRetroCoresCount = useMemo(
    () => (retroCatalog?.cores ?? []).filter((c) => c.installed).length,
    [retroCatalog],
  );

  const updateAllRetroCores = async () => {
    if (outdatedRetroCores.length === 0) return;
    try {
      await invokeOrFallback<DownloadTask | null>(
        "retroarch_update_cores",
        { coreIds: outdatedRetroCores.map((c) => c.id) },
        () => null,
      );
      onNotify(
        t("downloads.title"),
        t("downloads.queued", {
          name: `${t("packages.sectionRetroCores")} (${outdatedRetroCores.length})`,
        }),
      );
    } catch (err) {
      onNotify(t("common.error"), String(err));
    }
  };

  const filteredRetroCores = useMemo(() => {
    const list = retroCatalog?.cores ?? [];
    const base =
      retroFilterTab === 1
        ? list.filter((c) => c.installed)
        : retroFilterTab === 2
          ? list.filter((c) => c.updateAvailable)
          : list;
    const q = retroQuery.trim().toLowerCase();
    if (!q) return base;
    return base.filter(
      (c) =>
        c.displayName.toLowerCase().includes(q) ||
        c.id.toLowerCase().includes(q) ||
        c.coreName.toLowerCase().includes(q) ||
        c.systemName.toLowerCase().includes(q) ||
        c.manufacturer.toLowerCase().includes(q) ||
        c.extensions.some((ext) => ext.toLowerCase().includes(q)),
    );
  }, [retroCatalog, retroFilterTab, retroQuery]);

  const protonModalSource =
    PROTON_SOURCES.find((source) => source.id === protonModalSourceId) ?? null;
  const catalogReleases = Object.entries(packages.release).filter(
    ([name]) => !DEDICATED_RELEASE_PACKAGES.has(name),
  );
  const gitPackages = Object.entries(packages.git);

  const loadRel = async (name: string) => {
    try {
      const list = await onFetchReleases(name);
      setReleases((prev) => ({ ...prev, [name]: list }));
    } catch (err) {
      onNotify(t("packages.releasesBtn"), String(err));
    }
  };

  const loadLuxReleases = async () => {
    setLoadingLux(true);
    try {
      const list = await onLuxtorpedaFetchReleases();
      setLuxReleases(list);
    } catch (err) {
      onNotify("Luxtorpeda", String(err));
    } finally {
      setLoadingLux(false);
    }
  };

  const loadProtonReleases = async (sourceId: string) => {
    setLoadingProton(true);
    try {
      const list = await onUmuFetchProtonReleases(sourceId);
      setProtonReleases((prev) => ({ ...prev, [sourceId]: list }));
    } catch (err) {
      onNotify(t("wine.protonReleasesToast"), String(err));
    } finally {
      setLoadingProton(false);
    }
  };

  const openProtonReleasesModal = async (sourceId: string) => {
    setProtonModalSourceId(sourceId);
    if (!protonReleases[sourceId]) {
      await loadProtonReleases(sourceId);
    }
  };

  const handleLegendaryInstall = async () => {
    await onLegendaryInstall();
  };

  const handleWinetricksInstall = async () => {
    await onWinetricksInstall();
  };

  const handleAria2cInstall = async () => {
    await onAria2cInstall();
  };

  const handleCheckAllUpdates = async () => {
    const tasks: Array<Promise<unknown>> = [];
    if (onCheckPackageUpdates) {
      tasks.push(Promise.resolve(onCheckPackageUpdates(true)));
    }
    if (retroCatalog || sectionIdx === 4) {
      tasks.push(loadRetroCatalog(true));
    }
    await Promise.all(tasks);
  };

  const umuRunUpd = packageUpdates?.umuRun;
  const umuRunHasUpdate = Boolean(umu.managed && umuRunUpd?.updateAvailable);
  const umuCompInstalled = umu.eacInstalled && umu.beInstalled;
  const umuCompUpd = packageUpdates?.umuComponents;
  const umuCompHasUpdate = Boolean(umuCompInstalled && umuCompUpd?.updateAvailable);
  const umuAllInstalled = umu.managed && umuCompInstalled;
  const umuAnyUpdate = umuRunHasUpdate || umuCompHasUpdate;

  const luxUpd = packageUpdates?.luxtorpeda;
  const luxHasUpdate = Boolean(luxtorpeda.installed && luxUpd?.updateAvailable);
  const legUpd = packageUpdates?.legendary;
  const legHasUpdate = Boolean(legendary.installed && legUpd?.updateAvailable);
  const wtUpd = packageUpdates?.winetricks;
  const wtHasUpdate = Boolean(winetricks.installed && wtUpd?.updateAvailable);
  const aria2cUpd = packageUpdates?.aria2c;
  const aria2cHasUpdate = Boolean(aria2c.installed && aria2cUpd?.updateAvailable);

  const legendaryPathHint = legendary.installed && !legendary.inPath ? legendary.pathHint : null;

  const legendaryBinaryDir = legendary.binaryPath
    ? legendary.binaryPath.replace(/\/[^/]+$/, "")
    : legendary.installDir;

  const legendaryWarnDir = legendary.installed && !legendary.inPath ? legendaryBinaryDir : null;

  const winetricksPathHint =
    winetricks.installed && !winetricks.inPath ? winetricks.pathHint : null;

  const winetricksBinaryDir = winetricks.binaryPath
    ? winetricks.binaryPath.replace(/\/[^/]+$/, "")
    : winetricks.installDir;

  const winetricksWarnDir = winetricks.installed && !winetricks.inPath ? winetricksBinaryDir : null;

  const aria2cPathHint = aria2c.installed && !aria2c.inPath ? aria2c.pathHint : null;

  const aria2cBinaryDir = aria2c.binaryPath
    ? aria2c.binaryPath.replace(/\/[^/]+$/, "")
    : aria2c.installDir;

  const aria2cWarnDir = aria2c.installed && !aria2c.inPath ? aria2cBinaryDir : null;

  useEffect(() => {
    if (!tvMode || !tvActionSignal) return;
    if (tvActionSignal.type === "prev_subtab") {
      setSectionIdx((i) => (i - 1 + sections.length) % sections.length);
    } else if (tvActionSignal.type === "next_subtab") {
      setSectionIdx((i) => (i + 1) % sections.length);
    } else if (tvActionSignal.type === "action_x") {
      onOpenDownloads();
    } else if (
      tvActionSignal.type === "action_y" &&
      onCheckPackageUpdates &&
      !busy &&
      !checkingPackageUpdates &&
      !retroLoading
    ) {
      void handleCheckAllUpdates();
    }
  }, [tvActionSignal]);

  useEffect(() => {
    if (!tvMode || !onTvHudChange) return;
    onTvHudChange([
      { key: "A", label: t("tv.hudSelect") },
      { key: "X", label: t("downloads.title") },
      ...(onCheckPackageUpdates
        ? [{ key: "Y" as const, label: t("packages.checkUpdates") }]
        : []),
      { key: "VIEW", label: t("tv.hudQuickMenu") },
    ]);
  }, [tvMode, onTvHudChange, onCheckPackageUpdates, t]);

  const body = (
    <Box>
      {!tvMode && (
        <div className="mc-row mc-row--between" style={{ flexWrap: "wrap", gap: "var(--gap-x2)" }}>
          <SubTabs items={sections} current={sectionIdx} onChange={setSectionIdx} />
          <div className="mc-row" style={{ gap: "var(--gap-x2)" }}>
            {totalUpdatesCount > 0 ? (
              <StatusBadge tone="attention">
                {t("packages.updatesAvailable", { count: totalUpdatesCount })}
              </StatusBadge>
            ) : packageUpdates ? (
              <StatusBadge tone="positive">{t("packages.allUpToDate")}</StatusBadge>
            ) : null}
            {onCheckPackageUpdates && (
              <Button
                kind="ghost"
                onClick={() => void handleCheckAllUpdates()}
                disabled={busy || checkingPackageUpdates || retroLoading}
              >
                {checkingPackageUpdates
                  ? t("packages.checkingUpdates")
                  : t("packages.checkUpdates")}
              </Button>
            )}
          </div>
        </div>
      )}

      {sectionIdx === 0 && (
        <>
          <SectionTitle>{t("wine.umuSection")}</SectionTitle>
          <div className="mch-list">
            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">umu-run</span>
                  <StatusBadge tone={umu.installed ? "positive" : "attention"}>
                    {umu.installed ? umu.umuVersion || t("common.installed") : t("common.notInstalled")}
                  </StatusBadge>
                  {umu.managed && <StatusBadge tone="accent">{t("wine.managed")}</StatusBadge>}
                  {umuRunHasUpdate && umuRunUpd?.latestVersion && (
                    <StatusBadge tone="attention">
                      {t("packages.updateTo", { version: umuRunUpd.latestVersion })}
                    </StatusBadge>
                  )}
                  {umu.managed && !umuRunHasUpdate && umuRunUpd?.latestVersion && !umuRunUpd.error && (
                    <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {umu.umuPath || t("wine.umuDownloadHint")}
                </span>
              </div>
              <div className="mc-row">
                <Button
                  kind={!umu.managed || umuRunHasUpdate ? "accent" : "ghost"}
                  onClick={() => onUmuInstall(false)}
                  disabled={busy || (umu.managed && (checkingPackageUpdates || !umuRunHasUpdate))}
                >
                  {umu.managed ? t("wine.umuUpdate") : t("wine.umuInstall")}
                </Button>
                <Button
                  kind={umuAllInstalled && umuAnyUpdate ? "accent" : "ghost"}
                  onClick={() => onUmuSetupAll(false)}
                  disabled={busy || (umuAllInstalled && (checkingPackageUpdates || !umuAnyUpdate))}
                >
                  {umuAllInstalled ? t("packages.updateAll") : t("wine.umuInstallAll")}
                </Button>
              </div>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">{t("wine.anticheatTitle")}</span>
                  <StatusBadge tone={umu.eacInstalled ? "positive" : "attention"}>
                    EAC: {umu.eacInstalled ? "OK" : t("wine.missing")}
                  </StatusBadge>
                  <StatusBadge tone={umu.beInstalled ? "positive" : "attention"}>
                    BattlEye: {umu.beInstalled ? "OK" : t("wine.missing")}
                  </StatusBadge>
                  {umu.componentsVersion && <StatusBadge>{umu.componentsVersion}</StatusBadge>}
                  {umuCompHasUpdate && umuCompUpd?.latestVersion && (
                    <StatusBadge tone="attention">
                      {t("packages.updateTo", { version: umuCompUpd.latestVersion })}
                    </StatusBadge>
                  )}
                  {umuCompInstalled && !umuCompHasUpdate && umuCompUpd?.latestVersion && !umuCompUpd.error && (
                    <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {t("wine.anticheatHint")}
                </span>
              </div>
              <Button
                kind={!umuCompInstalled || umuCompHasUpdate ? "accent" : "ghost"}
                onClick={() => onUmuInstallComponents(false)}
                disabled={busy || (umuCompInstalled && (checkingPackageUpdates || !umuCompHasUpdate))}
              >
                {umuCompInstalled ? t("wine.anticheatUpdate") : t("wine.anticheatInstall")}
              </Button>
            </div>
          </div>
        </>
      )}

      {sectionIdx === 1 && (
        <>
          <SectionTitle>{t("wine.protonManagerTitle", { count: umu.protonTools.length })}</SectionTitle>
          <p className="mc-caption">
            {t("wine.installDirLabel")} <code>{umu.compatibilityDir}</code>
          </p>

          <div className="mch-proton-grid">
            {PROTON_SOURCES.map((src) => {
              const protonUpd = packageUpdates?.proton?.[src.id];
              const isLatestInstalled =
                protonUpd?.installed ??
                umu.protonTools.some((tool) => tool.name === src.latestName);
              const hasUpdate = Boolean(isLatestInstalled && protonUpd?.updateAvailable);
              const updateBtnLabel = !isLatestInstalled
                ? t("wine.installLatest", { name: src.latestName })
                : hasUpdate && protonUpd?.latestVersion
                  ? `${t("wine.updateLatest", { name: src.latestName })} (${protonUpd.latestVersion})`
                  : t("wine.updateLatest", { name: src.latestName });
              return (
                <Fragment key={src.id}>
                  <Button
                    kind={hasUpdate ? "accent" : "ghost"}
                    onClick={() => onUmuInstallProtonLatest(src.id)}
                    disabled={busy || (isLatestInstalled && (checkingPackageUpdates || !hasUpdate))}
                  >
                    {updateBtnLabel}
                  </Button>
                  <Button
                    onClick={() => void openProtonReleasesModal(src.id)}
                    disabled={busy}
                  >
                    {t("wine.showReleases", { label: src.label })}
                  </Button>
                </Fragment>
              );
            })}
          </div>

          {umu.protonTools.length === 0 ? (
            <p className="mc-caption">
              {t("wine.noProtonTools")}
            </p>
          ) : (
            <>
              <SectionTitle>{t("packages.installedTitle")}</SectionTitle>
              <div className="mch-list">
              {umu.protonTools.map((tool) => {
                const matchedSrc = tool.isLatestChannel
                  ? PROTON_SOURCES.find((s) => s.latestName === tool.name)
                  : undefined;
                const toolUpd = matchedSrc ? packageUpdates?.proton?.[matchedSrc.id] : undefined;
                return (
                  <div key={tool.path} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <div className="mc-row">
                        <span className="mch-list-row__title">{tool.name}</span>
                        <StatusBadge tone={tool.isLatestChannel ? "accent" : "neutral"}>
                          {tool.source}
                        </StatusBadge>
                        {toolUpd?.installedVersion && (
                          <StatusBadge>{toolUpd.installedVersion}</StatusBadge>
                        )}
                        {toolUpd?.updateAvailable && toolUpd.latestVersion && (
                          <StatusBadge tone="attention">
                            {t("packages.updateTo", { version: toolUpd.latestVersion })}
                          </StatusBadge>
                        )}
                        {toolUpd && !toolUpd.updateAvailable && toolUpd.latestVersion && !toolUpd.error && (
                          <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                        )}
                      </div>
                      <span className="mch-list-row__sub">{tool.path}</span>
                    </div>
                    {tool.removable && (
                      <Button
                        kind="danger"
                        onClick={() => onUmuRemoveProton(tool.path)}
                        disabled={busy}
                      >
                        {t("common.delete")}
                      </Button>
                    )}
                  </div>
                );
              })}
              </div>
            </>
          )}
        </>
      )}

      {sectionIdx === 2 && (
        <>
          <SectionTitle>{t("packages.toolsTitle")}</SectionTitle>
          <div className="mch-list">
            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Luxtorpeda</span>
                  <StatusBadge tone={luxtorpeda.installed ? "positive" : "attention"}>
                    {luxtorpeda.installed
                      ? luxUpd?.installedVersion || luxtorpeda.version || t("common.installed")
                      : t("common.notInstalled")}
                  </StatusBadge>
                  {luxHasUpdate && luxUpd?.latestVersion && (
                    <StatusBadge tone="attention">
                      {t("packages.updateTo", { version: luxUpd.latestVersion })}
                    </StatusBadge>
                  )}
                  {luxtorpeda.installed && !luxHasUpdate && luxUpd?.latestVersion && !luxUpd.error && (
                    <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {luxtorpeda.path || `${t("wine.installDirLabel")} ${luxtorpeda.compatibilityDir}`}
                </span>
                {luxReleases && (
                  <div className="mc-row" style={{ marginTop: "var(--padding-x2)" }}>
                    {luxReleases.slice(0, 5).map((asset) => (
                      <Button
                        key={asset.url}
                        onClick={() => onLuxtorpedaInstallRelease(asset)}
                        disabled={busy}
                      >
                        {asset.name}
                      </Button>
                    ))}
                  </div>
                )}
              </div>
              <div className="mc-row">
                <Button onClick={loadLuxReleases} disabled={busy || loadingLux}>
                  {loadingLux ? t("common.loading") : t("packages.releasesBtn")}
                </Button>
                <Button
                  kind={!luxtorpeda.installed || luxHasUpdate ? "accent" : "ghost"}
                  onClick={onLuxtorpedaInstallLatest}
                  disabled={busy || (luxtorpeda.installed && (checkingPackageUpdates || !luxHasUpdate))}
                >
                  {luxtorpeda.installed ? t("common.update") : t("packages.installLatest")}
                </Button>
              </div>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Legendary (Epic Games)</span>
                  <StatusBadge tone={legendary.installed ? "positive" : "attention"}>
                    {legendary.installed
                      ? legUpd?.installedVersion || legendary.version || t("common.installed")
                      : t("common.notInstalled")}
                  </StatusBadge>
                  {legHasUpdate && legUpd?.latestVersion && (
                    <StatusBadge tone="attention">
                      {t("packages.updateTo", { version: legUpd.latestVersion })}
                    </StatusBadge>
                  )}
                  {legendary.installed && !legHasUpdate && legUpd?.latestVersion && !legUpd.error && (
                    <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                  )}
                  {legendary.installed ? (
                    <StatusBadge tone={legendary.inPath ? "positive" : "attention"}>
                      {legendary.inPath ? t("packages.legendaryInPath") : t("packages.legendaryNotInPath")}
                    </StatusBadge>
                  ) : (
                    <StatusBadge tone={legendary.installDirInPath ? "accent" : "attention"}>
                      {legendary.installDirInPath ? t("packages.legendaryPathFound") : t("packages.legendaryDefaultDir")}
                    </StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {legendary.binaryPath
                    ? legendary.binaryPath
                    : legendary.installDirInPath
                      ? t("packages.legendaryWillInstallInPath", { dir: legendary.installDir })
                      : t("packages.legendaryWillInstallDefault", { dir: legendary.installDir })}
                </span>
              </div>
              <Button
                kind={!legendary.installed || legHasUpdate ? "accent" : "ghost"}
                onClick={handleLegendaryInstall}
                disabled={busy || (legendary.installed && (checkingPackageUpdates || !legHasUpdate))}
              >
                {legendary.installed ? t("packages.legendaryUpdate") : t("packages.legendaryInstall")}
              </Button>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Winetricks</span>
                  <StatusBadge tone={winetricks.installed ? "positive" : "attention"}>
                    {winetricks.installed
                      ? wtUpd?.installedVersion || winetricks.version || t("common.installed")
                      : t("common.notInstalled")}
                  </StatusBadge>
                  {wtHasUpdate && wtUpd?.latestVersion && (
                    <StatusBadge tone="attention">
                      {t("packages.updateTo", { version: wtUpd.latestVersion })}
                    </StatusBadge>
                  )}
                  {winetricks.installed && !wtHasUpdate && wtUpd?.latestVersion && !wtUpd.error && (
                    <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                  )}
                  {winetricks.installed ? (
                    <StatusBadge tone={winetricks.inPath ? "positive" : "attention"}>
                      {winetricks.inPath
                        ? t("packages.legendaryInPath")
                        : t("packages.legendaryNotInPath")}
                    </StatusBadge>
                  ) : (
                    <StatusBadge tone={winetricks.installDirInPath ? "accent" : "attention"}>
                      {winetricks.installDirInPath
                        ? t("packages.legendaryPathFound")
                        : t("packages.legendaryDefaultDir")}
                    </StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {winetricks.binaryPath
                    ? winetricks.binaryPath
                    : winetricks.installDirInPath
                      ? t("packages.legendaryWillInstallInPath", { dir: winetricks.installDir })
                      : t("packages.legendaryWillInstallDefault", { dir: winetricks.installDir })}
                </span>
              </div>
              <Button
                kind={!winetricks.installed || wtHasUpdate ? "accent" : "ghost"}
                onClick={handleWinetricksInstall}
                disabled={busy || (winetricks.installed && (checkingPackageUpdates || !wtHasUpdate))}
              >
                {winetricks.installed
                  ? t("packages.winetricksUpdate")
                  : t("packages.winetricksInstall")}
              </Button>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">aria2c</span>
                  <StatusBadge tone={aria2c.installed ? "positive" : "attention"}>
                    {aria2c.installed
                      ? aria2cUpd?.installedVersion || aria2c.version || t("common.installed")
                      : t("common.notInstalled")}
                  </StatusBadge>
                  {aria2cHasUpdate && aria2cUpd?.latestVersion && (
                    <StatusBadge tone="attention">
                      {t("packages.updateTo", { version: aria2cUpd.latestVersion })}
                    </StatusBadge>
                  )}
                  {aria2c.installed && !aria2cHasUpdate && aria2cUpd?.latestVersion && !aria2cUpd.error && (
                    <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                  )}
                  {aria2c.installed ? (
                    <StatusBadge tone={aria2c.inPath ? "positive" : "attention"}>
                      {aria2c.inPath
                        ? t("packages.legendaryInPath")
                        : t("packages.legendaryNotInPath")}
                    </StatusBadge>
                  ) : (
                    <StatusBadge tone={aria2c.installDirInPath ? "accent" : "attention"}>
                      {aria2c.installDirInPath
                        ? t("packages.legendaryPathFound")
                        : t("packages.legendaryDefaultDir")}
                    </StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {aria2c.binaryPath
                    ? aria2c.binaryPath
                    : aria2c.installDirInPath
                      ? t("packages.legendaryWillInstallInPath", { dir: aria2c.installDir })
                      : t("packages.legendaryWillInstallDefault", { dir: aria2c.installDir })}
                </span>
              </div>
              <Button
                kind={!aria2c.installed || aria2cHasUpdate ? "accent" : "ghost"}
                onClick={handleAria2cInstall}
                disabled={busy || (aria2c.installed && (checkingPackageUpdates || !aria2cHasUpdate))}
              >
                {aria2c.installed
                  ? t("packages.aria2cUpdate")
                  : t("packages.aria2cInstall")}
              </Button>
            </div>
          </div>

          {legendaryPathHint && legendaryWarnDir && (
            <div className="mch-field-col">
              <p className="mc-caption">
                {t("packages.legendaryPathWarnPrefix")}
                <code>{legendaryWarnDir}</code>
                {t("packages.legendaryPathWarnMid")}
                <code>PATH</code>
                {t("packages.legendaryPathWarnSuffix")}
                <code>~/.bashrc</code>
                {t("packages.legendaryPathWarnOr")}
                <code>~/.zshrc</code>
                {t("packages.legendaryPathWarnEnd")}
              </p>
              <CodeBox value={legendaryPathHint} onCopy={onCopy} copyLabel={t("common.copy")} />
            </div>
          )}

          {winetricksPathHint && winetricksWarnDir && winetricksWarnDir !== legendaryWarnDir && (
            <div className="mch-field-col">
              <p className="mc-caption">
                {t("packages.legendaryPathWarnPrefix")}
                <code>{winetricksWarnDir}</code>
                {t("packages.legendaryPathWarnMid")}
                <code>PATH</code>
                {t("packages.winetricksPathWarnSuffix")}
                <code>~/.bashrc</code>
                {t("packages.legendaryPathWarnOr")}
                <code>~/.zshrc</code>
                {t("packages.legendaryPathWarnEnd")}
              </p>
              <CodeBox value={winetricksPathHint} onCopy={onCopy} copyLabel={t("common.copy")} />
            </div>
          )}

          {aria2cPathHint &&
            aria2cWarnDir &&
            aria2cWarnDir !== legendaryWarnDir &&
            aria2cWarnDir !== winetricksWarnDir && (
              <div className="mch-field-col">
                <p className="mc-caption">
                  {t("packages.legendaryPathWarnPrefix")}
                  <code>{aria2cWarnDir}</code>
                  {t("packages.legendaryPathWarnMid")}
                  <code>PATH</code>
                  {t("packages.aria2cPathWarnSuffix")}
                  <code>~/.bashrc</code>
                  {t("packages.legendaryPathWarnOr")}
                  <code>~/.zshrc</code>
                  {t("packages.legendaryPathWarnEnd")}
                </p>
                <CodeBox value={aria2cPathHint} onCopy={onCopy} copyLabel={t("common.copy")} />
              </div>
            )}
        </>
      )}

      {sectionIdx === 3 && (
        <>
          <div className="mc-row mc-row--between">
            <SectionTitle>{t("packages.catalogTitle")}</SectionTitle>
            <Button kind="accent" onClick={onUpdateSettings} disabled={busy}>
              {t("packages.updateSettings")}
            </Button>
          </div>

          <SectionTitle>{t("packages.releaseTitle")}</SectionTitle>
          {catalogReleases.length === 0 ? (
            <p className="mc-caption">
              {t("packages.emptyReleases")}
            </p>
          ) : (
            <div className="mch-list">
              {catalogReleases.map(([name, pkg]) => {
                const relUpd = packageUpdates?.releasePackages?.[name];
                const relInstalled = Boolean(relUpd?.installed);
                const relHasUpdate = Boolean(relInstalled && relUpd?.updateAvailable);
                return (
                  <div key={name} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <div className="mc-row">
                        <span className="mch-list-row__title">{name}</span>
                        <StatusBadge>{pkg.extension}</StatusBadge>
                        {relInstalled && (
                          <StatusBadge tone="positive">
                            {relUpd?.installedVersion || t("common.installed")}
                          </StatusBadge>
                        )}
                        {relHasUpdate && relUpd?.latestVersion && (
                          <StatusBadge tone="attention">
                            {t("packages.updateTo", { version: relUpd.latestVersion })}
                          </StatusBadge>
                        )}
                        {relInstalled && !relHasUpdate && relUpd?.latestVersion && !relUpd.error && (
                          <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                        )}
                      </div>
                      <span className="mch-list-row__sub">
                        {pkg.author}/{pkg.git_name}
                      </span>
                      {releases[name] && (
                        <div className="mc-row" style={{ marginTop: "var(--padding-x2)" }}>
                          {releases[name].slice(0, 5).map((asset) => (
                            <Button
                              key={asset.url}
                              onClick={() => onInstallRelease(name, asset)}
                              disabled={busy}
                            >
                              {asset.name}
                            </Button>
                          ))}
                        </div>
                      )}
                    </div>
                    <div className="mc-row">
                      <Button onClick={() => loadRel(name)} disabled={busy}>
                        {t("packages.releasesBtn")}
                      </Button>
                      <Button
                        kind={!relInstalled || relHasUpdate ? "accent" : "ghost"}
                        onClick={() => onInstallLatest(name)}
                        disabled={busy || (relInstalled && (checkingPackageUpdates || !relHasUpdate))}
                      >
                        {relInstalled ? t("common.update") : t("packages.installLatest")}
                      </Button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          <SectionTitle>{t("packages.gitTitle")}</SectionTitle>
          {gitPackages.length === 0 ? (
            <p className="mc-caption">
              {t("packages.emptyGit")}
            </p>
          ) : (
            <div className="mch-list">
              {gitPackages.map(([name, pkg]) => {
                const gitUpd = packageUpdates?.gitPackages?.[name];
                const gitInstalled = Boolean(gitUpd?.installed);
                const gitHasUpdate = Boolean(gitInstalled && gitUpd?.updateAvailable);
                return (
                  <div key={name} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <div className="mc-row">
                        <span className="mch-list-row__title">{name}</span>
                        {gitInstalled && (
                          <StatusBadge tone="positive">
                            {gitUpd?.installedVersion || t("common.installed")}
                          </StatusBadge>
                        )}
                        {gitHasUpdate && gitUpd?.latestVersion && (
                          <StatusBadge tone="attention">
                            {t("packages.updateTo", { version: gitUpd.latestVersion })}
                          </StatusBadge>
                        )}
                        {gitInstalled && !gitHasUpdate && gitUpd?.latestVersion && !gitUpd.error && (
                          <StatusBadge tone="positive">{t("packages.upToDate")}</StatusBadge>
                        )}
                      </div>
                      <span className="mch-list-row__sub">{pkg.url}</span>
                    </div>
                    <Button
                      kind={gitHasUpdate ? "accent" : "ghost"}
                      onClick={() => onInstallGit(name)}
                      disabled={busy || (gitInstalled && (checkingPackageUpdates || !gitHasUpdate))}
                    >
                      {gitInstalled ? t("common.update") : t("packages.installFromGit")}
                    </Button>
                  </div>
                );
              })}
            </div>
          )}
        </>
      )}

      {sectionIdx === 4 && (
        <>
          <div className="mc-row mc-row--between" style={{ flexWrap: "wrap", gap: "var(--gap-x2)" }}>
            <div>
              <SectionTitle>{t("packages.retroCoresTitle")}</SectionTitle>
              {retroCatalog && (
                <div className="mc-row" style={{ flexWrap: "wrap", gap: "var(--gap-x2)" }}>
                  <p className="mc-caption">
                    {t("packages.retroCoresDir", { dir: retroCatalog.coresDir })} ·{" "}
                    {retroCatalog.arch}
                  </p>
                  {installedRetroCoresCount > 0 &&
                    (outdatedRetroCores.length > 0 ? (
                      <StatusBadge tone="attention">
                        {t("packages.retroCoresUpdatesAvailable", {
                          count: outdatedRetroCores.length,
                        })}
                      </StatusBadge>
                    ) : (
                      <StatusBadge tone="positive">
                        {t("packages.retroCoresAllUpToDate")}
                      </StatusBadge>
                    ))}
                </div>
              )}
            </div>
            <div className="mc-row" style={{ flexWrap: "wrap", gap: "var(--gap-x2)" }}>
              {activeRetroDownloads.length > 0 && (
                <Button kind="ghost" onClick={onOpenDownloads}>
                  {t("downloads.openPage")} ({activeRetroDownloads.length})
                </Button>
              )}
              {batchRetroTask ? (
                <Button kind="danger" onClick={() => void onCancelDownload(batchRetroTask.id)}>
                  {t("downloads.cancel")} ({Math.round(batchRetroTask.progress * 100)}%)
                </Button>
              ) : (
                outdatedRetroCores.length > 0 && (
                  <Button
                    kind="accent"
                    disabled={busy || retroLoading}
                    onClick={() => void updateAllRetroCores()}
                  >
                    {t("packages.retroCoresUpdateAll", { count: outdatedRetroCores.length })}
                  </Button>
                )
              )}
              <Button
                kind="ghost"
                disabled={retroLoading}
                onClick={() => void loadRetroCatalog(true)}
              >
                {retroLoading
                  ? t("packages.retroCoresCheckingUpdates")
                  : t("packages.retroCoresCheckUpdates")}
              </Button>
            </div>
          </div>

          <div className="mc-row" style={{ flexWrap: "wrap", gap: "var(--gap-x3)" }}>
            <Input
              value={retroQuery}
              onChange={setRetroQuery}
              placeholder={t("packages.retroCoresSearchPlaceholder")}
            />
            <Segmented
              items={[
                `${t("packages.retroCoresAll")} (${retroCatalog?.cores.length ?? 0})`,
                `${t("packages.retroCoresInstalled")} (${installedRetroCoresCount})`,
                `${t("packages.retroCoresUpdatesTab")} (${outdatedRetroCores.length})`,
              ]}
              current={retroFilterTab}
              onChange={setRetroFilterTab}
              ariaLabel={t("packages.sectionRetroCores")}
            />
          </div>

          {retroLoading && !retroCatalog ? (
            <LoadingState label={t("packages.retroCoresLoading")} />
          ) : filteredRetroCores.length === 0 ? (
            <p className="mc-caption">{t("common.nothingFound")}</p>
          ) : (
            <div className="mch-list">
              {filteredRetroCores.map((core) => {
                const coreTask = activeRetroBySlug.get(core.id) ?? null;
                const isWorking = coreTask !== null || retroRemovingId === core.id;
                const metaParts = [
                  core.systemName || core.coreName,
                  core.manufacturer,
                  core.license,
                  core.buildDate,
                ].filter(Boolean);
                return (
                  <div key={core.id} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <div className="mc-row" style={{ flexWrap: "wrap", gap: "var(--gap-x2)" }}>
                        <span className="mch-list-row__title">{core.displayName}</span>
                        {core.installed && (
                          <StatusBadge tone="positive">{t("common.installed")}</StatusBadge>
                        )}
                        {core.updateAvailable && (
                          <StatusBadge tone="attention">
                            {t("packages.retroCoresUpdateAvailable")}
                          </StatusBadge>
                        )}
                        {core.extensions.slice(0, 6).map((ext) => (
                          <span key={ext} className="mch-mc-platform-tag">
                            .{ext}
                          </span>
                        ))}
                        {core.extensions.length > 6 && (
                          <span className="mch-mc-platform-tag mch-mc-platform-tag--more">
                            +{core.extensions.length - 6}
                          </span>
                        )}
                      </div>
                      <span className="mch-list-row__sub">
                        {core.id}
                        {metaParts.length > 0 ? ` · ${metaParts.join(" · ")}` : ""}
                      </span>
                      {core.notes && <span className="mc-caption">{core.notes}</span>}
                    </div>
                    <div className="mc-row">
                      {coreTask ? (
                        <Button kind="ghost" onClick={onOpenDownloads}>
                          {Math.round(coreTask.progress * 100)}%
                        </Button>
                      ) : (
                        <Button
                          kind={!core.installed || core.updateAvailable ? "accent" : "ghost"}
                          disabled={busy || batchRetroTask !== null || retroRemovingId !== null}
                          onClick={() => void installRetroCore(core)}
                        >
                          {isWorking
                            ? t("shell.busy")
                            : !core.installed
                              ? t("common.install")
                              : core.updateAvailable
                                ? t("packages.retroCoresUpdate")
                                : t("packages.retroCoresReinstall")}
                        </Button>
                      )}
                      {core.installed && core.removable && !coreTask && (
                        <Button
                          kind="danger"
                          disabled={busy || batchRetroTask !== null || retroRemovingId !== null}
                          onClick={() => void removeRetroCore(core)}
                        >
                          {t("common.delete")}
                        </Button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </>
      )}

      <Modal
        open={protonModalSource !== null}
        size="wide"
        title={
          protonModalSource
            ? `${protonModalSource.label} — ${t("packages.releasesBtn")}`
            : t("packages.releasesBtn")
        }
        onClose={() => setProtonModalSourceId(null)}
        footer={
          <>
            {protonModalSource && (
              <Button
                kind="ghost"
                onClick={() => void loadProtonReleases(protonModalSource.id)}
                disabled={busy || loadingProton}
              >
                {loadingProton ? t("common.loading") : t("legendary.refreshList")}
              </Button>
            )}
            <Button kind="accent" onClick={() => setProtonModalSourceId(null)}>
              {t("common.close")}
            </Button>
          </>
        }
      >
        {loadingProton ? (
          <LoadingState label={t("common.loading")} />
        ) : protonModalSource && protonReleases[protonModalSource.id]?.length ? (
          <div className="mch-list">
            {protonReleases[protonModalSource.id].map((rel) => (
              <div key={rel.url} className="mch-list-row">
                <div className="mch-list-row__main">
                  <div className="mc-row">
                    <span className="mch-list-row__title">{rel.tag}</span>
                    {rel.installed && (
                      <StatusBadge tone="positive">{t("common.installed")}</StatusBadge>
                    )}
                  </div>
                  <span className="mch-list-row__sub">{rel.assetName}</span>
                </div>
                <div className="mc-row">
                  <Button
                    onClick={() => onUmuInstallProtonRelease(protonModalSource.id, rel, false)}
                    disabled={busy}
                  >
                    {t("common.install")}
                  </Button>
                  <Button
                    kind="ghost"
                    onClick={() => onUmuInstallProtonRelease(protonModalSource.id, rel, true)}
                    disabled={busy}
                  >
                    {t("wine.asLatest")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <p className="mc-caption">{t("common.nothingFound")}</p>
        )}
      </Modal>
    </Box>
  );

  if (tvMode) {
    return (
      <TvTwoPane
        title={t("tab.packages")}
        subtitle={
          totalUpdatesCount > 0
            ? t("packages.updatesAvailable", { count: totalUpdatesCount })
            : packageUpdates
              ? t("packages.allUpToDate")
              : undefined
        }
        items={sections.map((label, idx) => ({
          id: String(idx),
          label,
        }))}
        activeId={String(sectionIdx)}
        onSelect={(id) => setSectionIdx(Number(id))}
        railFooter={
          onCheckPackageUpdates ? (
            <Button
              kind="ghost"
              onClick={() => void handleCheckAllUpdates()}
              disabled={busy || checkingPackageUpdates || retroLoading}
            >
              {checkingPackageUpdates
                ? t("packages.checkingUpdates")
                : t("packages.checkUpdates")}
            </Button>
          ) : undefined
        }
      >
        {body}
      </TvTwoPane>
    );
  }

  return body;
}
