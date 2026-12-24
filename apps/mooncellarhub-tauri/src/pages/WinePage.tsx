import { useState } from "react";
import { Box, Button, Input, SectionTitle, Segmented } from "../mooncellar-ui";
import type { PrefixLists } from "../types";

export function WinePage({
  prefixes,
  runners,
  busy,
  onCreatePrefix,
  onDeletePrefix,
  onPrefixRun,
  onWinetricks,
  onInstallDxvk,
  onInstallVkd3d,
  onAddRunner,
  onDeleteRunner,
}: {
  prefixes: PrefixLists;
  runners: PrefixLists;
  busy: boolean;
  onCreatePrefix: (kind: string, arch: string, name: string, path: string, runner: string) => void;
  onDeletePrefix: (kind: string, index: number, removeDir: boolean) => void;
  onPrefixRun: (kind: string, prefix: string, runner: string, cmd: string) => void;
  onWinetricks: (kind: string, prefix: string, runner: string, args: string) => void;
  onInstallDxvk: (prefix: string, runner: string, git: boolean) => void;
  onInstallVkd3d: (prefix: string, runner: string, git: boolean) => void;
  onAddRunner: (kind: string, name: string, path: string) => void;
  onDeleteRunner: (kind: string, index: number, removeDir: boolean) => void;
}) {
  const [kindIdx, setKindIdx] = useState(0);
  const kind = kindIdx === 0 ? "wine" : "proton";
  const prefixList = kind === "wine" ? prefixes.wine : prefixes.proton;
  const runnerList = kind === "wine" ? runners.wine : runners.proton;

  const [newPrefixName, setNewPrefixName] = useState("");
  const [newPrefixPath, setNewPrefixPath] = useState("");
  const [archIdx, setArchIdx] = useState(0);
  const [winetricksArgs, setWinetricksArgs] = useState("dxvk corefonts");
  const [customCmd, setCustomCmd] = useState("winecfg");
  const [newRunnerName, setNewRunnerName] = useState("");
  const [newRunnerPath, setNewRunnerPath] = useState("");

  const activeRunner = runnerList[0]?.path || (kind === "wine" ? "wine" : "");

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>Префиксы и раннеры</SectionTitle>
        <Segmented items={["Wine", "Proton"]} current={kindIdx} onChange={setKindIdx} />
      </div>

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
            onCreatePrefix(kind, archIdx === 0 ? "win64" : "win32", newPrefixName, newPrefixPath, activeRunner);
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
          placeholder="Команда для префикса (например winecfg)"
        />
        <Input
          value={winetricksArgs}
          onChange={setWinetricksArgs}
          placeholder="Аргументы winetricks (например dxvk corefonts)"
        />
      </div>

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
                <Button onClick={() => onPrefixRun(kind, p.path, activeRunner, customCmd)} disabled={busy}>
                  Запустить
                </Button>
                <Button onClick={() => onWinetricks(kind, p.path, activeRunner, winetricksArgs)} disabled={busy}>
                  Winetricks
                </Button>
                <Button onClick={() => onInstallDxvk(p.path, activeRunner, false)} disabled={busy}>
                  DXVK
                </Button>
                <Button onClick={() => onInstallVkd3d(p.path, activeRunner, false)} disabled={busy}>
                  VKD3D
                </Button>
                <Button kind="danger" onClick={() => onDeletePrefix(kind, idx, false)} disabled={busy}>
                  Убрать
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}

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
    </Box>
  );
}
