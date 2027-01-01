import { useMemo, useState } from "react";
import { formatBytes } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { useDownloads } from "../lib/liveStore";
import { Button, GamepadGlyph, Modal, StatusBadge } from "../mooncellar-ui";
import type { AppReleaseInfo, AppUpdateStatus } from "../types";

export function AppUpdateBanner({
  status,
  tvMode = false,
  dismissed,
  installing,
  onDismiss,
  onDownload,
  onCancelDownload,
  onInstallAndRestart,
  onOpenReleaseUrl,
}: {
  status: AppUpdateStatus | null;
  tvMode?: boolean;
  dismissed: boolean;
  installing: boolean;
  onDismiss: () => void;
  onDownload: (release: AppReleaseInfo) => void;
  onCancelDownload: (taskId: string) => void;
  onInstallAndRestart: () => void;
  onOpenReleaseUrl: (url: string) => void;
}) {
  const { t } = useI18n();
  const downloads = useDownloads();
  const [notesOpen, setNotesOpen] = useState(false);

  const activeDownload = useMemo(
    () =>
      downloads.find(
        (d) =>
          d.kind === "app-update" &&
          (d.status === "queued" || d.status === "downloading" || d.status === "extracting"),
      ) ?? null,
    [downloads],
  );

  if (!status) return null;

  const staged = status.staged ?? null;
  const release = status.latestRelease ?? null;
  const isDownloading = Boolean(activeDownload);
  const isReady = Boolean(staged && !isDownloading);
  const isAvailable = Boolean(!isDownloading && !isReady && status.updateAvailable && release);

  if (!isDownloading && !isReady && !isAvailable) {
    return null;
  }
  if (dismissed && !isDownloading) {
    return null;
  }

  const tag = staged?.tag ?? release?.tag ?? "";
  const releaseUrl = staged?.releaseUrl || release?.htmlUrl || "";
  const releaseNotes = (staged?.releaseNotes ?? release?.body ?? "").trim();
  const assetName = staged?.assetName ?? release?.assetName ?? "MoonCellarHub.AppImage";
  const assetSize = staged?.size ?? release?.assetSize ?? 0;
  const sizeLabel = assetSize > 0 ? formatBytes(assetSize) : "";
  const pct = activeDownload ? Math.round(Math.max(0, Math.min(1, activeDownload.progress)) * 100) : 0;

  return (
    <>
      <div
        className={`mch-update-banner${isReady ? " mch-update-banner--ready" : ""}${tvMode ? " mch-update-banner--tv" : ""}`}
        role="region"
        aria-label={t("appUpdate.title")}
      >
        <div className="mch-update-banner__left">
          <div
            className={`mch-update-banner__icon${isReady ? " mch-update-banner__icon--ok" : ""}`}
            aria-hidden="true"
          >
            {isReady ? "✓" : "↓"}
          </div>
          <div className="mch-update-banner__body">
            <div className="mch-update-banner__title-row">
              <span className="mch-update-banner__title">
                {isDownloading
                  ? t("appUpdate.downloadingTitle", { tag: tag || activeDownload?.gameName || "" })
                  : isReady
                    ? t("appUpdate.readyTitle", { tag })
                    : t("appUpdate.availableTitle", { tag })}
              </span>
              {isDownloading && (
                <span className="mch-update-banner__pill">
                  {pct}%{activeDownload?.message ? ` · ${activeDownload.message}` : ""}
                </span>
              )}
            </div>

            {isDownloading ? (
              <div className="mch-update-banner__progress-track">
                <div
                  className="mch-update-banner__progress-fill"
                  style={{ width: `${Math.max(4, pct)}%` }}
                />
              </div>
            ) : (
              <p className="mch-update-banner__sub">
                {isReady
                  ? staged?.sha256Verified
                    ? t("appUpdate.readyCaptionVerified")
                    : t("appUpdate.readyCaptionUnverified", { size: sizeLabel })
                  : t("appUpdate.availableCaption", { size: sizeLabel || "AppImage" })}
                {tvMode && isReady && status.canSelfUpdate
                  ? ` · ${t("appUpdate.tvRestartHint")}`
                  : ""}
              </p>
            )}
          </div>
        </div>

        <div className="mch-update-banner__actions">
          {(releaseNotes || releaseUrl) && (
            <Button kind="ghost" onClick={() => setNotesOpen(true)}>
              {tvMode && <GamepadGlyph button="Y" />}
              {t("appUpdate.whatsNewBtn")}
            </Button>
          )}

          {isDownloading && activeDownload && (
            <Button kind="ghost" onClick={() => onCancelDownload(activeDownload.id)}>
              {t("common.cancel")}
            </Button>
          )}

          {isReady &&
            (status.canSelfUpdate ? (
              <button
                type="button"
                className={`mc-btn mch-btn--positive${tvMode ? " mch-tv-focusable" : ""}`}
                data-mc-focusable={tvMode ? "" : undefined}
                disabled={installing}
                onClick={onInstallAndRestart}
              >
                {tvMode && <GamepadGlyph button="A" />}
                {installing ? t("appUpdate.restarting") : t("appUpdate.restartBtn")}
              </button>
            ) : (
              releaseUrl && (
                <Button kind="accent" onClick={() => onOpenReleaseUrl(releaseUrl)}>
                  {tvMode && <GamepadGlyph button="A" />}
                  {t("appUpdate.openGithubBtn")}
                </Button>
              )
            ))}

          {isAvailable &&
            release &&
            (status.canSelfUpdate ? (
              <Button kind="accent" onClick={() => onDownload(release)}>
                {tvMode && <GamepadGlyph button="A" />}
                {sizeLabel
                  ? t("appUpdate.downloadSizeBtn", { size: sizeLabel })
                  : t("appUpdate.downloadBtn")}
              </Button>
            ) : (
              releaseUrl && (
                <Button kind="accent" onClick={() => onOpenReleaseUrl(releaseUrl)}>
                  {tvMode && <GamepadGlyph button="A" />}
                  {t("appUpdate.openGithubBtn")}
                </Button>
              )
            ))}

          {!isDownloading && (
            <Button
              kind="ghost"
              title={t("appUpdate.dismissTitle")}
              onClick={onDismiss}
            >
              ✕
            </Button>
          )}
        </div>
      </div>

      <Modal
        open={notesOpen}
        onClose={() => setNotesOpen(false)}
        title={t("appUpdate.releaseNotesTitle", { tag })}
      >
        <div className="mch-update-modal">
          <div className="mch-update-modal__meta">
            <StatusBadge tone="neutral">
              v{status.currentVersion} → {tag}
            </StatusBadge>
            {isReady && (
              <StatusBadge tone={staged?.sha256Verified ? "positive" : "neutral"}>
                {staged?.sha256Verified
                  ? t("appUpdate.shaVerifiedBadge")
                  : t("appUpdate.shaComputedBadge")}
              </StatusBadge>
            )}
            <StatusBadge tone="neutral">
              {assetName}
              {sizeLabel ? ` · ${sizeLabel}` : ""}
            </StatusBadge>
          </div>

          <div className="mch-update-modal__notes">
            <div className="mch-update-modal__notes-head">
              {t("appUpdate.releaseNotesHeading", { tag })}
            </div>
            <pre className="mch-update-modal__notes-body">
              {releaseNotes || t("appUpdate.releaseNotesEmpty")}
            </pre>
          </div>

          <div className="mch-update-modal__foot">
            {releaseUrl ? (
              <Button kind="ghost" onClick={() => onOpenReleaseUrl(releaseUrl)}>
                {t("appUpdate.openGithubBtn")} ↗
              </Button>
            ) : (
              <span />
            )}
            <div className="mc-row">
              <Button kind="ghost" onClick={() => setNotesOpen(false)}>
                {t("appUpdate.laterBtn")}
              </Button>
              {isReady && status.canSelfUpdate && (
                <button
                  type="button"
                  className={`mc-btn mch-btn--positive${tvMode ? " mch-tv-focusable" : ""}`}
                  data-mc-focusable={tvMode ? "" : undefined}
                  disabled={installing}
                  onClick={() => {
                    setNotesOpen(false);
                    onInstallAndRestart();
                  }}
                >
                  {installing ? t("appUpdate.restarting") : t("appUpdate.restartBtn")}
                </button>
              )}
              {isAvailable && release && status.canSelfUpdate && (
                <Button
                  kind="accent"
                  onClick={() => {
                    setNotesOpen(false);
                    onDownload(release);
                  }}
                >
                  {t("appUpdate.downloadBtn")}
                </Button>
              )}
            </div>
          </div>
        </div>
      </Modal>
    </>
  );
}
