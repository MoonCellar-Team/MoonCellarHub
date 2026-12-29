import { useEffect, useState } from "react";
import { formatBytes, formatEta, formatSpeed, isActiveDownload } from "../lib/downloads";
import {
  defaultEmulatorExecutable,
  emulatorExecPlaceholderArgs,
  emulatorRomPlaceholder,
  inferLauncherType,
  isEmulatorType,
  LAUNCHER_TYPE_OPTIONS,
} from "../lib/emulators";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  Modal,
  ProgressBar,
  SectionTitle,
  Select,
  StatusBadge,
  type StatusTone,
} from "../mooncellar-ui";
import type { ArtworkSyncResult, DownloadTask, Launcher } from "../types";

function statusTone(status: string): StatusTone {
  switch (status) {
    case "completed":
      return "positive";
    case "downloading":
    case "extracting":
    case "queued":
      return "accent";
    case "handedOff":
    case "cancelled":
      return "attention";
    case "failed":
      return "negative";
    default:
      return "neutral";
  }
}

export function DownloadsPage({
  downloads,
  defaultLauncherExecutables,
  onCancel,
  onRemove,
  onClearFinished,
  onRescan,
  onSaveLauncher,
  onCreateLegendaryLauncher,
  onReload,
  onNotify,
  onBack,
}: {
  downloads: DownloadTask[];
  defaultLauncherExecutables: Record<string, string>;
  onCancel: (id: string) => Promise<void>;
  onRemove: (id: string) => Promise<void>;
  onClearFinished: () => Promise<void>;
  onRescan: (id: string) => Promise<DownloadTask | null>;
  onSaveLauncher: (launcher: Launcher) => Promise<void>;
  onCreateLegendaryLauncher?: (task: DownloadTask) => void;
  onReload: () => Promise<void>;
  onNotify: (title: string, text: string) => void;
  onBack: () => void;
}) {
  const { t } = useI18n();
  const [launcherTarget, setLauncherTarget] = useState<DownloadTask | null>(null);
  const [selectedExec, setSelectedExec] = useState("");
  const [launcherType, setLauncherType] = useState("umu");
  const [emulatorExec, setEmulatorExec] = useState("");
  const [retroCore, setRetroCore] = useState("");
  const [detectedEmulators, setDetectedEmulators] = useState<Record<string, string>>({});
  const [creating, setCreating] = useState(false);

  useEffect(() => {
    void invokeOrFallback<Record<string, string>>(
      "detect_emulators",
      {},
      () => ({}),
    ).then(setDetectedEmulators);
  }, []);

  const activeList = downloads.filter(isActiveDownload);
  const finishedCount = downloads.length - activeList.length;
  const totalSpeed = activeList.reduce((acc, item) => acc + (item.speedBps || 0), 0);

  const statusLabel = (status: string) => {
    switch (status) {
      case "queued":
        return t("downloads.statusQueued");
      case "downloading":
        return t("downloads.statusDownloading");
      case "extracting":
        return t("downloads.statusExtracting");
      case "completed":
        return t("downloads.statusCompleted");
      case "handedOff":
        return t("downloads.statusHandedOff");
      case "cancelled":
        return t("downloads.statusCancelled");
      case "failed":
        return t("downloads.statusFailed");
      default:
        return status;
    }
  };

  const openCreateModal = (task: DownloadTask) => {
    setLauncherTarget(task);
    const first = task.executables[0] ?? "";
    setSelectedExec(first);
    const inferred = inferLauncherType(first, `${task.releaseTitle} ${task.installDir}`);
    setLauncherType(inferred);
    setEmulatorExec(
      defaultEmulatorExecutable(inferred, detectedEmulators, defaultLauncherExecutables),
    );
    setRetroCore("");
  };

  const openFolder = (dir: string) => {
    void invokeOrFallback("open_folder_path", { path: dir }, () => {});
  };

  const handleRescan = async (task: DownloadTask) => {
    const updated = await onRescan(task.id);
    if (updated && launcherTarget?.id === task.id) {
      setLauncherTarget(updated);
      if (updated.executables.length > 0 && !selectedExec) {
        const first = updated.executables[0];
        setSelectedExec(first);
        const inferred = inferLauncherType(first, `${updated.releaseTitle} ${updated.installDir}`);
        setLauncherType(inferred);
        setEmulatorExec(
          defaultEmulatorExecutable(inferred, detectedEmulators, defaultLauncherExecutables),
        );
      }
    }
  };

  const finalizeLauncher = async () => {
    if (!launcherTarget) return;
    setCreating(true);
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
        name: launcherTarget.gameName,
        info: {
          type: launcherType,
          exec: emu ? undefined : targetFile,
          runner: defaultRunner,
          workingDir: emu ? undefined : launcherTarget.installDir || undefined,
          executable: emu ? emuBin : undefined,
          rom: emu ? targetFile : undefined,
          core: launcherType === "retroarch" ? retroCore.trim() || undefined : undefined,
          category: "Games",
          mooncellarId: launcherTarget.gameId || undefined,
          mooncellarSlug: launcherTarget.gameSlug || undefined,
          mooncellarName: launcherTarget.gameName,
          mooncellarPrivate: false,
        },
        settings: [],
      };
      await onSaveLauncher(launcher);
      if (launcherTarget.gameSlug) {
        try {
          const syncRes = await invokeOrFallback<ArtworkSyncResult>(
            "mooncellar_sync_artwork",
            {
              launcherName: launcherTarget.gameName,
              gameInput: launcherTarget.gameSlug,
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
      }
      await onReload();
      onNotify("MoonCellar", t("mc.launcherCreated", { name: launcherTarget.gameName }));
      setLauncherTarget(null);
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setCreating(false);
    }
  };

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <div>
            <SectionTitle>{t("downloads.title")}</SectionTitle>
            <p className="mc-caption">{t("downloads.caption")}</p>
          </div>
          <div className="mc-row">
            {activeList.length > 0 && (
              <StatusBadge tone="accent">
                {t("downloads.activeSummary", {
                  count: activeList.length,
                  speed: formatSpeed(totalSpeed),
                })}
              </StatusBadge>
            )}
            {finishedCount > 0 && (
              <Button kind="ghost" onClick={() => void onClearFinished()}>
                {t("downloads.clearFinished")}
              </Button>
            )}
            <Button onClick={onBack}>{t("common.back")}</Button>
          </div>
        </div>

        {downloads.length === 0 ? (
          <p className="mc-caption">{t("downloads.empty")}</p>
        ) : (
          <div className="mch-list">
            {downloads.map((task) => {
              const active = isActiveDownload(task);
              const pct = Math.round(Math.max(0, Math.min(1, task.progress)) * 1000) / 10;
              return (
                <div
                  key={task.id}
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    gap: 10,
                    padding: 14,
                    borderRadius: 10,
                    background: "var(--color-bg-secondary)",
                    border: "1px solid var(--color-border-primary)",
                  }}
                >
                  <div className="mc-row mc-row--between" style={{ alignItems: "flex-start" }}>
                    <div className="mc-row" style={{ alignItems: "flex-start", gap: 12, flex: 1 }}>
                      {task.gameCover && (
                        <img
                          src={task.gameCover}
                          alt={task.gameName}
                          style={{
                            width: 48,
                            height: 64,
                            objectFit: "cover",
                            borderRadius: 6,
                            flexShrink: 0,
                          }}
                        />
                      )}
                      <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 4 }}>
                        <div className="mc-row" style={{ gap: 8, flexWrap: "wrap" }}>
                          <span className="mch-list-row__title">{task.gameName}</span>
                          <StatusBadge tone={statusTone(task.status)}>
                            {statusLabel(task.status)}
                          </StatusBadge>
                          <StatusBadge tone="neutral">{task.kind.toUpperCase()}</StatusBadge>
                        </div>
                        <span className="mch-list-row__sub">{task.releaseTitle}</span>
                        <span className="mc-caption" style={{ wordBreak: "break-all" }}>
                          {task.installDir}
                        </span>
                      </div>
                    </div>

                    <div className="mc-row" style={{ flexShrink: 0 }}>
                      {active ? (
                        <Button kind="danger" onClick={() => void onCancel(task.id)}>
                          {t("downloads.cancel")}
                        </Button>
                      ) : (
                        <>
                          {(task.status === "completed" || task.status === "handedOff") && (
                            <>
                              <Button
                                kind="accent"
                                onClick={() => {
                                  if (task.kind === "legendary" && onCreateLegendaryLauncher) {
                                    onCreateLegendaryLauncher(task);
                                  } else {
                                    openCreateModal(task);
                                  }
                                }}
                              >
                                {t("mc.createLauncherFromDownload")}
                              </Button>
                              <Button kind="ghost" onClick={() => openFolder(task.installDir)}>
                                {t("downloads.openFolder")}
                              </Button>
                              {task.kind !== "legendary" && (
                                <Button kind="ghost" onClick={() => void handleRescan(task)}>
                                  {t("mc.rescanFolder")}
                                </Button>
                              )}
                            </>
                          )}
                          <Button kind="ghost" onClick={() => void onRemove(task.id)}>
                            {t("downloads.remove")}
                          </Button>
                        </>
                      )}
                    </div>
                  </div>

                  {(active || task.status === "completed") && (
                    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                      <ProgressBar fraction={task.progress} />
                      <div
                        className="mc-row mc-row--between"
                        style={{ flexWrap: "wrap", gap: 8, fontSize: 12 }}
                      >
                        <span className="mc-caption">
                          {pct.toFixed(1)}%
                          {task.totalBytes > 0
                            ? ` · ${formatBytes(task.downloadedBytes)} / ${formatBytes(task.totalBytes)}`
                            : task.downloadedBytes > 0
                              ? ` · ${formatBytes(task.downloadedBytes)}`
                              : ""}
                        </span>
                        <span className="mc-caption">
                          {active && task.status === "downloading"
                            ? [
                                `${t("downloads.speed")}: ${formatSpeed(task.speedBps)}`,
                                `${t("downloads.eta")}: ${formatEta(task.etaSecs)}`,
                                task.connections !== null && task.connections !== undefined
                                  ? `${t("downloads.peers")}: ${task.connections}`
                                  : null,
                              ]
                                .filter(Boolean)
                                .join(" · ")
                            : task.status === "extracting"
                              ? t("downloads.statusExtracting")
                              : task.executables.length > 0
                                ? t("downloads.executablesFound", {
                                    count: task.executables.length,
                                  })
                                : ""}
                        </span>
                      </div>
                    </div>
                  )}

                  {task.message && (
                    <p
                      className="mc-caption"
                      style={{
                        color:
                          task.status === "failed"
                            ? "var(--color-negative)"
                            : "var(--color-text-secondary)",
                      }}
                    >
                      {task.message}
                    </p>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </Box>

      <Modal
        open={launcherTarget !== null}
        size="wide"
        title={launcherTarget ? `${launcherTarget.gameName} — ${t("mc.createLauncherFromDownload")}` : ""}
        onClose={() => setLauncherTarget(null)}
        footer={
          launcherTarget && (
            <div className="mc-row mc-row--between">
              <Button kind="ghost" onClick={() => void handleRescan(launcherTarget)}>
                {t("mc.rescanFolder")}
              </Button>
              <div className="mc-row">
                <Button kind="ghost" onClick={() => setLauncherTarget(null)}>
                  {t("common.cancel")}
                </Button>
                <Button
                  kind="accent"
                  disabled={creating || !selectedExec.trim()}
                  onClick={() => void finalizeLauncher()}
                >
                  {t("mc.createLauncherFromDownload")}
                </Button>
              </div>
            </div>
          )
        }
      >
        {launcherTarget && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <span className="mc-caption">{launcherTarget.installDir}</span>
            <div className="mch-grid-2">
              <div className="mch-field-col">
                <span className="mch-field-label">
                  {isEmulatorType(launcherType) ? t("mc.selectRomFile") : t("mc.selectExecutable")}
                </span>
                {launcherTarget.executables.length > 0 ? (
                  <Select
                    value={selectedExec}
                    options={launcherTarget.executables.map((p) => ({
                      value: p,
                      label: p.split("/").pop() || p,
                      sub: p,
                    }))}
                    placeholder={t("common.selectPlaceholder")}
                    searchPlaceholder={t("common.search")}
                    resetLabel={t("common.reset")}
                    emptyLabel={t("common.nothingFound")}
                    onChange={(val) => {
                      setSelectedExec(val);
                      const inferred = inferLauncherType(
                        val,
                        `${launcherTarget.releaseTitle} ${launcherTarget.installDir}`,
                      );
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
                    }}
                  />
                ) : (
                  <Input
                    value={selectedExec}
                    onChange={setSelectedExec}
                    placeholder={
                      isEmulatorType(launcherType)
                        ? emulatorRomPlaceholder(launcherType)
                        : launcherType === "linux"
                          ? t("editor.execPlaceholderLinux")
                          : t("editor.execPlaceholderWindows")
                    }
                  />
                )}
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
        )}
      </Modal>
    </>
  );
}
