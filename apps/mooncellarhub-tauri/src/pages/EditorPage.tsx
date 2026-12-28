import { useEffect, useMemo, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  Scrollbar,
  SectionTitle,
  Segmented,
  Select,
  StatusBadge,
  ToggleSwitch,
  type SelectOption,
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
  type UmuDatabaseEntry,
} from "../types";

const TYPES = ["wine", "proton", "umu", "legendary", "retroarch", "linux"];
const UMU_STORE_PRESETS: Array<{ value: string; label?: string; sub: string }> = [
  { value: "none", sub: "none" },
  { value: "egs", label: "Epic Games Store", sub: "egs" },
  { value: "gog", label: "GOG", sub: "gog" },
  { value: "ea", label: "EA App", sub: "ea" },
  { value: "battlenet", label: "Battle.net", sub: "battlenet" },
  { value: "ubisoft", label: "Ubisoft Connect", sub: "ubisoft" },
  { value: "amazon", label: "Amazon Games", sub: "amazon" },
  { value: "humble", label: "Humble Bundle", sub: "humble" },
  { value: "itchio", label: "itch.io", sub: "itchio" },
  { value: "zoomplatform", label: "ZOOM Platform", sub: "zoomplatform" },
];
const UMU_RUNTIMES = ["", "umu-steamrt4", "umu-sniper", "umu-soldier", "umu-scout", "umu-host"];

function normalizeRunnerValue(value: string): string {
  return value.trim().replace(/\/+$/, "").replace(/\/proton$/i, "");
}

function normalizePathValue(value: string): string {
  return value.trim().replace(/\/+$/, "");
}

function isLatestProtonTool(tool: CompatTool): boolean {
  return tool.isLatestChannel || /\blatest$/i.test(tool.name.trim());
}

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
  const { t } = useI18n();
  const [preview, setPreview] = useState("");
  const [filter, setFilter] = useState("");
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({});
  const [localIconPath, setLocalIconPath] = useState("");

  // SteamGridDB picker modal state
  const [sgdbOpen, setSgdbOpen] = useState(false);
  const [sgdbQuery, setSgdbQuery] = useState("");
  const [sgdbGames, setSgdbGames] = useState<SgdbGame[]>([]);
  const [sgdbSelectedGame, setSgdbSelectedGame] = useState<SgdbGame | null>(null);
  const [sgdbIcons, setSgdbIcons] = useState<SgdbIcon[]>([]);
  const [sgdbLoading, setSgdbLoading] = useState(false);

  const [umuDbOpen, setUmuDbOpen] = useState(false);
  const [umuDbQuery, setUmuDbQuery] = useState("");
  const [umuDbResults, setUmuDbResults] = useState<UmuDatabaseEntry[]>([]);
  const [umuDbLoading, setUmuDbLoading] = useState(false);
  const [umuDbError, setUmuDbError] = useState<string | null>(null);
  const [protonModalOpen, setProtonModalOpen] = useState(false);
  const [protonFilter, setProtonFilter] = useState("");
  const [prefixModalOpen, setPrefixModalOpen] = useState(false);
  const [prefixFilter, setPrefixFilter] = useState("");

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

  const sortedPrefixes = useMemo(() => {
    return [...prefixList].sort((a, b) => {
      const aDefault = a.name.trim().toLowerCase() === "default";
      const bDefault = b.name.trim().toLowerCase() === "default";
      if (aDefault !== bDefault) return aDefault ? -1 : 1;
      return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
    });
  }, [prefixList]);

  const normalizedPrefix = normalizePathValue(draft.info.prefix ?? "");
  const selectedPrefix = useMemo(() => {
    if (!normalizedPrefix) return null;
    const lowered = normalizedPrefix.toLowerCase();
    return (
      sortedPrefixes.find(
        (p) =>
          normalizePathValue(p.path) === normalizedPrefix ||
          p.name.trim().toLowerCase() === lowered,
      ) ?? null
    );
  }, [normalizedPrefix, sortedPrefixes]);

  const selectedPrefixLabel = selectedPrefix
    ? selectedPrefix.name
    : normalizedPrefix
      ? normalizedPrefix.split("/").filter(Boolean).pop() || normalizedPrefix
      : t("editor.prefixEmptyLabel");

  const filteredPrefixes = useMemo(() => {
    const q = prefixFilter.trim().toLowerCase();
    if (!q) return sortedPrefixes;
    return sortedPrefixes.filter(
      (p) => p.name.toLowerCase().includes(q) || p.path.toLowerCase().includes(q),
    );
  }, [prefixFilter, sortedPrefixes]);

  const sortedProtonTools = useMemo(() => {
    return [...protonTools].sort((a, b) => {
      const aLatest = isLatestProtonTool(a);
      const bLatest = isLatestProtonTool(b);
      if (aLatest !== bLatest) return aLatest ? -1 : 1;
      return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
    });
  }, [protonTools]);

  const normalizedRunner = normalizeRunnerValue(draft.info.runner ?? "");
  const selectedProtonTool = useMemo(() => {
    if (!normalizedRunner) return null;
    const lowered = normalizedRunner.toLowerCase();
    return (
      sortedProtonTools.find(
        (tool) =>
          normalizeRunnerValue(tool.path) === normalizedRunner ||
          tool.name.trim().toLowerCase() === lowered,
      ) ?? null
    );
  }, [normalizedRunner, sortedProtonTools]);

  const selectedProtonLabel = selectedProtonTool
    ? selectedProtonTool.name
    : normalizedRunner
      ? normalizedRunner.split("/").filter(Boolean).pop() || normalizedRunner
      : t("editor.protonDefaultLabel");

  const filteredProtonTools = useMemo(() => {
    const q = protonFilter.trim().toLowerCase();
    if (!q) return sortedProtonTools;
    return sortedProtonTools.filter(
      (tool) =>
        tool.name.toLowerCase().includes(q) ||
        tool.path.toLowerCase().includes(q) ||
        tool.source.toLowerCase().includes(q),
    );
  }, [protonFilter, sortedProtonTools]);

  const storeOptions = useMemo<SelectOption[]>(() => {
    const options: SelectOption[] = UMU_STORE_PRESETS.map((preset) => ({
      value: preset.value,
      label: preset.label ?? t("editor.storeNone"),
      sub: preset.sub,
    }));
    const current = draft.info.store?.trim();
    if (current && !options.some((opt) => opt.value === current)) {
      options.unshift({ value: current, label: current });
    }
    return options;
  }, [draft.info.store, t]);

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
      onNotify(t("editor.iconToastTitle"), t("editor.iconEnterNameFirst"));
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
        onNotify(t("editor.iconSetTitle"), t("editor.iconCopiedFrom", { path: localIconPath.trim() }));
      }
    } catch (err) {
      onNotify(t("editor.iconErrorTitle"), String(err));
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
        onNotify("SteamGridDB", t("editor.sgdbNoGames"));
      }
    } catch (err) {
      onNotify(t("editor.sgdbErrorTitle"), String(err));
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
        onNotify("SteamGridDB", t("editor.sgdbNoIcons", { name: game.name }));
      }
    } catch (err) {
      onNotify(t("editor.sgdbErrorTitle"), String(err));
    } finally {
      setSgdbLoading(false);
    }
  };

  const pickSgdbIcon = async (icon: SgdbIcon) => {
    if (!draft.name.trim()) {
      onNotify(t("editor.iconToastTitle"), t("editor.iconEnterNameFirst"));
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
        onNotify(
          t("editor.iconSetTitle"),
          t("editor.sgdbDownloadedFor", { name: draft.name.trim() }),
        );
        setSgdbOpen(false);
      }
    } catch (err) {
      onNotify(t("editor.iconDownloadErrorTitle"), String(err));
    } finally {
      setSgdbLoading(false);
    }
  };

  const searchUmuDb = async (query: string, forceRefresh = false) => {
    setUmuDbLoading(true);
    setUmuDbError(null);
    try {
      const list = await invokeOrFallback<UmuDatabaseEntry[]>(
        "umu_search_database",
        { query: query.trim(), forceRefresh },
        () => [],
      );
      setUmuDbResults(list);
    } catch (err) {
      setUmuDbError(String(err));
    } finally {
      setUmuDbLoading(false);
    }
  };

  const openUmuDbModal = () => {
    const initial = draft.name.trim() || draft.info.gameId?.trim() || "";
    setUmuDbQuery(initial);
    setUmuDbOpen(true);
    void searchUmuDb(initial, false);
  };

  const applyUmuEntry = (entry: UmuDatabaseEntry) => {
    const nextStore = entry.store && entry.store.trim() ? entry.store.trim() : draft.info.store;
    onChange({
      ...draft,
      info: {
        ...draft.info,
        gameId: entry.umuId,
        store: nextStore,
      },
    });
    setUmuDbOpen(false);
    onNotify(
      t("editor.umuDbModalTitle"),
      t("editor.umuDbApplied", { umuId: entry.umuId, title: entry.title || entry.umuId }),
    );
  };

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>
            {previousName ? t("editor.editTitle", { name: previousName }) : t("editor.newTitle")}
          </SectionTitle>
          <div className="mc-row">
            <Button kind="ghost" onClick={onCancel} disabled={busy}>
              {t("common.cancel")}
            </Button>
            <Button kind="accent" onClick={onSave} disabled={busy || !draft.name.trim()}>
              {t("common.save")}
            </Button>
          </div>
        </div>

        <div className="mch-grid-2">
          <div className="mch-field-col">
            <span className="mch-field-label">{t("editor.nameLabel")}</span>
            <Input
              value={draft.name}
              placeholder={t("editor.namePlaceholder")}
              onChange={(name) => onChange({ ...draft, name })}
            />
          </div>
          <div className="mch-field-col">
            <span className="mch-field-label">{t("editor.categoryLabel")}</span>
            <Input
              value={draft.info.category ?? ""}
              placeholder="Game"
              onChange={(category) => onChange({ ...draft, info: { ...draft.info, category } })}
            />
          </div>
        </div>

        <SectionTitle>{t("editor.iconSection")}</SectionTitle>
        <div className="mc-row">
          {iconSrc ? (
            <img className="mch-icon-thumb mch-icon-thumb--lg" src={iconSrc} alt="" draggable={false} />
          ) : (
            <div className="mch-icon-thumb mch-icon-thumb--lg">HUB</div>
          )}
          <Input
            value={localIconPath}
            onChange={setLocalIconPath}
            placeholder={t("editor.iconPathPlaceholder")}
          />
          <Button onClick={applyLocalIcon} disabled={busy || !localIconPath.trim() || !draft.name.trim()}>
            {t("editor.iconFromFile")}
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
            {t("editor.iconFindSgdb")}
          </Button>
        </div>

        <SectionTitle>{t("editor.launchTypeSection")}</SectionTitle>
        <Segmented
          items={TYPES}
          current={typeIdx}
          onChange={(idx) => onChange({ ...draft, info: { ...draft.info, type: TYPES[idx] } })}
        />

        {(draft.info.type === "wine" ||
          draft.info.type === "proton" ||
          draft.info.type === "umu" ||
          draft.info.type === "linux") && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">{t("editor.execLabel")}</span>
              <Input
                value={draft.info.exec ?? ""}
                placeholder={t("editor.execPlaceholder")}
                onChange={(exec) => onChange({ ...draft, info: { ...draft.info, exec } })}
              />
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">{t("editor.workingDirLabel")}</span>
              <Input
                value={draft.info.workingDir ?? ""}
                placeholder={t("editor.workingDirPlaceholder")}
                onChange={(workingDir) =>
                  onChange({
                    ...draft,
                    info: { ...draft.info, workingDir: workingDir || undefined },
                  })
                }
              />
            </div>
          </div>
        )}

        {(draft.info.type === "wine" ||
          draft.info.type === "proton" ||
          draft.info.type === "umu" ||
          draft.info.type === "legendary") && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">{t("editor.prefixLabel", { kind: prefixKind })}</span>
              <div className="mc-row">
                <div
                  className="mch-proton-selected"
                  title={draft.info.prefix?.trim() || selectedPrefixLabel}
                >
                  <span
                    className={
                      normalizedPrefix
                        ? "mch-proton-selected__name"
                        : "mch-proton-selected__name mch-proton-selected__name--muted"
                    }
                  >
                    {selectedPrefixLabel}
                  </span>
                </div>
                <Button
                  kind="accent"
                  onClick={() => {
                    setPrefixFilter("");
                    setPrefixModalOpen(true);
                  }}
                >
                  {t("editor.selectPrefixBtn")}
                </Button>
              </div>
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">
                {isUmuRunner ? "Proton" : t("editor.runnerLabel", { kind: prefixKind })}
              </span>
              {isUmuRunner ? (
                <div className="mc-row">
                  <div
                    className="mch-proton-selected"
                    title={draft.info.runner?.trim() || selectedProtonLabel}
                  >
                    <span
                      className={
                        normalizedRunner
                          ? "mch-proton-selected__name"
                          : "mch-proton-selected__name mch-proton-selected__name--muted"
                      }
                    >
                      {selectedProtonLabel}
                    </span>
                    {selectedProtonTool && isLatestProtonTool(selectedProtonTool) && (
                      <StatusBadge tone="accent">Latest</StatusBadge>
                    )}
                  </div>
                  <Button
                    kind="accent"
                    onClick={() => {
                      setProtonFilter("");
                      setProtonModalOpen(true);
                    }}
                  >
                    {t("editor.selectProtonBtn")}
                  </Button>
                </div>
              ) : (
                <>
                  <Input
                    value={draft.info.runner ?? ""}
                    placeholder={t("editor.runnerPlaceholder")}
                    onChange={(runner) => onChange({ ...draft, info: { ...draft.info, runner } })}
                  />
                  {runnerList.length > 0 && (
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
                </>
              )}
            </div>
          </div>
        )}

        {draft.info.type === "umu" && (
          <>
            <div className="mch-grid-2">
              <div className="mch-field-col">
                <span className="mch-field-label">GAMEID (umu / protonfixes)</span>
                <div className="mc-row">
                  <Input
                    value={draft.info.gameId ?? ""}
                    placeholder={t("editor.gameIdPlaceholder")}
                    onChange={(gameId) => onChange({ ...draft, info: { ...draft.info, gameId } })}
                  />
                  <Button kind="accent" onClick={openUmuDbModal} disabled={busy}>
                    {t("editor.umuFindBtn")}
                  </Button>
                </div>
              </div>
              <div className="mch-field-col">
                <span className="mch-field-label">{t("editor.storeLabel")}</span>
                <Select
                  value={draft.info.store ?? ""}
                  options={storeOptions}
                  placeholder={t("editor.storePlaceholder")}
                  searchPlaceholder={t("common.search")}
                  isWithReset
                  resetLabel={t("common.reset")}
                  emptyLabel={t("common.nothingFound")}
                  onChange={(store) =>
                    onChange({
                      ...draft,
                      info: { ...draft.info, store: store || undefined },
                    })
                  }
                />
              </div>
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">
                {t("editor.steamRuntimeLabel")}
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
              <span className="mch-field-label">{t("editor.preLaunchLabel")}</span>
              <Input
                value={draft.info.preLaunch ?? ""}
                placeholder={t("editor.preLaunchPlaceholder")}
                onChange={(preLaunch) =>
                  onChange({ ...draft, info: { ...draft.info, preLaunch: preLaunch || undefined } })
                }
              />
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">{t("editor.postLaunchLabel")}</span>
              <Input
                value={draft.info.postLaunch ?? ""}
                placeholder={t("editor.postLaunchPlaceholder")}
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
              <span className="mch-field-label">{t("editor.runnerTypeLabel")}</span>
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
              <span className="mch-field-label">{t("editor.retroCoreLabel")}</span>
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
              <span className="mch-field-label">{t("editor.romFileLabel")}</span>
              <Input
                value={draft.info.rom ?? ""}
                placeholder="/path/to/game.iso"
                onChange={(rom) => onChange({ ...draft, info: { ...draft.info, rom } })}
              />
            </div>
          </div>
        )}

        <SectionTitle>{t("editor.commandPreview")}</SectionTitle>
        <CodeBox value={preview} onCopy={onCopy} />

        <div className="mc-row mc-row--between">
          <SectionTitle>{t("editor.settingsCatalog", { count: draft.settings.length })}</SectionTitle>
          <Input value={filter} onChange={setFilter} placeholder={t("editor.settingsFilterPlaceholder")} />
        </div>

        {catalog.map((group) => {
          const q = filter.trim().toLowerCase();
          const items = group.settings.filter((s) => {
            if (!isSettingAllowedFor(s, draft.info.type, draft.info.runnerType)) return false;
            if (!q) return true;
            return s.name.toLowerCase().includes(q) || s.text.toLowerCase().includes(q);
          });
          if (items.length === 0) return null;
          const isOpen = Boolean(q) || Boolean(openGroups[group.name]);
          const activeCount = items.filter((def) => Boolean(getSettingValue(def.name))).length;
          return (
            <div key={group.name} className="mch-list">
              <button
                type="button"
                data-mc-focusable=""
                aria-expanded={isOpen}
                className={`mch-category-toggle${isOpen ? " mch-category-toggle--open" : ""}`}
                onClick={() =>
                  setOpenGroups((prev) => ({ ...prev, [group.name]: !prev[group.name] }))
                }
              >
                <span>{group.name}</span>
                <span className="mch-category-toggle__meta">
                  <span>{activeCount > 0 ? `${activeCount} / ${items.length}` : items.length}</span>
                  <span className="mch-category-toggle__chevron" aria-hidden="true">▾</span>
                </span>
              </button>
              {isOpen && items.map((def) => {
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
                        placeholder={def.defaultValue || t("common.valuePlaceholder")}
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
        title={t("editor.sgdbModalTitle")}
        size="wide"
        onClose={() => setSgdbOpen(false)}
        footer={
          <Button kind="ghost" onClick={() => setSgdbOpen(false)}>
            {t("common.close")}
          </Button>
        }
      >
        <div className="mc-row">
          <Input
            value={sgdbQuery}
            onChange={setSgdbQuery}
            placeholder={t("editor.sgdbQueryPlaceholder")}
          />
          <Button kind="accent" onClick={() => searchSgdb(sgdbQuery)} disabled={sgdbLoading}>
            {sgdbLoading ? t("editor.sgdbSearching") : t("editor.sgdbFind")}
          </Button>
        </div>

        {sgdbGames.length > 0 && (
          <Scrollbar maxHeight={170} contentClassName="mch-list">
            {sgdbGames.map((g) => (
              <div key={g.id} className="mch-list-row">
                <span className="mch-list-row__title">{g.name}</span>
                <Button
                  kind={sgdbSelectedGame?.id === g.id ? "accent" : "default"}
                  onClick={() => loadSgdbIcons(g)}
                  disabled={sgdbLoading}
                >
                  {t("editor.sgdbIconsBtn")}
                </Button>
              </div>
            ))}
          </Scrollbar>
        )}

        {sgdbSelectedGame && (
          <>
            <span className="mc-caption">
              {t("editor.sgdbIconsFor", { name: sgdbSelectedGame.name })}
            </span>
            {sgdbIcons.length === 0 && !sgdbLoading ? (
              <span className="mc-caption">{t("editor.sgdbIconsEmpty")}</span>
            ) : (
              <Scrollbar maxHeight={220} contentClassName="mch-icon-grid">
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
              </Scrollbar>
            )}
          </>
        )}
      </Modal>

      <Modal
        open={umuDbOpen}
        title={t("editor.umuDbModalTitle")}
        size="wide"
        onClose={() => setUmuDbOpen(false)}
        footer={
          <>
            <Button
              kind="ghost"
              onClick={() => void searchUmuDb(umuDbQuery, true)}
              disabled={umuDbLoading}
            >
              {umuDbLoading ? t("common.loading") : t("editor.umuDbRefresh")}
            </Button>
            <Button kind="accent" onClick={() => setUmuDbOpen(false)}>
              {t("common.close")}
            </Button>
          </>
        }
      >
        <div className="mc-row">
          <Input
            value={umuDbQuery}
            onChange={setUmuDbQuery}
            placeholder={t("editor.umuDbQueryPlaceholder")}
          />
          <Button
            kind="accent"
            onClick={() => void searchUmuDb(umuDbQuery, false)}
            disabled={umuDbLoading}
          >
            {umuDbLoading ? t("editor.sgdbSearching") : t("editor.sgdbFind")}
          </Button>
        </div>

        {umuDbLoading ? (
          <div className="mch-loading-state" role="status" aria-live="polite">
            <span className="mch-spinner" aria-hidden="true" />
            <span>{t("common.loading")}</span>
          </div>
        ) : umuDbError ? (
          <p className="mc-caption">{umuDbError}</p>
        ) : umuDbResults.length === 0 ? (
          <p className="mc-caption">{t("editor.umuDbEmpty")}</p>
        ) : (
          <div className="mch-list">
            {umuDbResults.map((entry, idx) => (
              <div
                key={`${entry.umuId}-${entry.store ?? ""}-${entry.codename ?? ""}-${idx}`}
                className="mch-list-row"
              >
                <div className="mch-list-row__main">
                  <div className="mc-row">
                    <span className="mch-list-row__title">{entry.title || entry.umuId}</span>
                    <StatusBadge tone="accent">{entry.umuId}</StatusBadge>
                    {entry.store && <StatusBadge tone="positive">{entry.store}</StatusBadge>}
                  </div>
                  {(entry.codename || entry.notes || entry.exeString) && (
                    <span className="mch-list-row__sub">
                      {[entry.codename, entry.exeString, entry.notes].filter(Boolean).join(" · ")}
                    </span>
                  )}
                </div>
                <Button kind="accent" onClick={() => applyUmuEntry(entry)}>
                  {t("editor.umuDbSelect")}
                </Button>
              </div>
            ))}
          </div>
        )}
      </Modal>

      <Modal
        open={protonModalOpen}
        title={t("editor.protonModalTitle", { count: sortedProtonTools.length })}
        size="wide"
        onClose={() => setProtonModalOpen(false)}
        footer={
          <Button kind="accent" onClick={() => setProtonModalOpen(false)}>
            {t("common.close")}
          </Button>
        }
      >
        {sortedProtonTools.length > 0 && (
          <Input
            value={protonFilter}
            onChange={setProtonFilter}
            placeholder={t("editor.protonFilterPlaceholder")}
          />
        )}

        {sortedProtonTools.length === 0 ? (
          <p className="mc-caption">{t("wine.noProtonToolsInPackages")}</p>
        ) : filteredProtonTools.length === 0 ? (
          <p className="mc-caption">{t("editor.protonNoMatches")}</p>
        ) : (
          <div className="mch-list">
            {filteredProtonTools.map((tool) => {
              const isSelected = selectedProtonTool?.path === tool.path;
              const isLatest = isLatestProtonTool(tool);
              return (
                <div key={tool.path} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{tool.name}</span>
                      {isLatest && <StatusBadge tone="accent">Latest</StatusBadge>}
                      <StatusBadge tone="neutral">{tool.source}</StatusBadge>
                    </div>
                    <span className="mch-list-row__sub">{tool.path}</span>
                  </div>
                  <Button
                    kind={isSelected ? "accent" : "default"}
                    onClick={() => {
                      onChange({ ...draft, info: { ...draft.info, runner: tool.path } });
                      setProtonModalOpen(false);
                    }}
                  >
                    {isSelected ? t("editor.protonSelected") : t("editor.umuDbSelect")}
                  </Button>
                </div>
              );
            })}
          </div>
        )}
      </Modal>

      <Modal
        open={prefixModalOpen}
        title={t("editor.prefixModalTitle", { count: sortedPrefixes.length })}
        size="wide"
        onClose={() => setPrefixModalOpen(false)}
        footer={
          <div className="mc-row">
            {normalizedPrefix && (
              <Button
                kind="ghost"
                onClick={() => {
                  onChange({ ...draft, info: { ...draft.info, prefix: undefined } });
                  setPrefixModalOpen(false);
                }}
              >
                {t("common.reset")}
              </Button>
            )}
            <Button kind="accent" onClick={() => setPrefixModalOpen(false)}>
              {t("common.close")}
            </Button>
          </div>
        }
      >
        {sortedPrefixes.length > 0 && (
          <Input
            value={prefixFilter}
            onChange={setPrefixFilter}
            placeholder={t("editor.prefixFilterPlaceholder")}
          />
        )}

        {sortedPrefixes.length === 0 ? (
          <p className="mc-caption">{t("editor.prefixNoItems")}</p>
        ) : filteredPrefixes.length === 0 ? (
          <p className="mc-caption">{t("editor.prefixNoMatches")}</p>
        ) : (
          <div className="mch-list">
            {filteredPrefixes.map((p) => {
              const isSelected = selectedPrefix?.path === p.path;
              return (
                <div key={p.path} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{p.name}</span>
                    </div>
                    <span className="mch-list-row__sub">{p.path}</span>
                  </div>
                  <Button
                    kind={isSelected ? "accent" : "default"}
                    onClick={() => {
                      onChange({ ...draft, info: { ...draft.info, prefix: p.path } });
                      setPrefixModalOpen(false);
                    }}
                  >
                    {isSelected ? t("editor.protonSelected") : t("editor.umuDbSelect")}
                  </Button>
                </div>
              );
            })}
          </div>
        )}
      </Modal>
    </>
  );
}
