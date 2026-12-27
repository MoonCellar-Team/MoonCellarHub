import { useState } from "react";
import { useI18n } from "../lib/i18n";
import { Box, Button, Input, Scrollbar, SectionTitle, Segmented, StatusBadge } from "../mooncellar-ui";
import type { PrefixLists, ProtonRelease, UmuStatus } from "../types";

const PROTON_SOURCES: Array<{ id: string; label: string; latestName: string }> = [
  { id: "ge", label: "GE-Proton", latestName: "Proton-GE Latest" },
  { id: "cachyos", label: "Proton-CachyOS", latestName: "Proton-CachyOS Latest" },
  { id: "dw", label: "DW-Proton", latestName: "DW-Proton Latest" },
  { id: "wineland", label: "Proton-Wineland", latestName: "Proton-Wineland Latest" },
];

const QUICK_UMU_COMMANDS = ["winecfg", "regedit", "taskmgr", "explorer", "wineserver -k"];

export function WinePage({
  prefixes,
  runners,
  umu,
  busy,
  onCreatePrefix,
  onDeletePrefix,
  onPrefixRun,
  onWinetricks,
  onInstallDxvk,
  onInstallVkd3d,
  onAddRunner,
  onDeleteRunner,
  onUmuInstall,
  onUmuInstallComponents,
  onUmuSetupAll,
  onUmuFetchProtonReleases,
  onUmuInstallProtonLatest,
  onUmuInstallProtonRelease,
  onUmuRemoveProton,
  onNotify,
}: {
  prefixes: PrefixLists;
  runners: PrefixLists;
  umu: UmuStatus;
  busy: boolean;
  onCreatePrefix: (kind: string, arch: string, name: string, path: string, runner: string) => void;
  onDeletePrefix: (kind: string, index: number, removeDir: boolean) => void;
  onPrefixRun: (kind: string, prefix: string, runner: string, cmd: string) => void;
  onWinetricks: (kind: string, prefix: string, runner: string, args: string) => void;
  onInstallDxvk: (prefix: string, runner: string, git: boolean) => void;
  onInstallVkd3d: (prefix: string, runner: string, git: boolean) => void;
  onAddRunner: (kind: string, name: string, path: string) => void;
  onDeleteRunner: (kind: string, index: number, removeDir: boolean) => void;
  onUmuInstall: (force: boolean) => void;
  onUmuInstallComponents: (force: boolean) => void;
  onUmuSetupAll: (force: boolean) => void;
  onUmuFetchProtonReleases: (source: string) => Promise<ProtonRelease[]>;
  onUmuInstallProtonLatest: (source: string) => void;
  onUmuInstallProtonRelease: (source: string, release: ProtonRelease, asLatest: boolean) => void;
  onUmuRemoveProton: (path: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [kindIdx, setKindIdx] = useState(0);
  const kind = kindIdx === 0 ? "wine" : kindIdx === 1 ? "proton" : "umu";
  const prefixList = kind === "wine" ? prefixes.wine : prefixes.proton;
  const runnerList = kind === "wine" ? runners.wine : runners.proton;

  const [newPrefixName, setNewPrefixName] = useState("");
  const [newPrefixPath, setNewPrefixPath] = useState("");
  const [archIdx, setArchIdx] = useState(0);
  const [winetricksArgs, setWinetricksArgs] = useState("");
  const [customCmd, setCustomCmd] = useState("winecfg");
  const [newRunnerName, setNewRunnerName] = useState("");
  const [newRunnerPath, setNewRunnerPath] = useState("");

  // UMU Proton manager state
  const [selectedUmuProton, setSelectedUmuProton] = useState("");
  const [protonSourceIdx, setProtonSourceIdx] = useState(0);
  const [protonReleases, setProtonReleases] = useState<Record<string, ProtonRelease[]>>({});
  const [loadingReleases, setLoadingReleases] = useState(false);

  const activeProtonSource = PROTON_SOURCES[protonSourceIdx];
  const activeRunner =
    kind === "umu"
      ? selectedUmuProton || umu.protonTools[0]?.path || runners.proton[0]?.path || "GE-Proton"
      : runnerList[0]?.path || (kind === "wine" ? "wine" : "");

  const loadProtonReleases = async (sourceId: string) => {
    setLoadingReleases(true);
    try {
      const list = await onUmuFetchProtonReleases(sourceId);
      setProtonReleases((prev) => ({ ...prev, [sourceId]: list }));
    } catch (err) {
      onNotify(t("wine.protonReleasesToast"), String(err));
    } finally {
      setLoadingReleases(false);
    }
  };

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>{t("wine.title")}</SectionTitle>
        <Segmented items={["Wine", "Proton", "UMU"]} current={kindIdx} onChange={setKindIdx} />
      </div>

      {kind === "umu" && (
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

          <SectionTitle>{t("wine.protonManagerTitle", { count: umu.protonTools.length })}</SectionTitle>
          <p className="mc-caption">
            {t("wine.installDirLabel")} <code>{umu.compatibilityDir}</code>
          </p>

          <div className="mc-row">
            {PROTON_SOURCES.map((src) => (
              <Button
                key={src.id}
                kind="accent"
                onClick={() => onUmuInstallProtonLatest(src.id)}
                disabled={busy}
              >
                {t("wine.updateLatest", { name: src.latestName })}
              </Button>
            ))}
          </div>

          <div className="mc-row mc-row--between">
            <Segmented
              items={PROTON_SOURCES.map((s) => s.label)}
              current={protonSourceIdx}
              onChange={setProtonSourceIdx}
            />
            <Button
              onClick={() => loadProtonReleases(activeProtonSource.id)}
              disabled={busy || loadingReleases}
            >
              {loadingReleases
                ? t("common.loading")
                : t("wine.showReleases", { label: activeProtonSource.label })}
            </Button>
          </div>

          {protonReleases[activeProtonSource.id] && (
            <Scrollbar maxHeight={200} contentClassName="mch-list">
              {protonReleases[activeProtonSource.id].slice(0, 12).map((rel) => (
                <div key={rel.url} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{rel.tag}</span>
                      {rel.installed && <StatusBadge tone="positive">{t("common.installed")}</StatusBadge>}
                    </div>
                    <span className="mch-list-row__sub">{rel.assetName}</span>
                  </div>
                  <div className="mc-row">
                    <Button
                      onClick={() => onUmuInstallProtonRelease(activeProtonSource.id, rel, false)}
                      disabled={busy}
                    >
                      {t("common.install")}
                    </Button>
                    <Button
                      kind="ghost"
                      onClick={() => onUmuInstallProtonRelease(activeProtonSource.id, rel, true)}
                      disabled={busy}
                    >
                      {t("wine.asLatest")}
                    </Button>
                  </div>
                </div>
              ))}
            </Scrollbar>
          )}

          {umu.protonTools.length === 0 ? (
            <p className="mc-caption">
              {t("wine.noProtonTools")}
            </p>
          ) : (
            <div className="mch-list">
              {umu.protonTools.map((tool) => (
                <div key={tool.path} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{tool.name}</span>
                      <StatusBadge tone={tool.isLatestChannel ? "accent" : "neutral"}>
                        {tool.source}
                      </StatusBadge>
                      {activeRunner === tool.path && (
                        <StatusBadge tone="positive">{t("wine.activeForPrefixes")}</StatusBadge>
                      )}
                    </div>
                    <span className="mch-list-row__sub">{tool.path}</span>
                  </div>
                  <div className="mc-row">
                    <Button
                      kind={activeRunner === tool.path ? "accent" : "default"}
                      onClick={() => setSelectedUmuProton(tool.path)}
                    >
                      {t("common.select")}
                    </Button>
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
                </div>
              ))}
            </div>
          )}
        </>
      )}

      <SectionTitle>{t("wine.createPrefixTitle", { kind })}</SectionTitle>
      <div className="mch-grid-2">
        <Input value={newPrefixName} onChange={setNewPrefixName} placeholder={t("wine.prefixNamePlaceholder")} />
        <Input value={newPrefixPath} onChange={setNewPrefixPath} placeholder="/path/to/prefix" />
      </div>
      <div className="mc-row">
        <Segmented items={["win64", "win32"]} current={archIdx} onChange={setArchIdx} />
        <Button
          kind="accent"
          disabled={busy || !newPrefixPath.trim()}
          onClick={() => {
            onCreatePrefix(
              kind,
              archIdx === 0 ? "win64" : "win32",
              newPrefixName,
              newPrefixPath,
              activeRunner,
            );
            setNewPrefixName("");
            setNewPrefixPath("");
          }}
        >
          {t("wine.createPrefixBtn")}
        </Button>
      </div>

      <SectionTitle>{t("wine.prefixesTitle", { count: prefixList.length })}</SectionTitle>
      <div className="mch-grid-2">
        <Input
          value={customCmd}
          onChange={setCustomCmd}
          placeholder={t("wine.commandPlaceholder")}
        />
        <Input
          value={winetricksArgs}
          onChange={setWinetricksArgs}
          placeholder={
            kind === "umu"
              ? t("wine.winetricksUmuPlaceholder")
              : t("wine.winetricksPlaceholder")
          }
        />
      </div>

      {kind === "umu" && (
        <div className="mc-row">
          {QUICK_UMU_COMMANDS.map((cmd) => (
            <Button
              key={cmd}
              kind={customCmd === cmd ? "accent" : "ghost"}
              onClick={() => setCustomCmd(cmd)}
            >
              {cmd}
            </Button>
          ))}
        </div>
      )}

      {prefixList.length === 0 ? (
        <p className="mc-caption">{t("wine.noPrefixes", { kind })}</p>
      ) : (
        <div className="mch-list">
          {prefixList.map((p, idx) => (
            <div key={p.path} className="mch-list-row">
              <div className="mch-list-row__main">
                <span className="mch-list-row__title">{p.name}</span>
                <span className="mch-list-row__sub">{p.path}</span>
              </div>
              <div className="mc-row">
                <Button
                  onClick={() => onPrefixRun(kind, p.path, activeRunner, customCmd)}
                  disabled={busy}
                >
                  {t("wine.runBtn")}
                </Button>
                <Button
                  onClick={() => onWinetricks(kind, p.path, activeRunner, winetricksArgs)}
                  disabled={busy}
                >
                  Winetricks
                </Button>
                {kind !== "umu" && (
                  <>
                    <Button onClick={() => onInstallDxvk(p.path, activeRunner, false)} disabled={busy}>
                      DXVK
                    </Button>
                    <Button onClick={() => onInstallVkd3d(p.path, activeRunner, false)} disabled={busy}>
                      VKD3D
                    </Button>
                  </>
                )}
                <Button
                  kind="danger"
                  onClick={() => onDeletePrefix(kind, idx, false)}
                  disabled={busy}
                >
                  {t("common.remove")}
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}

      {kind !== "umu" && (
        <>
          <SectionTitle>{t("wine.runnersTitle", { count: runnerList.length })}</SectionTitle>
          <div className="mch-grid-2">
            <Input value={newRunnerName} onChange={setNewRunnerName} placeholder={t("wine.runnerNamePlaceholder")} />
            <Input value={newRunnerPath} onChange={setNewRunnerPath} placeholder="/path/to/runner" />
          </div>
          <div className="mc-row">
            <Button
              kind="accent"
              disabled={busy || !newRunnerName.trim() || !newRunnerPath.trim()}
              onClick={() => {
                onAddRunner(kind, newRunnerName, newRunnerPath);
                setNewRunnerName("");
                setNewRunnerPath("");
              }}
            >
              {t("wine.addRunnerBtn")}
            </Button>
          </div>

          <div className="mch-list">
            {runnerList.map((r, idx) => (
              <div key={r.path} className="mch-list-row">
                <div className="mch-list-row__main">
                  <span className="mch-list-row__title">{r.name}</span>
                  <span className="mch-list-row__sub">{r.path}</span>
                </div>
                <Button kind="danger" onClick={() => onDeleteRunner(kind, idx, false)} disabled={busy}>
                  {t("common.delete")}
                </Button>
              </div>
            ))}
          </div>
        </>
      )}
    </Box>
  );
}
