import { useEffect, useState } from "react";
import type { TvHudPrompt } from "../components/tv/TvShell";
import { TvTwoPane } from "../components/tv/TvTwoPane";
import { useI18n } from "../lib/i18n";
import {
  Box,
  Button,
  Input,
  SectionTitle,
  Segmented,
  StatusBadge,
  SubTabs,
} from "../mooncellar-ui";
import type { PrefixLists, UmuStatus } from "../types";

const QUICK_UMU_COMMANDS = ["winecfg", "regedit", "taskmgr", "explorer", "wineserver -k"];

export function WinePage({
  prefixes,
  runners,
  umu,
  winetricksAvailable,
  busy,
  onCreatePrefix,
  onDeletePrefix,
  onPrefixRun,
  onWinetricks,
  onInstallDxvk,
  onInstallVkd3d,
  onAddRunner,
  onDeleteRunner,
  onOpenPackages,
  tvMode = false,
  tvActionSignal = null,
  onTvHudChange,
}: {
  prefixes: PrefixLists;
  runners: PrefixLists;
  umu: UmuStatus;
  winetricksAvailable: boolean;
  busy: boolean;
  onCreatePrefix: (kind: string, arch: string, name: string, path: string, runner: string) => void;
  onDeletePrefix: (kind: string, index: number, removeDir: boolean) => void;
  onPrefixRun: (kind: string, prefix: string, runner: string, cmd: string) => void;
  onWinetricks: (kind: string, prefix: string, runner: string, args: string) => void;
  onInstallDxvk: (prefix: string, runner: string, git: boolean) => void;
  onInstallVkd3d: (prefix: string, runner: string, git: boolean) => void;
  onAddRunner: (kind: string, name: string, path: string) => void;
  onDeleteRunner: (kind: string, index: number, removeDir: boolean) => void;
  onOpenPackages: () => void;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const [kindIdx, setKindIdx] = useState(0);
  const kind = kindIdx === 0 ? "wine" : kindIdx === 1 ? "proton" : "umu";
  const prefixList =
    kind === "umu" ? prefixes.umu : kind === "proton" ? prefixes.proton : prefixes.wine;
  const runnerList = kind === "wine" ? runners.wine : runners.proton;

  const [newPrefixName, setNewPrefixName] = useState("");
  const [newPrefixPath, setNewPrefixPath] = useState("");
  const [archIdx, setArchIdx] = useState(0);
  const [dxvkSourceIdx, setDxvkSourceIdx] = useState(0);
  const [winetricksArgs, setWinetricksArgs] = useState("");
  const [customCmd, setCustomCmd] = useState("winecfg");
  const [newRunnerName, setNewRunnerName] = useState("");
  const [newRunnerPath, setNewRunnerPath] = useState("");

  const [selectedUmuProton, setSelectedUmuProton] = useState("");

  const activeRunner =
    kind === "umu"
      ? selectedUmuProton || umu.protonTools[0]?.path || runners.proton[0]?.path || "GE-Proton"
      : runnerList[0]?.path || (kind === "wine" ? "wine" : "");
  const winetricksDisabled = busy || !winetricksAvailable || (kind === "umu" && !umu.installed);
  const useGitDxvk = dxvkSourceIdx === 1;

  useEffect(() => {
    if (!tvMode || !tvActionSignal) return;
    if (tvActionSignal.type === "prev_subtab") {
      setKindIdx((i) => (i - 1 + 3) % 3);
    } else if (tvActionSignal.type === "next_subtab") {
      setKindIdx((i) => (i + 1) % 3);
    } else if (tvActionSignal.type === "action_y") {
      onOpenPackages();
    }
  }, [tvActionSignal]);

  useEffect(() => {
    if (!tvMode || !onTvHudChange) return;
    onTvHudChange([
      { key: "A", label: t("tv.hudSelect") },
      { key: "Y", label: t("tab.packages") },
      { key: "VIEW", label: t("tv.hudQuickMenu") },
    ]);
  }, [tvMode, onTvHudChange, t]);

  const body = (
    <Box>
      {!tvMode && <SubTabs items={["Wine", "Proton", "UMU"]} current={kindIdx} onChange={setKindIdx} />}

      {kind === "umu" && (
        <>
          <div className="mc-row mc-row--between">
            <div className="mc-row">
              <StatusBadge tone={umu.installed ? "positive" : "attention"}>
                umu-run: {umu.installed ? umu.umuVersion || t("common.installed") : t("common.notInstalled")}
              </StatusBadge>
              <StatusBadge tone={umu.eacInstalled ? "positive" : "attention"}>
                EAC: {umu.eacInstalled ? "OK" : t("wine.missing")}
              </StatusBadge>
              <StatusBadge tone={umu.beInstalled ? "positive" : "attention"}>
                BattlEye: {umu.beInstalled ? "OK" : t("wine.missing")}
              </StatusBadge>
              {!winetricksAvailable && (
                <StatusBadge tone="attention">{t("wine.winetricksMissingBadge")}</StatusBadge>
              )}
            </div>
            <Button kind="ghost" onClick={onOpenPackages}>
              {t("wine.openPackagesBtn")}
            </Button>
          </div>

          <SectionTitle>{t("wine.activeProtonTitle", { count: umu.protonTools.length })}</SectionTitle>
          {umu.protonTools.length === 0 ? (
            <p className="mc-caption">
              {t("wine.noProtonToolsInPackages")}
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
      {!winetricksAvailable && kind !== "umu" && (
        <div className="mc-row mc-row--between">
          <StatusBadge tone="attention">{t("wine.winetricksMissingBadge")}</StatusBadge>
          <Button kind="ghost" onClick={onOpenPackages}>
            {t("wine.installWinetricksBtn")}
          </Button>
        </div>
      )}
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

      {kind === "wine" && (
        <div className="mc-row">
          <span className="mc-caption">{t("wine.dxvkSourceLabel")}</span>
          <Segmented
            items={[t("wine.dxvkSourceRelease"), t("wine.dxvkSourceGit")]}
            current={dxvkSourceIdx}
            onChange={setDxvkSourceIdx}
          />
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
                  disabled={winetricksDisabled}
                  title={!winetricksAvailable ? t("wine.winetricksNotInstalled") : undefined}
                >
                  Winetricks
                </Button>
                {kind === "wine" && (
                  <>
                    <Button onClick={() => onInstallDxvk(p.path, activeRunner, useGitDxvk)} disabled={busy}>
                      {useGitDxvk ? "DXVK (git)" : "DXVK"}
                    </Button>
                    <Button onClick={() => onInstallVkd3d(p.path, activeRunner, useGitDxvk)} disabled={busy}>
                      {useGitDxvk ? "VKD3D (git)" : "VKD3D"}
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

  if (tvMode) {
    return (
      <TvTwoPane
        title={t("tab.wineUmu")}
        subtitle={activeRunner || undefined}
        items={[
          { id: "0", label: "Wine", badge: prefixes.wine.length || undefined },
          { id: "1", label: "Proton", badge: prefixes.proton.length || undefined },
          {
            id: "2",
            label: "UMU",
            badge: prefixes.umu.length || undefined,
            tone: umu.installed ? "positive" : "attention",
          },
        ]}
        activeId={String(kindIdx)}
        onSelect={(id) => setKindIdx(Number(id))}
        railFooter={
          <Button kind="ghost" onClick={onOpenPackages}>
            {t("wine.openPackagesBtn")}
          </Button>
        }
      >
        {body}
      </TvTwoPane>
    );
  }

  return body;
}
