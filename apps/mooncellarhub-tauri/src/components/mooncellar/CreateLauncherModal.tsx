import { useCallback, useEffect, useMemo, useState } from "react";
import { formatBytes } from "../../lib/downloads";
import {
  defaultEmulatorExecutable,
  emulatorExecPlaceholderArgs,
  emulatorRomPlaceholder,
  inferLauncherType,
  isEmulatorType,
  LAUNCHER_TYPE_OPTIONS,
} from "../../lib/emulators";
import { useI18n } from "../../lib/i18n";
import { invokeOrFallback } from "../../lib/tauri";
import { Button, Input, LoadingState, Modal, Segmented, Select } from "../../mooncellar-ui";
import type {
  ArtworkSyncResult,
  GameFileEntry,
  Launcher,
  MoonCellarGame,
  RetroCore,
} from "../../types";

export interface CreateLauncherTarget {
  game: MoonCellarGame;
  installDir: string;
}

export function CreateLauncherModal({
  target,
  detectedEmulators,
  defaultLauncherExecutables,
  retroCores,
  onClose,
  onSaveLauncher,
  onReload,
  onNotify,
}: {
  target: CreateLauncherTarget | null;
  detectedEmulators: Record<string, string>;
  defaultLauncherExecutables: Record<string, string>;
  retroCores: RetroCore[];
  onClose: () => void;
  onSaveLauncher: (launcher: Launcher) => Promise<void>;
  onReload: () => Promise<void>;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [launcherName, setLauncherName] = useState("");
  const [selectedExec, setSelectedExec] = useState("");
  const [launcherType, setLauncherType] = useState("umu");
  const [emulatorExec, setEmulatorExec] = useState("");
  const [retroCore, setRetroCore] = useState("");
  const [gameFiles, setGameFiles] = useState<GameFileEntry[]>([]);
  const [gameFilesLoading, setGameFilesLoading] = useState(false);
  const [fileFilter, setFileFilter] = useState("");
  const [fileFilterTab, setFileFilterTab] = useState(0); // 0 = launchable, 1 = all
  const [creatingLauncher, setCreatingLauncher] = useState(false);

  const applySelectedLaunchFile = useCallback(
    (filePath: string, hintText: string) => {
      setSelectedExec(filePath);
      const inferred = inferLauncherType(filePath, hintText);
      setLauncherType(inferred);
      if (isEmulatorType(inferred)) {
        setEmulatorExec(
          defaultEmulatorExecutable(inferred, detectedEmulators, defaultLauncherExecutables),
        );
      }
    },
    [detectedEmulators, defaultLauncherExecutables],
  );

  const loadGameFiles = useCallback(
    async (
      dir: string,
      game: MoonCellarGame,
      autoSelectFirst: boolean,
      isCancelled?: () => boolean,
    ) => {
      setGameFilesLoading(true);
      try {
        const files = await invokeOrFallback<GameFileEntry[]>(
          "mooncellar_list_game_files",
          { dir },
          () => [],
        );
        if (isCancelled?.()) return;
        setGameFiles(files);
        if (autoSelectFirst) {
          const first = files.find((f) => f.launchable) ?? files[0];
          if (first) {
            const hint = `${game.name} ${(game.platforms ?? []).join(" ")} ${dir}`;
            applySelectedLaunchFile(first.path, hint);
          } else {
            setSelectedExec("");
          }
        }
      } catch (err) {
        if (!isCancelled?.()) {
          onNotify(t("common.error"), String(err));
        }
      } finally {
        if (!isCancelled?.()) {
          setGameFilesLoading(false);
        }
      }
    },
    [applySelectedLaunchFile, onNotify, t],
  );

  useEffect(() => {
    if (!target) {
      setGameFiles([]);
      setGameFilesLoading(false);
      return;
    }

    let cancelled = false;
    setLauncherName(target.game.name);
    setSelectedExec("");
    setLauncherType("umu");
    setEmulatorExec("");
    setRetroCore("");
    setFileFilter("");
    setFileFilterTab(0);
    setGameFiles([]);

    void loadGameFiles(target.installDir, target.game, true, () => cancelled);

    return () => {
      cancelled = true;
    };
  }, [target, loadGameFiles]);

  const filteredGameFiles = useMemo(() => {
    const q = fileFilter.trim().toLowerCase();
    const launchableList = gameFiles.filter((f) => f.launchable);
    const base =
      fileFilterTab === 0 && launchableList.length > 0 ? launchableList : gameFiles;
    if (!q) return base;
    return base.filter(
      (f) =>
        f.name.toLowerCase().includes(q) ||
        f.relativePath.toLowerCase().includes(q) ||
        f.ext.toLowerCase().includes(q),
    );
  }, [gameFiles, fileFilter, fileFilterTab]);

  const finalizeLauncher = async () => {
    if (!target) return;
    const { game, installDir } = target;
    const finalName = launcherName.trim() || game.name;
    setCreatingLauncher(true);
    try {
      const emu = isEmulatorType(launcherType);
      const targetFile = selectedExec.trim() || undefined;
      const emuBin =
        emulatorExec.trim() ||
        defaultEmulatorExecutable(launcherType, detectedEmulators, defaultLauncherExecutables) ||
        undefined;
      const defaultRunner =
        launcherType === "wine" || launcherType === "proton" || launcherType === "umu"
          ? defaultLauncherExecutables[launcherType]?.trim() || undefined
          : undefined;
      const launcher: Launcher = {
        name: finalName,
        info: {
          type: launcherType,
          exec: emu ? undefined : targetFile,
          runner: defaultRunner,
          workingDir: emu ? undefined : installDir,
          executable: emu ? emuBin : undefined,
          rom: emu ? targetFile : undefined,
          core: launcherType === "retroarch" ? retroCore.trim() || undefined : undefined,
          category: "Games",
          mooncellarId: game.id,
          mooncellarSlug: game.slug,
          mooncellarName: game.name,
          mooncellarPrivate: false,
        },
        settings: [],
      };
      await onSaveLauncher(launcher);
      try {
        const syncRes = await invokeOrFallback<ArtworkSyncResult>(
          "mooncellar_sync_artwork",
          {
            launcherName: finalName,
            gameInput: game.slug,
            existingSgdbId: null,
            overwrite: true,
            fallbackSgdb: true,
          },
          () => ({ fromMooncellar: [], fromSgdb: [] }),
        );
        if (syncRes.sgdbId) {
          await onSaveLauncher({
            ...launcher,
            info: { ...launcher.info, sgdbId: syncRes.sgdbId },
          });
        }
      } catch {
        // Artwork sync failure should not fail launcher creation.
      }
      await onReload();
      onNotify("MoonCellar", t("mc.launcherCreated", { name: finalName }));
      onClose();
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setCreatingLauncher(false);
    }
  };

  return (
    <Modal
      open={Boolean(target)}
      title={target ? t("mc.createLauncherModalTitle", { name: target.game.name }) : ""}
      size="wide"
      onClose={() => {
        if (!creatingLauncher) onClose();
      }}
      footer={
        target && (
          <div className="mch-modal-footer-row">
            <Button
              kind="ghost"
              onClick={() => {
                void invokeOrFallback("open_folder_path", { path: target.installDir }, () => {});
              }}
            >
              {t("mc.openGameFolder")}
            </Button>
            <div className="mc-row">
              <Button kind="ghost" disabled={creatingLauncher} onClick={onClose}>
                {t("common.cancel")}
              </Button>
              <Button
                kind="accent"
                disabled={creatingLauncher || !selectedExec.trim() || !launcherName.trim()}
                onClick={() => void finalizeLauncher()}
              >
                {creatingLauncher ? t("shell.busy") : t("mc.createLauncherFromDownload")}
              </Button>
            </div>
          </div>
        )
      }
    >
      {target && (
        <div className="mch-launcher-modal">
          <aside className="mch-launcher-modal__sidebar">
            <div className="mc-row mc-row--between">
              <span className="mch-field-label">
                {t("mc.gameFilesTitle")} ({filteredGameFiles.length})
              </span>
              <Button
                kind="ghost"
                disabled={gameFilesLoading}
                onClick={() => void loadGameFiles(target.installDir, target.game, false)}
              >
                {t("mc.rescanFiles")}
              </Button>
            </div>
            <Segmented
              items={[
                `${t("mc.gameFilesLaunchable")} (${gameFiles.filter((f) => f.launchable).length})`,
                `${t("mc.gameFilesAll")} (${gameFiles.length})`,
              ]}
              current={fileFilterTab}
              onChange={setFileFilterTab}
              ariaLabel={t("mc.gameFilesTitle")}
            />
            <Input
              value={fileFilter}
              onChange={setFileFilter}
              placeholder={t("mc.gameFilesFilterPlaceholder")}
            />
            <div className="mch-launcher-modal__files">
              {gameFilesLoading ? (
                <LoadingState label={t("mc.gameFilesLoading")} />
              ) : filteredGameFiles.length === 0 ? (
                <p className="mc-caption">{t("mc.gameFilesEmpty")}</p>
              ) : (
                filteredGameFiles.map((file) => {
                  const isActive = selectedExec === file.path;
                  const parentDir = file.relativePath.includes("/")
                    ? file.relativePath.slice(0, file.relativePath.lastIndexOf("/"))
                    : ".";
                  return (
                    <button
                      key={file.path}
                      type="button"
                      className={`mch-launcher-modal__file${
                        isActive ? " mch-launcher-modal__file--active" : ""
                      }`}
                      title={file.relativePath}
                      onClick={() => {
                        const hint = `${target.game.name} ${(target.game.platforms ?? []).join(" ")} ${target.installDir}`;
                        applySelectedLaunchFile(file.path, hint);
                      }}
                    >
                      <div className="mch-launcher-modal__file-top">
                        <span className="mch-launcher-modal__file-name">{file.name}</span>
                        {file.ext && (
                          <span className="mch-launcher-modal__file-ext">{file.ext}</span>
                        )}
                      </div>
                      <div className="mch-launcher-modal__file-meta">
                        <span className="mch-launcher-modal__file-rel">{parentDir}</span>
                        <span>{formatBytes(file.sizeBytes)}</span>
                      </div>
                    </button>
                  );
                })
              )}
            </div>
          </aside>

          <div className="mch-launcher-modal__form">
            <div className="mch-launcher-modal__header">
              {target.game.cover && (
                <img
                  src={target.game.cover}
                  alt={target.game.name}
                  className="mch-launcher-modal__cover"
                />
              )}
              <div className="mch-launcher-modal__heading">
                <div className="mch-list-row__title">{target.game.name}</div>
                <div className="mch-list-row__sub mch-launcher-modal__dir">
                  {target.installDir}
                </div>
              </div>
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">{t("mc.launcherNameLabel")}</span>
              <Input
                value={launcherName}
                onChange={setLauncherName}
                placeholder={target.game.name}
              />
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">
                {isEmulatorType(launcherType)
                  ? t("mc.selectRomFile")
                  : t("mc.selectedFileLabel")}
              </span>
              <Input
                value={selectedExec}
                onChange={(val) => {
                  setSelectedExec(val);
                  if (val.trim()) {
                    const hint = `${target.game.name} ${(target.game.platforms ?? []).join(" ")} ${target.installDir}`;
                    const inferred = inferLauncherType(val, hint);
                    setLauncherType(inferred);
                    if (isEmulatorType(inferred)) {
                      setEmulatorExec(
                        defaultEmulatorExecutable(
                          inferred,
                          detectedEmulators,
                          defaultLauncherExecutables,
                        ),
                      );
                    }
                  }
                }}
                placeholder={
                  isEmulatorType(launcherType)
                    ? emulatorRomPlaceholder(launcherType)
                    : launcherType === "linux"
                      ? t("editor.execPlaceholderLinux")
                      : t("editor.execPlaceholderWindows")
                }
              />
            </div>

            <div className="mch-field-col">
              <span className="mch-field-label">{t("mc.selectLauncherType")}</span>
              <Select
                value={launcherType}
                options={LAUNCHER_TYPE_OPTIONS}
                placeholder={t("common.selectPlaceholder")}
                searchPlaceholder={t("common.search")}
                resetLabel={t("common.reset")}
                emptyLabel={t("common.nothingFound")}
                onChange={(nextType) => {
                  setLauncherType(nextType);
                  if (isEmulatorType(nextType)) {
                    setEmulatorExec(
                      defaultEmulatorExecutable(
                        nextType,
                        detectedEmulators,
                        defaultLauncherExecutables,
                      ),
                    );
                  }
                }}
              />
            </div>

            {isEmulatorType(launcherType) && (
              <div className="mch-grid-2">
                <div className="mch-field-col">
                  <span className="mch-field-label">{t("mc.emulatorExecLabel")}</span>
                  <Input
                    value={emulatorExec}
                    onChange={setEmulatorExec}
                    placeholder={t(
                      "mc.emulatorExecPlaceholder",
                      emulatorExecPlaceholderArgs(launcherType),
                    )}
                  />
                </div>
                {launcherType === "retroarch" && (
                  <div className="mch-field-col">
                    <span className="mch-field-label">{t("editor.retroCoreLabel")}</span>
                    {retroCores.length > 0 && (
                      <Select
                        value={
                          retroCores.some((c) => c.path === retroCore.trim())
                            ? retroCore.trim()
                            : ""
                        }
                        options={retroCores.map((c) => ({
                          value: c.path,
                          label: c.name,
                          sub: c.path,
                        }))}
                        placeholder={t("common.selectPlaceholder")}
                        searchPlaceholder={t("common.search")}
                        resetLabel={t("common.reset")}
                        emptyLabel={t("common.nothingFound")}
                        onChange={setRetroCore}
                      />
                    )}
                    <Input
                      value={retroCore}
                      onChange={setRetroCore}
                      placeholder="/usr/lib/libretro/..._libretro.so"
                    />
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
