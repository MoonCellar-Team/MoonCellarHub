import { useEffect, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  SectionTitle,
  Segmented,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import {
  buildSettingValue,
  extractSettingInput,
  isSettingAllowedFor,
  isSettingInputBased,
  parseMarkup,
  type CompatTool,
  type Launcher,
  type PrefixLists,
  type RetroCore,
  type SettingGroup,
  type SgdbGame,
  type SgdbIcon,
} from "../types";

const TYPES = ["wine", "proton", "umu", "legendary", "retroarch", "linux"];
const UMU_STORES = ["none", "egs", "gog", "ea", "battlenet", "ubisoft", "amazon"];
const UMU_RUNTIMES = ["", "umu-steamrt4", "umu-sniper", "umu-soldier", "umu-scout", "umu-host"];

export function EditorPage({
  draft,
  previousName,
  iconSrc,
  catalog,
  prefixes,
  runners,
  protonTools,
  cores,
  busy,
  onChange,
  onSave,
  onCancel,
  onCopy,
  onIconUpdated,
  onNotify,
}: {
  draft: Launcher;
  previousName: string | null;
  iconSrc?: string;
  catalog: SettingGroup[];
  prefixes: PrefixLists;
  runners: PrefixLists;
  protonTools: CompatTool[];
  cores: RetroCore[];
  busy: boolean;
  onChange: (next: Launcher) => void;
  onSave: () => void;
  onCancel: () => void;
  onCopy: (text: string) => void;
  onIconUpdated: (name: string, dataUrl: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const [preview, setPreview] = useState("");
  const [filter, setFilter] = useState("");
  const [localIconPath, setLocalIconPath] = useState("");

  // SteamGridDB picker modal state
  const [sgdbOpen, setSgdbOpen] = useState(false);
  const [sgdbQuery, setSgdbQuery] = useState("");
  const [sgdbGames, setSgdbGames] = useState<SgdbGame[]>([]);
  const [sgdbSelectedGame, setSgdbSelectedGame] = useState<SgdbGame | null>(null);
  const [sgdbIcons, setSgdbIcons] = useState<SgdbIcon[]>([]);
  const [sgdbLoading, setSgdbLoading] = useState(false);

  useEffect(() => {
    invokeOrFallback<string>("preview_command", { launcher: draft }, () => "(Web preview)").then(
      setPreview,
    );
  }, [draft]);

  const typeIdx = Math.max(0, TYPES.indexOf(draft.info.type));
  const prefixKind =
    draft.info.type === "proton" ||
    draft.info.type === "umu" ||
    (draft.info.type === "legendary" &&
      (draft.info.runnerType === "proton" || draft.info.runnerType === "umu"))
      ? "proton"
      : "wine";
  const prefixList = prefixKind === "proton" ? prefixes.proton : prefixes.wine;
  const runnerList = prefixKind === "proton" ? runners.proton : runners.wine;
  const isUmuRunner =
    draft.info.type === "umu" ||
    (draft.info.type === "legendary" && draft.info.runnerType === "umu");

  const getSettingValue = (name: string) =>
    draft.settings.find((s) => s.name === name)?.value ?? "";

  const setSettingValue = (name: string, value: string) => {
    const rest = draft.settings.filter((s) => s.name !== name);
    if (value.trim()) {
      onChange({ ...draft, settings: [...rest, { name, value }] });
    } else {
      onChange({ ...draft, settings: rest });
    }
  };

  const applyLocalIcon = async () => {
    if (!draft.name.trim()) {
      onNotify("Иконка", "Сначала введите название лаунчера");
      return;
    }
    try {
      const dataUrl = await invokeOrFallback<string>(
        "set_launcher_icon_file",
        { name: draft.name.trim(), filePath: localIconPath.trim() },
        () => "",
      );
      if (dataUrl) {
        onIconUpdated(draft.name.trim(), dataUrl);
        onNotify("Иконка установлена", `Скопирована из ${localIconPath.trim()}`);
      }
    } catch (err) {
      onNotify("Ошибка иконки", String(err));
    }
  };

  const searchSgdb = async (q: string) => {
    if (!q.trim()) return;
    setSgdbLoading(true);
    setSgdbSelectedGame(null);
    setSgdbIcons([]);
    try {
      const games = await invokeOrFallback<SgdbGame[]>("sgdb_search", { query: q.trim() }, () => []);
      setSgdbGames(games);
      if (games.length === 0) {
        onNotify("SteamGridDB", "Игры по запросу не найдены");
      }
    } catch (err) {
      onNotify("Ошибка SteamGridDB", String(err));
    } finally {
      setSgdbLoading(false);
    }
  };

  const loadSgdbIcons = async (game: SgdbGame) => {
    setSgdbSelectedGame(game);
    setSgdbLoading(true);
    try {
      const icons = await invokeOrFallback<SgdbIcon[]>(
        "sgdb_icons",
        { gameId: game.id },
        () => [],
      );
      setSgdbIcons(icons);
      if (icons.length === 0) {
        onNotify("SteamGridDB", `Для «${game.name}» иконок не найдено`);
      }
    } catch (err) {
      onNotify("Ошибка SteamGridDB", String(err));
    } finally {
      setSgdbLoading(false);
    }
  };

  const pickSgdbIcon = async (icon: SgdbIcon) => {
    if (!draft.name.trim()) {
      onNotify("Иконка", "Сначала введите название лаунчера");
      return;
    }
    setSgdbLoading(true);
    try {
      const dataUrl = await invokeOrFallback<string>(
        "set_launcher_icon_url",
        { name: draft.name.trim(), url: icon.thumb || icon.url },
        () => "",
      );
      if (dataUrl) {
        onIconUpdated(draft.name.trim(), dataUrl);
        onNotify("Иконка установлена", `Загружена с SteamGridDB для «${draft.name.trim()}»`);
        setSgdbOpen(false);
      }
    } catch (err) {
      onNotify("Ошибка загрузки иконки", String(err));
    } finally {
      setSgdbLoading(false);
    }
  };

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>
            {previousName ? `Редактирование: ${previousName}` : "Новый лаунчер"}
          </SectionTitle>
          <div className="mc-row">
            <Button kind="ghost" onClick={onCancel} disabled={busy}>
              Отмена
            </Button>
            <Button kind="accent" onClick={onSave} disabled={busy || !draft.name.trim()}>
              Сохранить
            </Button>
          </div>
        </div>

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">Название</span>
            <Input
              value={draft.name}
              placeholder="Например, Cyberpunk 2077"
              onChange={(name) => onChange({ ...draft, name })}
            />
          </div>
          <div className="mch-field-col">
            <span className="mch-field-label">Категория (для меню)</span>
            <Input
              value={draft.info.category ?? ""}
              placeholder="Game"
              onChange={(category) => onChange({ ...draft, info: { ...draft.info, category } })}
            />
          </div>
        </div>

        <SectionTitle>Иконка лаунчера</SectionTitle>
        <div className="mc-row">
          {iconSrc ? (
            <img className="mch-icon-thumb mch-icon-thumb--lg" src={iconSrc} alt="" draggable={false} />
          ) : (
            <div className="mch-icon-thumb mch-icon-thumb--lg">HUB</div>
          )}
          <Input
            value={localIconPath}
            onChange={setLocalIconPath}
            placeholder="/path/to/icon.png или .ico"
          />
          <Button onClick={applyLocalIcon} disabled={busy || !localIconPath.trim() || !draft.name.trim()}>
            Из файла
          </Button>
          <Button
            kind="accent"
            disabled={busy || !draft.name.trim()}
            onClick={() => {
              setSgdbQuery(draft.name.trim());
              setSgdbGames([]);
              setSgdbIcons([]);
              setSgdbSelectedGame(null);
              setSgdbOpen(true);
              if (draft.name.trim()) {
                searchSgdb(draft.name.trim());
              }
            }}
          >
            Найти на SteamGridDB
          </Button>
        </div>

        <SectionTitle>Тип запуска</SectionTitle>
        <Segmented
          items={TYPES}
          current={typeIdx}
          onChange={(idx) => onChange({ ...draft, info: { ...draft.info, type: TYPES[idx] } })}
        />

        {(draft.info.type === "wine" ||
          draft.info.type === "proton" ||
          draft.info.type === "umu" ||
          draft.info.type === "linux") && (
          <div className="mch-field-col">
            <span className="mch-field-label">Исполняемый файл (exec)</span>
            <Input
              value={draft.info.exec ?? ""}
              placeholder="/path/to/game.exe или /path/to/game.sh"
              onChange={(exec) => onChange({ ...draft, info: { ...draft.info, exec } })}
            />
          </div>
        )}

        {(draft.info.type === "wine" ||
          draft.info.type === "proton" ||
          draft.info.type === "umu" ||
          draft.info.type === "legendary") && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">Префикс ({prefixKind})</span>
              <Input
                value={draft.info.prefix ?? ""}
                placeholder="/path/to/prefix"
                onChange={(prefix) => onChange({ ...draft, info: { ...draft.info, prefix } })}
              />
              {prefixList.length > 0 && (
                <div className="mc-row">
                  {prefixList.slice(0, 4).map((p) => (
                    <Button
                      key={p.path}
                      onClick={() => onChange({ ...draft, info: { ...draft.info, prefix: p.path } })}
                    >
                      {p.name}
                    </Button>
                  ))}
                </div>
              )}
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">
                {isUmuRunner ? "Proton (PROTONPATH)" : `Раннер (${prefixKind})`}
              </span>
              <Input
                value={draft.info.runner ?? ""}
                placeholder={isUmuRunner ? "Proton-CachyOS Latest или /path/to/Proton" : "wine или /path/to/proton"}
                onChange={(runner) => onChange({ ...draft, info: { ...draft.info, runner } })}
              />
              {isUmuRunner && protonTools.length > 0 && (
                <div className="mc-row">
                  {protonTools.slice(0, 5).map((tool) => (
                    <Button
                      key={tool.path}
                      kind={draft.info.runner === tool.path ? "accent" : "default"}
                      onClick={() => onChange({ ...draft, info: { ...draft.info, runner: tool.path } })}
                    >
                      {tool.name}
                    </Button>
                  ))}
                </div>
              )}
              {!isUmuRunner && runnerList.length > 0 && (
                <div className="mc-row">
                  {runnerList.slice(0, 4).map((r) => (
                    <Button
                      key={r.path}
                      onClick={() => onChange({ ...draft, info: { ...draft.info, runner: r.path } })}
                    >
                      {r.name}
                    </Button>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}

        {draft.info.type === "umu" && (
          <>
            <div className="mch-grid-2">
              <div className="mch-field-col">
                <span className="mch-field-label">GAMEID (umu / protonfixes)</span>
                <Input
                  value={draft.info.gameId ?? ""}
                  placeholder="umu-default или slug игры"
                  onChange={(gameId) => onChange({ ...draft, info: { ...draft.info, gameId } })}
                />
              </div>
              <div className="mch-field-col">
                <span className="mch-field-label">STORE (опционально)</span>
                <Input
                  value={draft.info.store ?? ""}
                  placeholder="none, egs, gog, ea, battlenet, ubisoft"
                  onChange={(store) => onChange({ ...draft, info: { ...draft.info, store } })}
                />
                <div className="mc-row">
                  {UMU_STORES.map((st) => (
                    <Button
                      key={st}
                      kind={draft.info.store === st ? "accent" : "ghost"}
                      onClick={() =>
                        onChange({
                          ...draft,
                          info: { ...draft.info, store: draft.info.store === st ? undefined : st },
                        })
                      }
                    >
                      {st}
                    </Button>
                  ))}
                </div>
              </div>
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">
                Steam Runtime (только для нативных Linux-игр через umu, иначе оставить пустым)
              </span>
              <div className="mc-row">
                {UMU_RUNTIMES.map((rt) => (
                  <Button
                    key={rt || "proton"}
                    kind={(draft.info.runtime ?? "") === rt ? "accent" : "default"}
                    onClick={() =>
                      onChange({
                        ...draft,
                        info: { ...draft.info, runtime: rt || undefined },
                      })
                    }
                  >
                    {rt || "Proton (Windows)"}
                  </Button>
                ))}
              </div>
            </div>
          </>
        )}

        {(draft.info.type === "umu" ||
          draft.info.type === "linux" ||
          draft.info.type === "wine" ||
          draft.info.type === "proton") && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">Pre-launch команда (опционально)</span>
              <Input
                value={draft.info.preLaunch ?? ""}
                placeholder="Команда перед запуском"
                onChange={(preLaunch) =>
                  onChange({ ...draft, info: { ...draft.info, preLaunch: preLaunch || undefined } })
                }
              />
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">Post-launch команда (опционально)</span>
              <Input
                value={draft.info.postLaunch ?? ""}
                placeholder="Команда после завершения"
                onChange={(postLaunch) =>
                  onChange({
                    ...draft,
                    info: { ...draft.info, postLaunch: postLaunch || undefined },
                  })
                }
              />
            </div>
          </div>
        )}

        {draft.info.type === "legendary" && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">App ID (legendary)</span>
              <Input
                value={draft.info.id ?? ""}
                placeholder="AppName"
                onChange={(id) => onChange({ ...draft, info: { ...draft.info, id } })}
              />
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">Тип раннера</span>
              <Segmented
                items={["wine", "proton", "umu"]}
                current={
                  draft.info.runnerType === "proton"
                    ? 1
                    : draft.info.runnerType === "umu"
                      ? 2
                      : 0
                }
                onChange={(i) =>
                  onChange({
                    ...draft,
                    info: {
                      ...draft.info,
                      runnerType: i === 1 ? "proton" : i === 2 ? "umu" : "wine",
                    },
                  })
                }
              />
            </div>
          </div>
        )}

        {draft.info.type === "retroarch" && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">Ядро RetroArch (core)</span>
              <Input
                value={draft.info.core ?? ""}
                placeholder="/usr/lib/libretro/..._libretro.so"
                onChange={(core) => onChange({ ...draft, info: { ...draft.info, core } })}
              />
              {cores.length > 0 && (
                <div className="mc-row">
                  {cores.slice(0, 4).map((c) => (
                    <Button
                      key={c.path}
                      onClick={() => onChange({ ...draft, info: { ...draft.info, core: c.path } })}
                    >
                      {c.name}
                    </Button>
                  ))}
                </div>
              )}
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">ROM-файл</span>
              <Input
                value={draft.info.rom ?? ""}
                placeholder="/path/to/game.iso"
                onChange={(rom) => onChange({ ...draft, info: { ...draft.info, rom } })}
              />
            </div>
          </div>
        )}

        <SectionTitle>Предпросмотр команды</SectionTitle>
        <CodeBox value={preview} onCopy={onCopy} />

        <div className="mc-row mc-row--between">
          <SectionTitle>Каталог настроек ({draft.settings.length} активно)</SectionTitle>
          <Input value={filter} onChange={setFilter} placeholder="Фильтр настроек..." />
        </div>

        {catalog.map((group) => {
          const items = group.settings.filter((s) => {
            if (!isSettingAllowedFor(s, draft.info.type, draft.info.runnerType)) return false;
            const q = filter.trim().toLowerCase();
            if (!q) return true;
            return s.name.toLowerCase().includes(q) || s.text.toLowerCase().includes(q);
          });
          if (items.length === 0) return null;
          return (
            <div key={group.name} className="mch-list">
              <StatusBadge tone="accent">{group.name}</StatusBadge>
              {items.map((def) => {
                const currentVal = getSettingValue(def.name);
                const enabled = Boolean(currentVal);
                const inputBased = isSettingInputBased(def);
                return (
                  <div key={def.name} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <ToggleSwitch
                        label={def.name}
                        checked={enabled}
                        onChange={(next) => {
                          if (!next) {
                            setSettingValue(def.name, "");
                          } else {
                            setSettingValue(def.name, buildSettingValue(def));
                          }
                        }}
                      />
                      {def.text && (
                        <span className="mc-caption">
                          {parseMarkup(def.text).map((span, idx) => (
                            <span
                              key={idx}
                              className={
                                span.tone === "cyan"
                                  ? "mch-cyan"
                                  : span.tone === "green"
                                    ? "mch-green"
                                    : undefined
                              }
                            >
                              {span.text}
                            </span>
                          ))}
                        </span>
                      )}
                    </div>
                    {enabled && inputBased && (
                      <Input
                        value={extractSettingInput(def, currentVal)}
                        placeholder={def.defaultValue || "значение"}
                        onChange={(raw) =>
                          setSettingValue(def.name, buildSettingValue(def, raw))
                        }
                      />
                    )}
                  </div>
                );
              })}
            </div>
          );
        })}
      </Box>

      <Modal
        open={sgdbOpen}
        title="Поиск иконки на SteamGridDB"
        onClose={() => setSgdbOpen(false)}
      >
        <div className="mc-row">
          <Input
            value={sgdbQuery}
            onChange={setSgdbQuery}
            placeholder="Название игры..."
          />
          <Button kind="accent" onClick={() => searchSgdb(sgdbQuery)} disabled={sgdbLoading}>
            {sgdbLoading ? "Поиск..." : "Найти"}
          </Button>
        </div>

        {sgdbGames.length > 0 && (
          <div className="mch-list" style={{ maxHeight: 170, overflowY: "auto" }}>
            {sgdbGames.map((g) => (
              <div key={g.id} className="mch-list-row">
                <span className="mch-list-row__title">{g.name}</span>
                <Button
                  kind={sgdbSelectedGame?.id === g.id ? "accent" : "default"}
                  onClick={() => loadSgdbIcons(g)}
                  disabled={sgdbLoading}
                >
                  Иконки
                </Button>
              </div>
            ))}
          </div>
        )}

        {sgdbSelectedGame && (
          <>
            <span className="mc-caption">
              Иконки для «{sgdbSelectedGame.name}» (нажмите для выбора):
            </span>
            {sgdbIcons.length === 0 && !sgdbLoading ? (
              <span className="mc-caption">Иконки не найдены.</span>
            ) : (
              <div className="mch-icon-grid" style={{ maxHeight: 220, overflowY: "auto" }}>
                {sgdbIcons.map((icon) => (
                  <button
                    key={icon.id}
                    type="button"
                    data-mc-focusable=""
                    className="mch-icon-pick"
                    disabled={sgdbLoading}
                    onClick={() => pickSgdbIcon(icon)}
                  >
                    <img src={icon.thumb} alt="" draggable={false} />
                    <span>
                      {icon.width}×{icon.height}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </>
        )}

        <div className="mc-row">
          <Button kind="ghost" onClick={() => setSgdbOpen(false)}>
            Закрыть
          </Button>
        </div>
      </Modal>
    </>
  );
}
