import { useState } from "react";
import { Box, Button, Input, SectionTitle, Segmented, StatusBadge } from "../mooncellar-ui";
import type { PrefixLists, UmuStatus } from "../types";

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
  onOpenPackages,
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
  onOpenPackages: () => void;
}) {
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

  const [selectedUmuProton, setSelectedUmuProton] = useState("");

  const activeRunner =
    kind === "umu"
      ? selectedUmuProton || umu.protonTools[0]?.path || runners.proton[0]?.path || "GE-Proton"
      : runnerList[0]?.path || (kind === "wine" ? "wine" : "");

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>Префиксы, раннеры и UMU</SectionTitle>
        <Segmented items={["Wine", "Proton", "UMU"]} current={kindIdx} onChange={setKindIdx} />
      </div>

      {kind === "umu" && (
        <>
          <div className="mc-row mc-row--between">
            <div className="mc-row">
              <StatusBadge tone={umu.installed ? "positive" : "attention"}>
                umu-run: {umu.installed ? umu.umuVersion || "установлен" : "не установлен"}
              </StatusBadge>
              <StatusBadge tone={umu.eacInstalled ? "positive" : "attention"}>
                EAC: {umu.eacInstalled ? "OK" : "нет"}
              </StatusBadge>
              <StatusBadge tone={umu.beInstalled ? "positive" : "attention"}>
                BattlEye: {umu.beInstalled ? "OK" : "нет"}
              </StatusBadge>
            </div>
            <Button kind="ghost" onClick={onOpenPackages}>
              Установка UMU и Proton в «Пакетах»
            </Button>
          </div>

          <SectionTitle>Активный Proton для UMU ({umu.protonTools.length})</SectionTitle>
          {umu.protonTools.length === 0 ? (
            <p className="mc-caption">
              Установленные сборки Proton не найдены. Установите Proton на вкладке «Пакеты» → «Proton».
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
                        <StatusBadge tone="positive">активный для префиксов</StatusBadge>
                      )}
                    </div>
                    <span className="mch-list-row__sub">{tool.path}</span>
                  </div>
                  <div className="mc-row">
                    <Button
                      kind={activeRunner === tool.path ? "accent" : "default"}
                      onClick={() => setSelectedUmuProton(tool.path)}
                    >
                      Выбрать
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </>
      )}

      <SectionTitle>Создать префикс ({kind})</SectionTitle>
      <div className="mch-grid-2">
        <Input value={newPrefixName} onChange={setNewPrefixName} placeholder="Имя префикса" />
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
          Создать префикс
        </Button>
      </div>

      <SectionTitle>Префиксы ({prefixList.length})</SectionTitle>
      <div className="mch-grid-2">
        <Input
          value={customCmd}
          onChange={setCustomCmd}
          placeholder="Команда, .exe или .reg (например winecfg)"
        />
        <Input
          value={winetricksArgs}
          onChange={setWinetricksArgs}
          placeholder={
            kind === "umu"
              ? "Аргументы winetricks (если пусто — откроется окно)"
              : "Аргументы winetricks (например dxvk corefonts)"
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
        <p className="mc-caption">Префиксов {kind} пока нет.</p>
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
                  Запустить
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
                  Убрать
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}

      {kind !== "umu" && (
        <>
          <SectionTitle>Раннеры ({runnerList.length})</SectionTitle>
          <div className="mch-grid-2">
            <Input value={newRunnerName} onChange={setNewRunnerName} placeholder="Название раннера" />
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
              Добавить раннер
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
                  Удалить
                </Button>
              </div>
            ))}
          </div>
        </>
      )}
    </Box>
  );
}
