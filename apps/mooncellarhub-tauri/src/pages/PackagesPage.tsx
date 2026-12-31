import { Fragment, useCallback, useEffect, useMemo, useState } from "react";
import { CodeBox } from "../components/CodeBox";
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
  DownloadTask,
  LegendaryStatus,
  LuxtorpedaStatus,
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
  busy,
  downloads: downloadsProp,
  retroCatalogRev = 0,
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
  onCancelDownload,
  onOpenDownloads,
  onReload,
  onCopy,
  onNotify,
}: {
  packages: PackagesFile;
  umu: UmuStatus;
  luxtorpeda: LuxtorpedaStatus;
  legendary: LegendaryStatus;
  winetricks: WinetricksStatus;
  busy: boolean;
  downloads?: DownloadTask[];
  retroCatalogRev?: number;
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
  onCancelDownload: (id: string) => void | Promise<void>;
  onOpenDownloads: () => void;
  onReload: () => Promise<void>;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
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

  const sections = [
    t("packages.sectionUmu"),
    t("packages.sectionProton"),
    t("packages.sectionTools"),
    t("packages.sectionCatalog"),
    t("packages.sectionRetroCores"),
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
    [onNotify, t],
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

  return (
    <Box>
      <SubTabs items={sections} current={sectionIdx} onChange={setSectionIdx} />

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
                </div>
                <span className="mch-list-row__sub">
                  {umu.umuPath || t("wine.umuDownloadHint")}
                </span>
              </div>
              <div className="mc-row">
                <Button kind="accent" onClick={() => onUmuInstall(false)} disabled={busy}>
                  {umu.managed ? t("wine.umuUpdate") : t("wine.umuInstall")}
                </Button>
                <Button kind="ghost" onClick={() => onUmuSetupAll(false)} disabled={busy}>
                  {t("wine.umuInstallAll")}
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
                </div>
                <span className="mch-list-row__sub">
                  {t("wine.anticheatHint")}
                </span>
              </div>
              <Button onClick={() => onUmuInstallComponents(false)} disabled={busy}>
                {umu.eacInstalled && umu.beInstalled ? t("wine.anticheatUpdate") : t("wine.anticheatInstall")}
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
            {PROTON_SOURCES.map((src) => (
              <Fragment key={src.id}>
                <Button
                  kind="accent"
                  onClick={() => onUmuInstallProtonLatest(src.id)}
                  disabled={busy}
                >
                  {t("wine.updateLatest", { name: src.latestName })}
                </Button>
                <Button
                  onClick={() => void openProtonReleasesModal(src.id)}
                  disabled={busy}
                >
                  {t("wine.showReleases", { label: src.label })}
                </Button>
              </Fragment>
            ))}
          </div>

          {umu.protonTools.length === 0 ? (
            <p className="mc-caption">
              {t("wine.noProtonTools")}
            </p>
          ) : (
            <>
              <SectionTitle>{t("packages.installedTitle")}</SectionTitle>
              <div className="mch-list">
              {umu.protonTools.map((tool) => (
                <div key={tool.path} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{tool.name}</span>
                      <StatusBadge tone={tool.isLatestChannel ? "accent" : "neutral"}>
                        {tool.source}
                      </StatusBadge>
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
              ))}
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
                    {luxtorpeda.installed ? t("common.installed") : t("common.notInstalled")}
                  </StatusBadge>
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
                <Button kind="accent" onClick={onLuxtorpedaInstallLatest} disabled={busy}>
                  {luxtorpeda.installed ? t("common.update") : t("packages.installLatest")}
                </Button>
              </div>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Legendary (Epic Games)</span>
                  <StatusBadge tone={legendary.installed ? "positive" : "attention"}>
                    {legendary.installed ? legendary.version || t("common.installed") : t("common.notInstalled")}
                  </StatusBadge>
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
              <Button kind="accent" onClick={handleLegendaryInstall} disabled={busy}>
                {legendary.installed ? t("packages.legendaryUpdate") : t("packages.legendaryInstall")}
              </Button>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Winetricks</span>
                  <StatusBadge tone={winetricks.installed ? "positive" : "attention"}>
                    {winetricks.installed
                      ? winetricks.version || t("common.installed")
                      : t("common.notInstalled")}
                  </StatusBadge>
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
              <Button kind="accent" onClick={handleWinetricksInstall} disabled={busy}>
                {winetricks.installed
                  ? t("packages.winetricksUpdate")
                  : t("packages.winetricksInstall")}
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
              {catalogReleases.map(([name, pkg]) => (
                <div key={name} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{name}</span>
                      <StatusBadge>{pkg.extension}</StatusBadge>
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
                    <Button kind="accent" onClick={() => onInstallLatest(name)} disabled={busy}>
                      {t("packages.installLatest")}
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}

          <SectionTitle>{t("packages.gitTitle")}</SectionTitle>
          {gitPackages.length === 0 ? (
            <p className="mc-caption">
              {t("packages.emptyGit")}
            </p>
          ) : (
            <div className="mch-list">
              {gitPackages.map(([name, pkg]) => (
                <div key={name} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <span className="mch-list-row__title">{name}</span>
                    <span className="mch-list-row__sub">{pkg.url}</span>
                  </div>
                  <Button onClick={() => onInstallGit(name)} disabled={busy}>
                    {t("packages.installFromGit")}
                  </Button>
                </div>
              ))}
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
}
