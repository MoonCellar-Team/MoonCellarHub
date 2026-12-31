import { useCallback, useEffect, useMemo, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { DiscInstallerCard } from "../components/DiscInstallerCard";
import { LauncherFilesSidebar } from "../components/LauncherFilesSidebar";
import { PathPicker } from "../components/PathPicker";
import type { TvHudPrompt } from "../components/tv/TvShell";
import { TvTwoPane } from "../components/tv/TvTwoPane";
import {
  defaultEmulatorExecutable,
  emulatorExecPlaceholderArgs,
  emulatorRomPlaceholder,
  isEmulatorType,
} from "../lib/emulators";
import { MoonCellarLinkModal } from "../components/MoonCellarLinkModal";
import { SgdbModal } from "../components/SgdbModal";
import { SteamExportModal } from "../components/SteamExportModal";
import {
  applyLaunchFileToDraft,
  inferBrowseDir,
  parentDirOf,
  type LauncherEditorContext,
} from "../lib/launcherCreation";
import { useI18n, type MessageKey } from "../lib/i18n";
import { artworkSrc, invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Chip,
  ChipList,
  Input,
  LoadingState,
  Modal,
  SectionTitle,
  Segmented,
  Select,
  StatusBadge,
  SubTabs,
  ToggleSwitch,
  type SelectOption,
} from "../mooncellar-ui";
import {
  buildSettingValue,
  extractSettingInput,
  isSettingAllowedFor,
  isSettingInputBased,
  parseMarkup,
  type ArtworkKind,
  type ArtworkSyncResult,
  type ArtworkUpdateResult,
  type DiscReleaseInspection,
  type CompatTool,
  type Launcher,
  type LauncherArtwork,
  type MoonCellarGame,
  type PrefixLists,
  type RetroCore,
  type SettingGroup,
  type SteamAccount,
  type ToolsInfo,
  type UmuDatabaseEntry,
} from "../types";

const TYPES = [
  "wine",
  "proton",
  "umu",
  "legendary",
  "retroarch",
  "pcsx2",
  "dolphin",
  "eden",
  "rpcs3",
  "linux",
];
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
const SETTINGS_GROUP_LABELS: Record<string, MessageKey> = {
  "Main settings": "editor.settingsGroup.Main settings",
  "Wine Settings": "editor.settingsGroup.Wine Settings",
  "Proton Settings": "editor.settingsGroup.Proton Settings",
  "DXVK Settings": "editor.settingsGroup.DXVK Settings",
  "VKD3D Settings": "editor.settingsGroup.VKD3D Settings",
  "Nvidia GPU Settings": "editor.settingsGroup.Nvidia GPU Settings",
  "AMD GPU Settings": "editor.settingsGroup.AMD GPU Settings",
  "UMU & Proton Extras": "editor.settingsGroup.UMU & Proton Extras",
  "Native & Emulator Settings": "editor.settingsGroup.Native & Emulator Settings",
};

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
  editorContext,
  detectedEmulators = {},
  iconSrc,
  artwork,
  artworkRev,
  steamAccounts,
  catalog,
  prefixes,
  runners,
  protonTools,
  cores,
  gpu,
  tools,
  categories,
  defaultLauncherExecutables,
  busy,
  onChange,
  onSave,
  onCancel,
  onCopy,
  onArtworkUpdated,
  onNotify,
  mooncellarWebUrl,
  onOpenRetroCores,
  onReload,
  tvMode = false,
  tvActionSignal = null,
  onTvHudChange,
}: {
  draft: Launcher;
  previousName: string | null;
  editorContext?: LauncherEditorContext | null;
  detectedEmulators?: Record<string, string>;
  iconSrc?: string;
  artwork?: LauncherArtwork;
  artworkRev: number;
  steamAccounts: SteamAccount[];
  catalog: SettingGroup[];
  prefixes: PrefixLists;
  runners: PrefixLists;
  protonTools: CompatTool[];
  cores: RetroCore[];
  gpu?: string;
  tools?: ToolsInfo;
  categories: string[];
  defaultLauncherExecutables: Record<string, string>;
  busy: boolean;
  onChange: (next: Launcher) => void;
  onSave: () => void;
  onCancel: () => void;
  onCopy: (text: string) => void;
  onArtworkUpdated: (
    name: string,
    artwork: LauncherArtwork,
    iconDataUrl?: string | null,
    sgdbGameId?: number | null,
  ) => void;
  onNotify: (title: string, text: string) => void;
  mooncellarWebUrl?: string;
  onOpenRetroCores?: () => void;
  onReload?: () => Promise<void>;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const [preview, setPreview] = useState("");
  const [filter, setFilter] = useState("");
  const [activeTab, setActiveTab] = useState<"launch" | "artwork" | "mooncellar" | "options">(
    "launch",
  );
  const [creatingCategory, setCreatingCategory] = useState(false);
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({});
  const [openInputSettings, setOpenInputSettings] = useState<Record<string, boolean>>({});
  const [inputSettingDrafts, setInputSettingDrafts] = useState<Record<string, string>>({});
  const [localIconPath, setLocalIconPath] = useState("");
  const [localPosterPath, setLocalPosterPath] = useState("");
  const [localBannerPath, setLocalBannerPath] = useState("");
  const [browseDir, setBrowseDir] = useState(() =>
    inferBrowseDir(draft, editorContext?.installDir),
  );

  useEffect(() => {
    setBrowseDir(inferBrowseDir(draft, editorContext?.installDir));
    setOpenInputSettings({});
    setInputSettingDrafts({});
    // Reset browseDir when opening a new launcher draft or switching edited launcher.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editorContext, previousName]);

  // SteamGridDB, MoonCellar & Steam export modals
  const [sgdbOpen, setSgdbOpen] = useState(false);
  const [sgdbKind, setSgdbKind] = useState<ArtworkKind>("poster");
  const [steamExportOpen, setSteamExportOpen] = useState(false);
  const [mcLinkOpen, setMcLinkOpen] = useState(false);
  const [mcSyncing, setMcSyncing] = useState(false);

  const [umuDbOpen, setUmuDbOpen] = useState(false);
  const [umuDbQuery, setUmuDbQuery] = useState("");
  const [umuDbResults, setUmuDbResults] = useState<UmuDatabaseEntry[]>([]);
  const [umuDbLoading, setUmuDbLoading] = useState(false);
  const [umuDbError, setUmuDbError] = useState<string | null>(null);
  const [protonModalOpen, setProtonModalOpen] = useState(false);
  const [protonFilter, setProtonFilter] = useState("");
  const [prefixModalOpen, setPrefixModalOpen] = useState(false);
  const [prefixFilter, setPrefixFilter] = useState("");
  const [discInspection, setDiscInspection] = useState<DiscReleaseInspection | null>(null);

  useEffect(() => {
    const dir = browseDir.trim();
    if (!dir) {
      setDiscInspection(null);
      return;
    }
    let cancelled = false;
    invokeOrFallback<DiscReleaseInspection | null>(
      "disc_inspect_dir",
      { dir },
      () => null,
    ).then((res) => {
      if (!cancelled) setDiscInspection(res);
    });
    return () => {
      cancelled = true;
    };
  }, [browseDir]);

  useEffect(() => {
    invokeOrFallback<string>("preview_command", { launcher: draft }, () => "(Web preview)").then(
      setPreview,
    );
  }, [draft]);

  const isUmuRunner =
    draft.info.type === "umu" ||
    (draft.info.type === "legendary" && draft.info.runnerType === "umu");
  const prefixKind: "wine" | "proton" | "umu" = isUmuRunner
    ? "umu"
    : draft.info.type === "proton" ||
        (draft.info.type === "legendary" && draft.info.runnerType === "proton")
      ? "proton"
      : "wine";
  const prefixList =
    prefixKind === "umu"
      ? prefixes.umu
      : prefixKind === "proton"
        ? prefixes.proton
        : prefixes.wine;
  const runnerList = prefixKind === "wine" ? runners.wine : runners.proton;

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
      : previousName
        ? t("editor.prefixEmptyLabel")
        : t("editor.prefixAutoCreateLabel");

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

  const applyLocalArtwork = async (kind: ArtworkKind, rawPath: string) => {
    if (!draft.name.trim()) {
      onNotify(t("editor.iconToastTitle"), t("editor.iconEnterNameFirst"));
      return;
    }
    const filePath = rawPath.trim();
    if (!filePath) return;
    const name = draft.name.trim();
    try {
      const updated = await invokeOrFallback<ArtworkUpdateResult>(
        "set_launcher_artwork_file",
        { name, kind, filePath },
        () => ({ artwork: {} }),
      );
      onArtworkUpdated(name, updated.artwork, updated.iconDataUrl);
      onNotify(t("artwork.toastTitle"), t("editor.iconCopiedFrom", { path: filePath }));
    } catch (err) {
      onNotify(t("artwork.errorTitle"), String(err));
    }
  };

  const clearArtwork = async (kind: ArtworkKind) => {
    const name = draft.name.trim();
    if (!name) return;
    try {
      const nextArt = await invokeOrFallback<LauncherArtwork>(
        "remove_launcher_artwork",
        { name, kind },
        () => ({}),
      );
      onArtworkUpdated(name, nextArt, kind === "icon" ? "" : undefined);
    } catch (err) {
      onNotify(t("artwork.errorTitle"), String(err));
    }
  };

  const openSgdbPicker = (kind: ArtworkKind) => {
    setSgdbKind(kind);
    setSgdbOpen(true);
  };

  const syncMooncellarArtwork = async (
    gameInput: string,
    targetLauncherName?: string,
    existingSgdbId?: number,
    overwrite = true,
  ) => {
    const name = (targetLauncherName ?? draft.name).trim();
    if (!name) {
      onNotify(t("editor.iconToastTitle"), t("editor.iconEnterNameFirst"));
      return;
    }
    setMcSyncing(true);
    try {
      const res = await invokeOrFallback<ArtworkSyncResult>(
        "mooncellar_sync_artwork",
        {
          launcherName: name,
          gameInput,
          existingSgdbId: existingSgdbId ?? draft.info.sgdbId ?? null,
          overwrite,
          fallbackSgdb: true,
        },
        () => ({ fromMooncellar: [], fromSgdb: [] }),
      );
      if (res.artwork) {
        onArtworkUpdated(name, res.artwork, res.iconDataUrl, res.sgdbId ?? null);
      } else if (res.sgdbId && res.sgdbId !== draft.info.sgdbId) {
        onChange({ ...draft, info: { ...draft.info, sgdbId: res.sgdbId } });
      }
      if (res.fromMooncellar.length > 0 || res.fromSgdb.length > 0) {
        onNotify(
          "MoonCellar",
          t("mc.syncArtworkDone", {
            mc: res.fromMooncellar.length,
            sgdb: res.fromSgdb.length,
          }),
        );
      } else {
        onNotify("MoonCellar", t("mc.syncArtworkEmpty"));
      }
      if (!res.artwork && onReload) {
        await onReload();
      }
    } catch (err) {
      onNotify(t("artwork.errorTitle"), String(err));
    } finally {
      setMcSyncing(false);
    }
  };

  const handleLinkMooncellarGame = (game: MoonCellarGame, autoSyncArtwork: boolean) => {
    const nextName = draft.name.trim() ? draft.name : game.name;
    onChange({
      ...draft,
      name: nextName,
      info: {
        ...draft.info,
        mooncellarId: game.id,
        mooncellarSlug: game.slug,
        mooncellarName: game.name,
      },
    });
    if (autoSyncArtwork) {
      void syncMooncellarArtwork(game.slug, nextName, draft.info.sgdbId, true);
    }
  };

  const resolvedIconSrc = iconSrc || artworkSrc(artwork?.icon, artworkRev);
  const resolvedPosterSrc = artworkSrc(artwork?.poster, artworkRev);
  const resolvedBannerSrc = artworkSrc(artwork?.banner, artworkRev);
  const headerCoverSrc = resolvedPosterSrc || editorContext?.cover || "";

  const selectedLaunchFile = isEmulatorType(draft.info.type)
    ? draft.info.rom ?? ""
    : draft.info.exec ?? "";

  const handleSelectSidebarFile = useCallback(
    (filePath: string) => {
      const next = applyLaunchFileToDraft(draft, filePath, {
        browseDir,
        hint: editorContext?.hint,
        detectedEmulators,
        defaultLauncherExecutables,
        preserveWindowsType: Boolean(previousName),
      });
      onChange(next);
    },
    [
      browseDir,
      defaultLauncherExecutables,
      detectedEmulators,
      draft,
      editorContext?.hint,
      onChange,
      previousName,
    ],
  );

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

  const categoryOptions = useMemo(() => {
    const set = new Set<string>(["Game"]);
    for (const c of categories) {
      const trimmed = c.trim();
      if (trimmed) set.add(trimmed);
    }
    const current = (draft.info.category ?? "").trim();
    if (current) set.add(current);
    return Array.from(set)
      .sort((a, b) => a.localeCompare(b))
      .map((cat) => ({ value: cat, label: cat }));
  }, [categories, draft.info.category]);

  const editorTabs = [
    { key: "launch", label: t("editor.tabLaunch") },
    { key: "artwork", label: t("editor.tabArtwork") },
    { key: "mooncellar", label: t("editor.tabMoonCellar") },
    {
      key: "options",
      label:
        draft.settings.length > 0
          ? `${t("editor.tabOptions")} (${draft.settings.length})`
          : t("editor.tabOptions"),
    },
  ] as const;

  useEffect(() => {
    if (!tvMode || !tvActionSignal) return;
    const keys = editorTabs.map((item) => item.key);
    const curIdx = Math.max(0, keys.indexOf(activeTab));
    if (tvActionSignal.type === "prev_subtab") {
      setActiveTab(keys[(curIdx - 1 + keys.length) % keys.length]);
    } else if (tvActionSignal.type === "next_subtab") {
      setActiveTab(keys[(curIdx + 1) % keys.length]);
    } else if (tvActionSignal.type === "action_x" && !busy && draft.name.trim()) {
      onSave();
    } else if (tvActionSignal.type === "back" && !busy) {
      onCancel();
    }
  }, [tvActionSignal]);

  useEffect(() => {
    if (!tvMode || !onTvHudChange) return;
    onTvHudChange([
      { key: "A", label: t("tv.hudSelect") },
      { key: "X", label: t("common.save") },
      { key: "B", label: t("common.cancel") },
      { key: "VIEW", label: t("tv.hudQuickMenu") },
    ]);
  }, [tvMode, onTvHudChange, t]);

  const editorBody = (
    <>
      {!tvMode && (
        <Box>
          <div className="mc-row mc-row--between">
            <div className="mch-editor-header-lead">
              {headerCoverSrc && (
                <img
                  src={headerCoverSrc}
                  alt={draft.name || ""}
                  className="mch-editor-header-cover"
                  loading="lazy"
                  decoding="async"
                />
              )}
              <SectionTitle>
                {previousName ? t("editor.editTitle", { name: previousName }) : t("editor.newTitle")}
              </SectionTitle>
            </div>
            <div className="mc-row">
              <Button kind="ghost" onClick={onCancel} disabled={busy}>
                {t("common.cancel")}
              </Button>
              <Button kind="accent" onClick={onSave} disabled={busy || !draft.name.trim()}>
                {t("common.save")}
              </Button>
            </div>
          </div>

          <SubTabs
            items={editorTabs.map((item) => item.label)}
            current={editorTabs.findIndex((item) => item.key === activeTab)}
            onChange={(idx) => {
              const next = editorTabs[idx];
              if (next) setActiveTab(next.key);
            }}
            ariaLabel={
              previousName ? t("editor.editTitle", { name: previousName }) : t("editor.newTitle")
            }
          />
        </Box>
      )}

      {activeTab === "artwork" && (
        <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>{t("artwork.sectionTitle")}</SectionTitle>
          <div className="mc-row">
            <Button
              kind="accent"
              disabled={busy || !draft.name.trim()}
              onClick={() => openSgdbPicker("poster")}
            >
              {t("artwork.openSgdb")}
            </Button>
            {previousName && draft.name.trim() === previousName && (
              <Button
                disabled={busy || !draft.name.trim()}
                onClick={() => setSteamExportOpen(true)}
              >
                {t("steamExport.openBtn")}
              </Button>
            )}
          </div>
        </div>

        <div className="mch-artwork-grid">
          <div className="mch-artwork-card">
            <div className="mch-artwork-card__head">
              <span className="mch-field-label">{t("artwork.icon")}</span>
              <div className="mc-row">
                <Button
                  disabled={busy || !draft.name.trim()}
                  onClick={() => openSgdbPicker("icon")}
                >
                  SteamGridDB
                </Button>
                {resolvedIconSrc && (
                  <Button kind="ghost" disabled={busy} onClick={() => void clearArtwork("icon")}>
                    {t("artwork.clear")}
                  </Button>
                )}
              </div>
            </div>
            <div className="mch-artwork-card__stage">
              <div className="mch-artwork-preview mch-artwork-preview--icon">
                {resolvedIconSrc ? (
                  <img src={resolvedIconSrc} alt="" draggable={false} loading="lazy" decoding="async" />
                ) : (
                  <span>HUB</span>
                )}
              </div>
            </div>
            <div className="mc-row mch-artwork-card__footer">
              <PathPicker
                mode="file"
                compact
                value={localIconPath}
                onChange={setLocalIconPath}
                placeholder={t("editor.iconPathPlaceholder")}
              />
              <Button
                onClick={() => void applyLocalArtwork("icon", localIconPath)}
                disabled={busy || !localIconPath.trim() || !draft.name.trim()}
              >
                {t("editor.iconFromFile")}
              </Button>
            </div>
          </div>

          <div className="mch-artwork-card">
            <div className="mch-artwork-card__head">
              <span className="mch-field-label">{t("artwork.poster")}</span>
              <div className="mc-row">
                <Button
                  disabled={busy || !draft.name.trim()}
                  onClick={() => openSgdbPicker("poster")}
                >
                  SteamGridDB
                </Button>
                {resolvedPosterSrc && (
                  <Button kind="ghost" disabled={busy} onClick={() => void clearArtwork("poster")}>
                    {t("artwork.clear")}
                  </Button>
                )}
              </div>
            </div>
            <div className="mch-artwork-card__stage">
              <div className="mch-artwork-preview mch-artwork-preview--poster">
                {resolvedPosterSrc ? (
                  <img src={resolvedPosterSrc} alt="" draggable={false} loading="lazy" decoding="async" />
                ) : (
                  <span>600×900</span>
                )}
              </div>
            </div>
            <div className="mc-row mch-artwork-card__footer">
              <PathPicker
                mode="file"
                compact
                value={localPosterPath}
                onChange={setLocalPosterPath}
                placeholder={t("artwork.posterPathPlaceholder")}
              />
              <Button
                onClick={() => void applyLocalArtwork("poster", localPosterPath)}
                disabled={busy || !localPosterPath.trim() || !draft.name.trim()}
              >
                {t("editor.iconFromFile")}
              </Button>
            </div>
          </div>

          <div className="mch-artwork-card">
            <div className="mch-artwork-card__head">
              <span className="mch-field-label">{t("artwork.banner")}</span>
              <div className="mc-row">
                <Button
                  disabled={busy || !draft.name.trim()}
                  onClick={() => openSgdbPicker("banner")}
                >
                  SteamGridDB
                </Button>
                {resolvedBannerSrc && (
                  <Button kind="ghost" disabled={busy} onClick={() => void clearArtwork("banner")}>
                    {t("artwork.clear")}
                  </Button>
                )}
              </div>
            </div>
            <div className="mch-artwork-card__stage">
              <div className="mch-artwork-preview mch-artwork-preview--banner">
                {resolvedBannerSrc ? (
                  <img src={resolvedBannerSrc} alt="" draggable={false} loading="lazy" decoding="async" />
                ) : (
                  <span>920×430</span>
                )}
              </div>
            </div>
            <div className="mc-row mch-artwork-card__footer">
              <PathPicker
                mode="file"
                compact
                value={localBannerPath}
                onChange={setLocalBannerPath}
                placeholder={t("artwork.bannerPathPlaceholder")}
              />
              <Button
                onClick={() => void applyLocalArtwork("banner", localBannerPath)}
                disabled={busy || !localBannerPath.trim() || !draft.name.trim()}
              >
                {t("editor.iconFromFile")}
              </Button>
            </div>
          </div>
        </div>
        </Box>
      )}

      {activeTab === "mooncellar" && (
        <Box>
        <SectionTitle>{t("mc.linkSection")}</SectionTitle>
        <div className="mch-list-row">
          <div className="mch-list-row__main">
            {draft.info.mooncellarSlug || draft.info.mooncellarId ? (
              <>
                <span className="mch-list-row__title">
                  {draft.info.mooncellarName || draft.info.mooncellarSlug || draft.info.mooncellarId}
                </span>
                <span className="mch-list-row__sub">
                  {draft.info.mooncellarSlug ?? ""}
                  {draft.info.mooncellarSlug && draft.info.mooncellarId ? " · " : ""}
                  {draft.info.mooncellarId ?? ""}
                </span>
              </>
            ) : (
              <span className="mch-list-row__sub">{t("mc.notLinked")}</span>
            )}
          </div>
          <div className="mc-row">
            <Button kind="accent" disabled={busy} onClick={() => setMcLinkOpen(true)}>
              {draft.info.mooncellarSlug || draft.info.mooncellarId
                ? t("mc.changeLink")
                : t("mc.linkButton")}
            </Button>
            {(draft.info.mooncellarSlug || draft.info.mooncellarId) && (
              <>
                <Button
                  kind="ghost"
                  disabled={busy || mcSyncing || !draft.name.trim()}
                  onClick={() =>
                    void syncMooncellarArtwork(
                      draft.info.mooncellarSlug || draft.info.mooncellarId || "",
                    )
                  }
                >
                  {mcSyncing ? t("shell.busy") : t("mc.syncArtwork")}
                </Button>
                {draft.info.mooncellarSlug && (
                  <Button
                    kind="ghost"
                    onClick={() => {
                      const base = (mooncellarWebUrl || "https://mooncellar.space").replace(
                        /\/+$/,
                        "",
                      );
                      const url = `${base}/games/${draft.info.mooncellarSlug}`;
                      void invokeOrFallback("open_external_url", { url }, () => {
                        window.open(url, "_blank", "noopener,noreferrer");
                      });
                    }}
                  >
                    {t("mc.openOnSite")}
                  </Button>
                )}
                <Button
                  kind="ghost"
                  disabled={busy}
                  onClick={() =>
                    onChange({
                      ...draft,
                      info: {
                        ...draft.info,
                        mooncellarId: undefined,
                        mooncellarSlug: undefined,
                        mooncellarName: undefined,
                      },
                    })
                  }
                >
                  {t("mc.unlink")}
                </Button>
              </>
            )}
          </div>
        </div>
        <ToggleSwitch
          label={t("mc.privateModeLabel")}
          checked={Boolean(draft.info.mooncellarPrivate)}
          onChange={(mooncellarPrivate) =>
            onChange({
              ...draft,
              info: { ...draft.info, mooncellarPrivate },
            })
          }
        />
        </Box>
      )}

      {activeTab === "launch" && (
        <div className="mch-editor-launch-layout">
          <LauncherFilesSidebar
            dir={browseDir}
            selectedPath={selectedLaunchFile}
            autoSelectFirst={Boolean(editorContext?.autoSelectFirst)}
            onChangeDir={setBrowseDir}
            onSelectFile={handleSelectSidebarFile}
            onNotify={onNotify}
          />

          <div className="mch-editor-launch-main">
            {discInspection &&
              discInspection.discImages.length > 0 &&
              (draft.info.type === "umu" ||
                draft.info.type === "proton" ||
                draft.info.type === "wine" ||
                discInspection.crackDirs.length > 0 ||
                discInspection.discImages.some(
                  (img) => img.ext === "mdf" || img.ext === "nrg",
                )) && (
                <DiscInstallerCard
                  inspection={discInspection}
                  launcherKind={prefixKind}
                  prefix={draft.info.prefix ?? ""}
                  runner={draft.info.runner ?? ""}
                  gameName={draft.name}
                  selectedExec={draft.info.exec ?? ""}
                  onPrefixResolved={(prefixPath) =>
                    onChange({
                      ...draft,
                      info: { ...draft.info, prefix: prefixPath },
                    })
                  }
                  onSelectInstalledExec={(exePath) =>
                    onChange({
                      ...draft,
                      info: {
                        ...draft.info,
                        exec: exePath,
                        workingDir: parentDirOf(exePath) || draft.info.workingDir,
                      },
                    })
                  }
                  onNotify={onNotify}
                />
              )}
            <Box>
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
                  {creatingCategory ? (
                    <div className="mch-inline-field-row">
                      <Input
                        value={draft.info.category ?? ""}
                        placeholder={t("editor.categoryNewPlaceholder")}
                        onChange={(category) =>
                          onChange({ ...draft, info: { ...draft.info, category } })
                        }
                        onKeyDown={(e) => {
                          if (e.key === "Enter") setCreatingCategory(false);
                        }}
                      />
                      <Button kind="ghost" onClick={() => setCreatingCategory(false)}>
                        {t("editor.categoryExisting")}
                      </Button>
                    </div>
                  ) : (
                    <div className="mch-inline-field-row">
                      <Select
                        value={(draft.info.category ?? "").trim()}
                        options={categoryOptions}
                        placeholder="Game"
                        searchPlaceholder={t("common.search")}
                        resetLabel={t("common.reset")}
                        emptyLabel={t("common.nothingFound")}
                        onChange={(category) =>
                          onChange({ ...draft, info: { ...draft.info, category } })
                        }
                      />
                      <Button kind="ghost" onClick={() => setCreatingCategory(true)}>
                        {t("editor.categoryNew")}
                      </Button>
                    </div>
                  )}
                </div>
              </div>
            </Box>

            <Box>
        <SectionTitle>{t("editor.launchTypeSection")}</SectionTitle>
        <Select
          value={draft.info.type}
          options={TYPES.map((item) => ({ value: item, label: item }))}
          placeholder={t("editor.launchTypeSection")}
          searchPlaceholder={t("common.search")}
          resetLabel={t("common.reset")}
          emptyLabel={t("common.nothingFound")}
          onChange={(val) => {
            const nextType = TYPES.find((item) => item === val);
            if (!nextType) return;
            const prevType = draft.info.type;
            const nextInfo = { ...draft.info, type: nextType };
            if (isEmulatorType(nextType)) {
              const curExec = (draft.info.executable ?? "").trim();
              const prevDefault = defaultEmulatorExecutable(
                prevType,
                detectedEmulators,
                defaultLauncherExecutables,
              ).trim();
              if (!curExec || (prevDefault && curExec === prevDefault)) {
                const nextDefault = defaultEmulatorExecutable(
                  nextType,
                  detectedEmulators,
                  defaultLauncherExecutables,
                ).trim();
                nextInfo.executable = nextDefault || undefined;
              }
            } else if (nextType === "wine" || nextType === "proton" || nextType === "umu") {
              const curRunner = (draft.info.runner ?? "").trim();
              const prevDefault = (defaultLauncherExecutables[prevType] ?? "").trim();
              if (!curRunner || (prevDefault && curRunner === prevDefault)) {
                const nextDefault = (defaultLauncherExecutables[nextType] ?? "").trim();
                nextInfo.runner = nextDefault || undefined;
              }
            }
            onChange({ ...draft, info: nextInfo });
          }}
        />

        {(draft.info.type === "wine" ||
          draft.info.type === "proton" ||
          draft.info.type === "umu" ||
          draft.info.type === "linux") && (
          <div className="mch-grid-2">
            <div className="mch-field-col">
              <span className="mch-field-label">{t("editor.execLabel")}</span>
              <PathPicker
                mode="file"
                value={draft.info.exec ?? ""}
                placeholder={
                  draft.info.type === "linux"
                    ? t("editor.execPlaceholderLinux")
                    : t("editor.execPlaceholderWindows")
                }
                title={t("editor.execLabel")}
                onChange={(exec) => onChange({ ...draft, info: { ...draft.info, exec } })}
              />
            </div>
            <div className="mch-field-col">
              <span className="mch-field-label">{t("editor.workingDirLabel")}</span>
              <PathPicker
                mode="dir"
                value={draft.info.workingDir ?? ""}
                placeholder={t("editor.workingDirPlaceholder")}
                title={t("editor.workingDirLabel")}
                onChange={(workingDir) => {
                  if (workingDir.trim() && (!browseDir.trim() || browseDir === draft.info.workingDir)) {
                    setBrowseDir(workingDir);
                  }
                  onChange({
                    ...draft,
                    info: { ...draft.info, workingDir: workingDir || undefined },
                  });
                }}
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
                    placeholder={
                      prefixKind === "wine"
                        ? t("editor.runnerPlaceholderWine")
                        : t("editor.runnerPlaceholderProton")
                    }
                    onChange={(runner) => onChange({ ...draft, info: { ...draft.info, runner } })}
                  />
                  {runnerList.length > 0 && (
                    <ChipList>
                      {runnerList.slice(0, 4).map((r) => {
                        const isActive = (draft.info.runner ?? "").trim() === r.path.trim();
                        return (
                          <Chip
                            key={r.path}
                            active={isActive}
                            check
                            title={r.path}
                            onClick={() => onChange({ ...draft, info: { ...draft.info, runner: r.path } })}
                          >
                            {r.name}
                          </Chip>
                        );
                      })}
                    </ChipList>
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
          draft.info.type === "proton" ||
          draft.info.type === "legendary" ||
          isEmulatorType(draft.info.type)) && (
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

        {isEmulatorType(draft.info.type) && (
          <>
            <div className="mch-grid-2">
              <div className="mch-field-col">
                <span className="mch-field-label">{t("mc.emulatorExecLabel")}</span>
                <PathPicker
                  mode="file"
                  value={draft.info.executable ?? ""}
                  placeholder={
                    defaultLauncherExecutables[draft.info.type] ||
                    t(
                      "mc.emulatorExecPlaceholder",
                      emulatorExecPlaceholderArgs(draft.info.type),
                    )
                  }
                  title={t("mc.emulatorExecLabel")}
                  onChange={(executable) =>
                    onChange({ ...draft, info: { ...draft.info, executable } })
                  }
                />
              </div>
              <div className="mch-field-col">
                <span className="mch-field-label">{t("editor.romFileLabel")}</span>
                <PathPicker
                  mode="file"
                  value={draft.info.rom ?? ""}
                  placeholder={emulatorRomPlaceholder(draft.info.type)}
                  title={t("editor.romFileLabel")}
                  onChange={(rom) => onChange({ ...draft, info: { ...draft.info, rom } })}
                />
              </div>
            </div>
            {draft.info.type === "retroarch" && (
              <div className="mch-field-col">
                <div className="mc-row mc-row--between">
                  <span className="mch-field-label">
                    {t("editor.retroCoreLabel")}
                    {cores.length > 0 ? ` (${cores.length})` : ""}
                  </span>
                  {onOpenRetroCores && (
                    <Button kind="ghost" onClick={onOpenRetroCores}>
                      {t("editor.retroCoreDownloadBtn")}
                    </Button>
                  )}
                </div>
                {cores.length > 0 && (
                  <Select
                    value={
                      cores.some((c) => c.path === (draft.info.core ?? "").trim())
                        ? (draft.info.core ?? "").trim()
                        : ""
                    }
                    options={cores.map((c) => ({
                      value: c.path,
                      label: c.name,
                      sub: c.path,
                    }))}
                    placeholder={t("common.selectPlaceholder")}
                    searchPlaceholder={t("common.search")}
                    resetLabel={t("common.reset")}
                    emptyLabel={t("common.nothingFound")}
                    onChange={(core) => onChange({ ...draft, info: { ...draft.info, core } })}
                  />
                )}
                <Input
                  value={draft.info.core ?? ""}
                  placeholder="/usr/lib/libretro/..._libretro.so"
                  onChange={(core) => onChange({ ...draft, info: { ...draft.info, core } })}
                />
              </div>
            )}
          </>
        )}

        <SectionTitle>{t("editor.commandPreview")}</SectionTitle>
        <CodeBox value={preview} onCopy={onCopy} />
            </Box>
          </div>
        </div>
      )}

      {activeTab === "options" && (
        <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>{t("editor.settingsCatalog", { count: draft.settings.length })}</SectionTitle>
          <Input value={filter} onChange={setFilter} placeholder={t("editor.settingsFilterPlaceholder")} />
        </div>
        {draft.info.type === "umu" && Boolean(draft.info.runtime?.trim()) && (
          <p className="mc-caption">{t("editor.umuNativeOptionsHint")}</p>
        )}
        {isEmulatorType(draft.info.type) &&
          (() => {
            const effExec = (
              draft.info.executable?.trim() ||
              defaultLauncherExecutables[draft.info.type] ||
              ""
            ).trim();
            return (
              effExec.startsWith("flatpak ") || effExec.includes("/flatpak/exports/bin/")
            );
          })() && <p className="mc-caption">{t("editor.flatpakEnvHint")}</p>}

        {catalog.map((group) => {
          const q = filter.trim().toLowerCase();
          const effectiveRunner =
            draft.info.runner?.trim() ||
            (draft.info.type === "umu" || draft.info.runnerType === "umu"
              ? defaultLauncherExecutables["umu"]
              : undefined);
          const settingCtx = {
            launcherType: draft.info.type,
            runnerType: draft.info.runnerType,
            runtime: draft.info.runtime,
            runner: effectiveRunner,
            gpu,
            tools,
          };
          const items = group.settings.filter((s) => {
            if (!isSettingAllowedFor(s, settingCtx)) return false;
            if (!q) return true;
            return s.name.toLowerCase().includes(q) || s.text.toLowerCase().includes(q);
          });
          if (items.length === 0) return null;
          const isOpen = Boolean(q) || Boolean(openGroups[group.name]);
          const activeCount = items.filter((def) => Boolean(getSettingValue(def.name))).length;
          const groupLabelKey = SETTINGS_GROUP_LABELS[group.name];
          const displayGroupName = groupLabelKey ? t(groupLabelKey) : group.name;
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
                <span>{displayGroupName}</span>
                <span className="mch-category-toggle__meta">
                  <span>{activeCount > 0 ? `${activeCount} / ${items.length}` : items.length}</span>
                  <span className="mch-category-toggle__chevron" aria-hidden="true">▾</span>
                </span>
              </button>
              {isOpen && items.map((def) => {
                const currentVal = getSettingValue(def.name);
                const inputBased = isSettingInputBased(def);
                const enabled =
                  Boolean(currentVal) || (inputBased && Boolean(openInputSettings[def.name]));
                const inputValue =
                  def.name in inputSettingDrafts
                    ? inputSettingDrafts[def.name]
                    : extractSettingInput(def, currentVal);
                return (
                  <div key={def.name} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <ToggleSwitch
                        label={def.name}
                        checked={enabled}
                        onChange={(next) => {
                          if (!next) {
                            if (inputBased) {
                              setOpenInputSettings((prev) => {
                                const copy = { ...prev };
                                delete copy[def.name];
                                return copy;
                              });
                              setInputSettingDrafts((prev) => {
                                const copy = { ...prev };
                                delete copy[def.name];
                                return copy;
                              });
                            }
                            setSettingValue(def.name, "");
                          } else if (inputBased) {
                            const initial = (def.defaultValue ?? "").trim();
                            setOpenInputSettings((prev) => ({ ...prev, [def.name]: true }));
                            setInputSettingDrafts((prev) => ({ ...prev, [def.name]: initial }));
                            if (initial) {
                              setSettingValue(def.name, buildSettingValue(def, initial));
                            }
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
                        value={inputValue}
                        placeholder={def.defaultValue || t("common.valuePlaceholder")}
                        onChange={(raw) => {
                          setOpenInputSettings((prev) => ({ ...prev, [def.name]: true }));
                          setInputSettingDrafts((prev) => ({ ...prev, [def.name]: raw }));
                          setSettingValue(def.name, buildSettingValue(def, raw));
                        }}
                      />
                    )}
                  </div>
                );
              })}
            </div>
          );
        })}

        <SectionTitle>{t("editor.commandPreview")}</SectionTitle>
        <CodeBox value={preview} onCopy={onCopy} />
      </Box>
      )}

      <MoonCellarLinkModal
        open={mcLinkOpen}
        initialQuery={draft.info.mooncellarName || draft.name}
        onClose={() => setMcLinkOpen(false)}
        onSelect={handleLinkMooncellarGame}
        onNotify={onNotify}
      />

      <SgdbModal
        open={sgdbOpen}
        launcherName={draft.name}
        initialKind={sgdbKind}
        initialGameId={draft.info.sgdbId}
        onClose={() => setSgdbOpen(false)}
        onArtworkUpdated={onArtworkUpdated}
        onGameSelected={(sgdbId) =>
          onChange({ ...draft, info: { ...draft.info, sgdbId } })
        }
        onNotify={onNotify}
      />

      <SteamExportModal
        open={steamExportOpen}
        launcher={draft.name.trim() ? draft : null}
        artwork={artwork}
        artworkRev={artworkRev}
        steamAccounts={steamAccounts}
        onClose={() => setSteamExportOpen(false)}
        onArtworkUpdated={onArtworkUpdated}
        onNotify={onNotify}
      />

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
          <LoadingState label={t("common.loading")} />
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

  if (tvMode) {
    const title = previousName
      ? t("editor.editTitle", { name: previousName })
      : t("editor.newTitle");
    return (
      <TvTwoPane
        title={title}
        subtitle={(draft.info.type || "native").toUpperCase()}
        items={editorTabs.map((item) => ({
          id: item.key,
          label: item.label,
        }))}
        activeId={activeTab}
        onSelect={(id) => setActiveTab(id as "launch" | "artwork" | "mooncellar" | "options")}
        headerActions={
          <>
            <div className="mch-tv-banner__lead">
              {headerCoverSrc && (
                <img
                  src={headerCoverSrc}
                  alt={draft.name || ""}
                  className="mch-tv-banner__cover"
                  loading="lazy"
                  decoding="async"
                />
              )}
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <span className="mch-tv-banner__title">{draft.name || title}</span>
                <span className="mch-tv-chip">
                  {(draft.info.type || "native").toUpperCase()}
                </span>
              </div>
            </div>
            <div className="mch-tv-banner__actions">
              <button
                type="button"
                className="mch-tv-cta mch-tv-cta--secondary mch-tv-focusable"
                data-mc-focusable=""
                onClick={onCancel}
                disabled={busy}
              >
                <span className="mch-gp-btn mch-gp-b">B</span>
                <span>{t("common.cancel")}</span>
              </button>
              <button
                type="button"
                className="mch-tv-cta mch-tv-cta--play mch-tv-focusable"
                data-mc-focusable=""
                onClick={onSave}
                disabled={busy || !draft.name.trim()}
              >
                <span className="mch-gp-btn mch-gp-x">X</span>
                <span>{t("common.save")}</span>
              </button>
            </div>
          </>
        }
      >
        {editorBody}
      </TvTwoPane>
    );
  }

  return editorBody;
}
