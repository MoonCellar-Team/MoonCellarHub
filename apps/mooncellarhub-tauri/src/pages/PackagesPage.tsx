import { Fragment, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { useI18n } from "../lib/i18n";
import {
  Box,
  Button,
  Modal,
  SectionTitle,
  Segmented,
  StatusBadge,
} from "../mooncellar-ui";
import type {
  LegendaryInstallResult,
  LegendaryStatus,
  LuxtorpedaStatus,
  PackagesFile,
  ProtonRelease,
  ReleaseAsset,
  UmuStatus,
  WinetricksInstallResult,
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
  onCopy,
  onNotify,
}: {
  packages: PackagesFile;
  umu: UmuStatus;
  luxtorpeda: LuxtorpedaStatus;
  legendary: LegendaryStatus;
  winetricks: WinetricksStatus;
  busy: boolean;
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
  onLegendaryInstall: () => Promise<LegendaryInstallResult | null>;
  onWinetricksInstall: () => Promise<WinetricksInstallResult | null>;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [sectionIdx, setSectionIdx] = useState(0);
  const [releases, setReleases] = useState<Record<string, ReleaseAsset[]>>({});
  const [luxReleases, setLuxReleases] = useState<ReleaseAsset[] | null>(null);
  const [loadingLux, setLoadingLux] = useState(false);
  const [protonModalSourceId, setProtonModalSourceId] = useState<string | null>(null);
  const [protonReleases, setProtonReleases] = useState<Record<string, ProtonRelease[]>>({});
  const [loadingProton, setLoadingProton] = useState(false);
  const [lastLegendaryInstall, setLastLegendaryInstall] = useState<LegendaryInstallResult | null>(
    null,
  );
  const [lastWinetricksInstall, setLastWinetricksInstall] =
    useState<WinetricksInstallResult | null>(null);

  const sections = [
    t("packages.sectionUmu"),
    t("packages.sectionProton"),
    t("packages.sectionTools"),
    t("packages.sectionCatalog"),
  ];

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
    const res = await onLegendaryInstall();
    if (res) {
      setLastLegendaryInstall(res);
    }
  };

  const handleWinetricksInstall = async () => {
    const res = await onWinetricksInstall();
    if (res) {
      setLastWinetricksInstall(res);
    }
  };

  const legendaryPathHint =
    (lastLegendaryInstall && !lastLegendaryInstall.inPath
      ? lastLegendaryInstall.pathHint
      : null) || (legendary.installed && !legendary.inPath ? legendary.pathHint : null);

  const legendaryBinaryDir = legendary.binaryPath
    ? legendary.binaryPath.replace(/\/[^/]+$/, "")
    : legendary.installDir;

  const legendaryWarnDir =
    (lastLegendaryInstall && !lastLegendaryInstall.inPath
      ? lastLegendaryInstall.installDir
      : null) || (legendary.installed && !legendary.inPath ? legendaryBinaryDir : null);

  const winetricksPathHint =
    (lastWinetricksInstall && !lastWinetricksInstall.inPath
      ? lastWinetricksInstall.pathHint
      : null) || (winetricks.installed && !winetricks.inPath ? winetricks.pathHint : null);

  const winetricksBinaryDir = winetricks.binaryPath
    ? winetricks.binaryPath.replace(/\/[^/]+$/, "")
    : winetricks.installDir;

  const winetricksWarnDir =
    (lastWinetricksInstall && !lastWinetricksInstall.inPath
      ? lastWinetricksInstall.installDir
      : null) || (winetricks.installed && !winetricks.inPath ? winetricksBinaryDir : null);

  return (
    <Box>
      <div className="mch-tabs-center">
        <Segmented items={sections} current={sectionIdx} onChange={setSectionIdx} />
      </div>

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
                  <div className="mc-row" style={{ marginTop: "var(--gap-x2)" }}>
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
                      <div className="mc-row" style={{ marginTop: "var(--gap-x2)" }}>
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
          <div className="mch-loading-state" role="status" aria-live="polite">
            <span className="mch-spinner" aria-hidden="true" />
            <span>{t("common.loading")}</span>
          </div>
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
