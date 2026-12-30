import {
  defaultEmulatorExecutable,
  inferLauncherType,
  isEmulatorType,
} from "./emulators";
import type { DownloadTask, Launcher, LegendGame, MoonCellarGame } from "../types";

export interface LauncherEditorContext {
  /** Initial game directory to scan in the file sidebar. */
  installDir?: string;
  /** Extra hint string for inferLauncherType (game name, platforms, release title). */
  hint?: string;
  /** Optional cover image URL (e.g. from MoonCellar or Downloads). */
  cover?: string | null;
  /** Whether to auto-select the first launchable file when scanning installDir on open. */
  autoSelectFirst?: boolean;
  /** Whether saving a new launcher should automatically sync MoonCellar artwork. */
  autoSyncArtwork?: boolean;
}

export interface LauncherCreationInput {
  name?: string;
  type?: string;
  installDir?: string;
  initialExec?: string;
  legendaryId?: string;
  steamAppId?: string;
  category?: string;
  hint?: string;
  cover?: string | null;
  mooncellar?: {
    id?: string;
    slug?: string;
    name?: string;
    private?: boolean;
  };
  autoSyncArtwork?: boolean;
}

export interface BuildLauncherDraftOptions {
  defaultLauncherExecutables: Record<string, string>;
  detectedEmulators?: Record<string, string>;
  hasUmuRun?: boolean;
}

export function parentDirOf(filePath?: string | null): string {
  const trimmed = (filePath ?? "").trim().replace(/[\\/]+$/, "");
  if (!trimmed) return "";
  const idx = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  if (idx <= 0) return "";
  return trimmed.slice(0, idx);
}

export function inferBrowseDir(draft: Launcher, contextDir?: string): string {
  const explicit = contextDir?.trim();
  if (explicit) return explicit;
  const workingDir = draft.info.workingDir?.trim();
  if (workingDir) return workingDir;
  const fileTarget = isEmulatorType(draft.info.type) ? draft.info.rom : draft.info.exec;
  return parentDirOf(fileTarget);
}

function defaultRunnerFor(
  type: string,
  defaultLauncherExecutables: Record<string, string>,
): string | undefined {
  if (type === "wine" || type === "proton" || type === "umu") {
    return defaultLauncherExecutables[type]?.trim() || undefined;
  }
  return undefined;
}

export function applyLaunchFileToDraft(
  draft: Launcher,
  filePath: string,
  options: {
    browseDir?: string;
    hint?: string;
    detectedEmulators: Record<string, string>;
    defaultLauncherExecutables: Record<string, string>;
    preserveWindowsType?: boolean;
  },
): Launcher {
  const prevType = draft.info.type;
  const hintText = [options.hint, draft.name, options.browseDir].filter(Boolean).join(" ");
  let inferred = inferLauncherType(filePath, hintText);
  if (
    inferred === "umu" &&
    (prevType === "proton" ||
      (prevType === "wine" &&
        (options.preserveWindowsType ||
          Boolean(draft.info.prefix?.trim()) ||
          Boolean(draft.info.runner?.trim()))))
  ) {
    inferred = prevType;
  }
  const emu = isEmulatorType(inferred);

  const nextInfo = { ...draft.info, type: inferred };

  if (emu) {
    nextInfo.rom = filePath;
    nextInfo.exec = undefined;
    nextInfo.workingDir = undefined;
    const curExec = (draft.info.executable ?? "").trim();
    const prevDefault = defaultEmulatorExecutable(
      prevType,
      options.detectedEmulators,
      options.defaultLauncherExecutables,
    ).trim();
    if (!curExec || !isEmulatorType(prevType) || (prevDefault && curExec === prevDefault)) {
      const nextDefault = defaultEmulatorExecutable(
        inferred,
        options.detectedEmulators,
        options.defaultLauncherExecutables,
      ).trim();
      nextInfo.executable = nextDefault || undefined;
    }
  } else {
    nextInfo.exec = filePath;
    nextInfo.rom = undefined;
    nextInfo.workingDir = options.browseDir?.trim() || parentDirOf(filePath) || draft.info.workingDir;

    const curRunner = (draft.info.runner ?? "").trim();
    const prevDefaultRunner = defaultRunnerFor(prevType, options.defaultLauncherExecutables) ?? "";
    const nextDefaultRunner = defaultRunnerFor(inferred, options.defaultLauncherExecutables);
    if (inferred === "linux") {
      if (prevDefaultRunner && curRunner === prevDefaultRunner) {
        nextInfo.runner = undefined;
      }
    } else if (!curRunner || (prevDefaultRunner && curRunner === prevDefaultRunner)) {
      nextInfo.runner = nextDefaultRunner;
    }
  }

  return { ...draft, info: nextInfo };
}

export function buildLauncherDraft(
  input: LauncherCreationInput | undefined,
  options: BuildLauncherDraftOptions,
): { draft: Launcher; context: LauncherEditorContext } {
  const { defaultLauncherExecutables, detectedEmulators = {}, hasUmuRun = false } = options;

  const mcInfo = input?.mooncellar
    ? {
        mooncellarId: input.mooncellar.id || undefined,
        mooncellarSlug: input.mooncellar.slug || undefined,
        mooncellarName: input.mooncellar.name || undefined,
        mooncellarPrivate: input.mooncellar.private ?? false,
      }
    : {};

  if (input?.type === "legendary") {
    const defaultUmu = defaultLauncherExecutables.umu?.trim();
    const defaultProton = defaultLauncherExecutables.proton?.trim();
    const defaultWine = defaultLauncherExecutables.wine?.trim();
    const runnerType =
      defaultUmu || hasUmuRun ? "umu" : defaultProton ? "proton" : "wine";
    const runner =
      runnerType === "umu"
        ? defaultUmu || undefined
        : runnerType === "proton"
          ? defaultProton || undefined
          : defaultWine || undefined;

    return {
      draft: {
        name: input.name?.trim() ?? "",
        info: {
          type: "legendary",
          id: input.legendaryId || undefined,
          runnerType,
          runner,
          category: input.category ?? "Game",
          ...mcInfo,
        },
        settings: [],
      },
      context: {
        installDir: input.installDir?.trim() || undefined,
        hint: input.hint,
        cover: input.cover ?? null,
        autoSelectFirst: false,
        autoSyncArtwork: Boolean(input.autoSyncArtwork && input.mooncellar?.slug),
      },
    };
  }

  if (input?.type === "steam" || input?.steamAppId) {
    return {
      draft: {
        name: input?.name?.trim() ?? "",
        info: {
          type: "steam",
          id: input?.steamAppId?.trim() || undefined,
          category: input?.category ?? "Steam",
          ...mcInfo,
        },
        settings: [],
      },
      context: {
        installDir: input.installDir?.trim() || undefined,
        hint: input.hint,
        cover: input.cover ?? null,
        autoSelectFirst: false,
        autoSyncArtwork: Boolean(input.autoSyncArtwork && input.mooncellar?.slug),
      },
    };
  }

  const installDir = input?.installDir?.trim() || undefined;
  const initialExec = input?.initialExec?.trim() || undefined;
  const hint = [input?.hint, input?.name, installDir].filter(Boolean).join(" ");

  if (initialExec) {
    const inferredType = input?.type || inferLauncherType(initialExec, hint);
    const emu = isEmulatorType(inferredType);
    const emuBin = emu
      ? defaultEmulatorExecutable(inferredType, detectedEmulators, defaultLauncherExecutables) ||
        undefined
      : undefined;

    return {
      draft: {
        name: input?.name?.trim() ?? "",
        info: {
          type: inferredType,
          exec: emu ? undefined : initialExec,
          runner: defaultRunnerFor(inferredType, defaultLauncherExecutables),
          workingDir: emu ? undefined : installDir || parentDirOf(initialExec) || undefined,
          executable: emu ? emuBin : undefined,
          rom: emu ? initialExec : undefined,
          category: input?.category ?? "Game",
          ...mcInfo,
        },
        settings: [],
      },
      context: {
        installDir: installDir || parentDirOf(initialExec) || undefined,
        hint: input?.hint,
        cover: input?.cover ?? null,
        autoSelectFirst: false,
        autoSyncArtwork: Boolean(input?.autoSyncArtwork && input?.mooncellar?.slug),
      },
    };
  }

  const fallbackType = input?.type || (installDir ? "umu" : "wine");
  return {
    draft: {
      name: input?.name?.trim() ?? "",
      info: {
        type: fallbackType,
        runner: defaultRunnerFor(fallbackType, defaultLauncherExecutables),
        workingDir: installDir,
        category: input?.category ?? "Game",
        ...mcInfo,
      },
      settings: [],
    },
    context: {
      installDir,
      hint: input?.hint,
      cover: input?.cover ?? null,
      autoSelectFirst: Boolean(installDir),
      autoSyncArtwork: Boolean(input?.autoSyncArtwork && input?.mooncellar?.slug),
    },
  };
}

export function inputFromMoonCellarGame(
  game: MoonCellarGame,
  installDir?: string,
): LauncherCreationInput {
  const platforms = (game.platforms ?? []).join(" ");
  return {
    name: game.name,
    installDir: installDir || undefined,
    category: "Game",
    hint: `${game.name} ${platforms} ${installDir ?? ""}`.trim(),
    cover: game.cover ?? null,
    mooncellar: {
      id: game.id,
      slug: game.slug,
      name: game.name,
      private: false,
    },
    autoSyncArtwork: true,
  };
}

export function inputFromDownloadTask(task: DownloadTask): LauncherCreationInput {
  if (task.kind === "steam") {
    return {
      name: task.gameName,
      type: "steam",
      steamAppId: task.gameId ?? task.gameSlug ?? undefined,
      installDir: task.installDir || undefined,
      category: "Steam",
      cover: task.gameCover ?? null,
    };
  }
  if (task.kind === "legendary") {
    return {
      name: task.gameName,
      type: "legendary",
      legendaryId: task.gameId ?? task.gameSlug ?? undefined,
      installDir: task.installDir || undefined,
      category: "Game",
      cover: task.gameCover ?? null,
    };
  }

  return {
    name: task.gameName,
    installDir: task.installDir || undefined,
    initialExec: task.executables[0] || undefined,
    category: "Game",
    hint: `${task.gameName} ${task.releaseTitle} ${task.installDir}`.trim(),
    cover: task.gameCover ?? null,
    mooncellar:
      task.gameId || task.gameSlug
        ? {
            id: task.gameId ?? undefined,
            slug: task.gameSlug ?? undefined,
            name: task.gameName,
            private: false,
          }
        : undefined,
    autoSyncArtwork: Boolean(task.gameSlug),
  };
}

export function inputFromLegendaryGame(game: LegendGame): LauncherCreationInput {
  return {
    name: game.appTitle,
    type: "legendary",
    legendaryId: game.appName,
    category: "Game",
    cover: game.posterUrl ?? game.bannerUrl ?? null,
  };
}
