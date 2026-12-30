import { useState } from "react";
import {
  canDeleteDownloadFiles,
  formatBytes,
  formatEta,
  formatSpeed,
  isActiveDownload,
  isGameDownload,
} from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Modal,
  ProgressBar,
  SectionTitle,
  StatusBadge,
  type StatusTone,
} from "../mooncellar-ui";
import type { DownloadTask } from "../types";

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
  onCancel,
  onRemove,
  onDeleteFiles,
  onClearFinished,
  onRescan,
  onCreateLauncher,
  onBack,
}: {
  downloads: DownloadTask[];
  onCancel: (id: string) => Promise<void>;
  onRemove: (id: string) => Promise<void>;
  onDeleteFiles: (task: DownloadTask) => Promise<void>;
  onClearFinished: () => Promise<void>;
  onRescan: (id: string) => Promise<DownloadTask | null>;
  onCreateLauncher: (task: DownloadTask) => void;
  onBack: () => void;
}) {
  const { t } = useI18n();
  const [deleteTarget, setDeleteTarget] = useState<DownloadTask | null>(null);
  const [deleting, setDeleting] = useState(false);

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

  const openFolder = (dir: string) => {
    void invokeOrFallback("open_folder_path", { path: dir }, () => {});
  };

  const handleRescan = async (task: DownloadTask) => {
    await onRescan(task.id);
  };

  const handleConfirmDeleteFiles = async () => {
    if (!deleteTarget || deleting) return;
    setDeleting(true);
    try {
      await onDeleteFiles(deleteTarget);
      setDeleteTarget(null);
    } finally {
      setDeleting(false);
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
              const isGame = isGameDownload(task);
              const hasTransferStats =
                task.speedBps > 0 ||
                task.totalBytes > 0 ||
                task.downloadedBytes > 0 ||
                task.connections != null;
              const pct = Math.round(Math.max(0, Math.min(1, task.progress)) * 1000) / 10;
              return (
                <div
                  key={task.id}
                  className={`mch-download-card${active ? " mch-download-card--active" : ""}`}
                >
                  <div className="mch-download-card__top">
                    <div className="mch-download-card__lead">
                      {task.gameCover && (
                        <img
                          src={task.gameCover}
                          alt={task.gameName}
                          className="mch-download-card__cover"
                        />
                      )}
                      <div className="mch-download-card__info">
                        <div className="mch-download-card__title-row">
                          <span className="mch-list-row__title">{task.gameName}</span>
                          <StatusBadge tone={statusTone(task.status)}>
                            {statusLabel(task.status)}
                          </StatusBadge>
                          <StatusBadge tone="neutral">{task.kind.toUpperCase()}</StatusBadge>
                        </div>
                        <span className="mch-list-row__sub">{task.releaseTitle}</span>
                        <span className="mc-caption mch-download-card__dir">
                          {task.installDir}
                        </span>
                      </div>
                    </div>

                    <div className="mc-row mch-download-card__actions">
                      {active ? (
                        task.kind === "steam" ? (
                          <Button
                            kind="ghost"
                            onClick={() =>
                              void invokeOrFallback("steam_open_downloads", undefined, () => {})
                            }
                          >
                            {t("steam.openSteamDownloads")}
                          </Button>
                        ) : (
                          <Button kind="danger" onClick={() => void onCancel(task.id)}>
                            {t("downloads.cancel")}
                          </Button>
                        )
                      ) : (
                        <>
                          {(task.status === "completed" || task.status === "handedOff") && (
                            <>
                              {isGame && (
                                <Button
                                  kind="accent"
                                  onClick={() => onCreateLauncher(task)}
                                >
                                  {t("mc.createLauncherFromDownload")}
                                </Button>
                              )}
                              {task.installDir && (
                                <Button kind="ghost" onClick={() => openFolder(task.installDir)}>
                                  {t("downloads.openFolder")}
                                </Button>
                              )}
                              {isGame && task.kind !== "legendary" && task.kind !== "steam" && (
                                <Button kind="ghost" onClick={() => void handleRescan(task)}>
                                  {t("mc.rescanFolder")}
                                </Button>
                              )}
                            </>
                          )}
                          <Button kind="ghost" onClick={() => void onRemove(task.id)}>
                            {t("downloads.remove")}
                          </Button>
                          {canDeleteDownloadFiles(task) && (
                            <Button kind="danger" onClick={() => setDeleteTarget(task)}>
                              {t("downloads.deleteFiles")}
                            </Button>
                          )}
                        </>
                      )}
                    </div>
                  </div>

                  {(active || task.status === "completed") && (
                    <div className="mch-download-card__progress">
                      <ProgressBar fraction={task.progress} />
                      <div className="mch-download-card__stats">
                        <span className="mc-caption">
                          {pct.toFixed(1)}%
                          {task.totalBytes > 0
                            ? ` · ${formatBytes(task.downloadedBytes)} / ${formatBytes(task.totalBytes)}`
                            : task.downloadedBytes > 0
                              ? ` · ${formatBytes(task.downloadedBytes)}`
                              : ""}
                        </span>
                        <span className="mc-caption">
                          {active && task.status === "downloading" && hasTransferStats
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
        open={deleteTarget !== null}
        title={t("downloads.deleteFilesTitle")}
        onClose={() => {
          if (!deleting) setDeleteTarget(null);
        }}
        footer={
          <div className="mc-row">
            <Button
              kind="danger"
              disabled={deleting}
              onClick={() => void handleConfirmDeleteFiles()}
            >
              {deleting ? t("downloads.deleting") : t("downloads.deleteFiles")}
            </Button>
            <Button kind="ghost" disabled={deleting} onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
          </div>
        }
      >
        {deleteTarget && (
          <div className="mch-list">
            <p className="mc-caption">
              {t("downloads.deleteFilesPrompt", { name: deleteTarget.gameName })}
            </p>
            <span className="mc-caption mch-download-card__dir">{deleteTarget.installDir}</span>
          </div>
        )}
      </Modal>
    </>
  );
}
