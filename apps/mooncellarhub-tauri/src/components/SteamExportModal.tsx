import { useEffect, useMemo, useState } from "react";
import { useI18n } from "../lib/i18n";
import { artworkSrc, invokeOrFallback } from "../lib/tauri";
import { Button, Modal, Select, StatusBadge, ToggleSwitch } from "../mooncellar-ui";
import type {
  AddToSteamOptions,
  AddToSteamResponse,
  ArtworkKind,
  Launcher,
  LauncherArtwork,
  SteamAccount,
  SteamShortcutStatus,
} from "../types";
import { SgdbModal } from "./SgdbModal";

const SLOTS: ArtworkKind[] = ["poster", "banner", "hero", "logo", "icon"];

export function SteamExportModal({
  open,
  launcher,
  artwork,
  artworkRev,
  steamAccounts,
  onClose,
  onArtworkUpdated,
  onSteamChanged,
  onNotify,
}: {
  open: boolean;
  launcher: Launcher | null;
  artwork?: LauncherArtwork;
  artworkRev: number;
  steamAccounts: SteamAccount[];
  onClose: () => void;
  onArtworkUpdated: (
    name: string,
    artwork: LauncherArtwork,
    iconDataUrl?: string | null,
    sgdbGameId?: number | null,
  ) => void;
  onSteamChanged?: () => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [accountId, setAccountId] = useState("");
  const [downloadSgdb, setDownloadSgdb] = useState(true);
  const [overwriteArtwork, setOverwriteArtwork] = useState(false);
  const [sgdbGameId, setSgdbGameId] = useState<number | undefined>(undefined);
  const [statuses, setStatuses] = useState<SteamShortcutStatus[]>([]);
  const [busy, setBusy] = useState(false);
  const [sgdbOpen, setSgdbOpen] = useState(false);

  useEffect(() => {
    if (!open || !launcher) return;
    setAccountId(steamAccounts[0]?.id ?? "");
    setDownloadSgdb(true);
    setOverwriteArtwork(false);
    setSgdbGameId(launcher.info.sgdbId);
    let active = true;
    invokeOrFallback<SteamShortcutStatus[]>(
      "steam_shortcut_status",
      { name: launcher.name },
      () => [],
    )
      .then((list) => {
        if (active) setStatuses(list);
      })
      .catch(() => {
        if (active) setStatuses([]);
      });
    return () => {
      active = false;
    };
  }, [open, launcher, steamAccounts]);

  const currentStatus = useMemo(
    () => statuses.find((s) => s.accountId === accountId),
    [statuses, accountId],
  );

  const slotLabel = (kind: ArtworkKind) => {
    switch (kind) {
      case "poster":
        return t("artwork.poster");
      case "banner":
        return t("artwork.banner");
      case "hero":
        return t("artwork.hero");
      case "logo":
        return t("artwork.logo");
      case "icon":
        return t("artwork.icon");
    }
  };

  const handleAdd = async () => {
    if (!launcher) return;
    setBusy(true);
    try {
      const options: AddToSteamOptions = {
        accountId: accountId || undefined,
        downloadSgdb,
        overwriteArtwork,
        sgdbGameId,
      };
      const res = await invokeOrFallback<AddToSteamResponse>(
        "add_launcher_to_steam",
        { name: launcher.name, options },
        () => ({
          result: {
            accountId: accountId || "0",
            accountLabel: "Preview",
            appId: 2147483649,
            updatedExisting: false,
            sgdbGameId: sgdbGameId ?? null,
            installedArtworks: [],
            downloadedArtworks: [],
          },
          artwork: artwork ?? {},
          iconDataUrl: null,
        }),
      );
      onArtworkUpdated(launcher.name, res.artwork, res.iconDataUrl, res.result.sgdbGameId);
      onNotify(
        t("steamExport.toastTitle"),
        t(res.result.updatedExisting ? "steamExport.updatedMsg" : "steamExport.addedMsg", {
          name: launcher.name,
          account: res.result.accountLabel,
          artCount: res.result.installedArtworks.length,
        }),
      );
      onSteamChanged?.();
      onClose();
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRemove = async () => {
    if (!launcher) return;
    setBusy(true);
    try {
      const removed = await invokeOrFallback<boolean>(
        "remove_launcher_from_steam",
        { name: launcher.name, accountId: accountId || null },
        () => false,
      );
      if (removed) {
        onNotify(
          t("steamExport.toastTitle"),
          t("steamExport.removedMsg", { name: launcher.name }),
        );
        onSteamChanged?.();
        onClose();
      }
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setBusy(false);
    }
  };

  if (!launcher) return null;

  return (
    <>
      <Modal
        open={open}
        title={t("steamExport.modalTitle", { name: launcher.name })}
        size="wide"
        onClose={onClose}
        footer={
          <>
            {currentStatus?.present && (
              <Button kind="danger" onClick={() => void handleRemove()} disabled={busy}>
                {t("steamExport.removeBtn")}
              </Button>
            )}
            <Button kind="ghost" onClick={onClose} disabled={busy}>
              {t("common.cancel")}
            </Button>
            <Button
              kind="accent"
              onClick={() => void handleAdd()}
              disabled={busy || steamAccounts.length === 0}
            >
              {busy
                ? t("common.loading")
                : currentStatus?.present
                  ? t("steamExport.updateBtn")
                  : t("steamExport.addBtn")}
            </Button>
          </>
        }
      >
        {steamAccounts.length === 0 ? (
          <p className="mc-caption">{t("steamExport.noAccounts")}</p>
        ) : (
          <>
            <div className="mch-field-col">
              <span className="mch-field-label">{t("steamExport.accountLabel")}</span>
              <Select
                value={accountId}
                onChange={setAccountId}
                options={steamAccounts.map((acc) => {
                  const base = acc.personaName || acc.accountName || acc.id;
                  const suffix = acc.isFlatpak ? " · Flatpak" : "";
                  return {
                    value: acc.id,
                    label: `${base} (${acc.id})${suffix}`,
                  };
                })}
              />
            </div>

            {currentStatus?.present && (
              <div className="mc-row">
                <StatusBadge tone="positive">{t("steamExport.alreadyInSteam")}</StatusBadge>
                <span className="mc-caption">AppID: {currentStatus.appId}</span>
              </div>
            )}

            <div className="mc-row mc-row--between">
              <span className="mch-field-label">{t("steamExport.artworkSlotsLabel")}</span>
              <Button onClick={() => setSgdbOpen(true)} disabled={busy}>
                {t("steamExport.pickSgdbBtn")}
              </Button>
            </div>

            <div className="mch-steam-slots">
              {SLOTS.map((slot) => {
                const src = artworkSrc(artwork?.[slot], artworkRev);
                return (
                  <div key={slot} className="mch-steam-slot">
                    <div className={`mch-steam-slot__thumb mch-steam-slot__thumb--${slot}`}>
                      {src ? (
                        <img src={src} alt="" draggable={false} loading="lazy" decoding="async" />
                      ) : (
                        <span>{t("steamExport.slotMissing")}</span>
                      )}
                    </div>
                    <div className="mch-steam-slot__meta">
                      <span>{slotLabel(slot)}</span>
                      <StatusBadge tone={src ? "positive" : "neutral"}>
                        {src ? t("steamExport.slotReady") : t("steamExport.slotAuto")}
                      </StatusBadge>
                    </div>
                  </div>
                );
              })}
            </div>

            <ToggleSwitch
              label={t("steamExport.downloadSgdbToggle")}
              checked={downloadSgdb}
              onChange={setDownloadSgdb}
            />
            {downloadSgdb && (
              <ToggleSwitch
                label={t("steamExport.overwriteToggle")}
                checked={overwriteArtwork}
                onChange={setOverwriteArtwork}
              />
            )}

            <p className="mc-caption">{t("steamExport.restartHint")}</p>
          </>
        )}
      </Modal>

      <SgdbModal
        open={sgdbOpen}
        launcherName={launcher.name}
        initialKind="poster"
        initialGameId={sgdbGameId}
        onClose={() => setSgdbOpen(false)}
        onArtworkUpdated={onArtworkUpdated}
        onGameSelected={(id) => setSgdbGameId(id)}
        onNotify={onNotify}
      />
    </>
  );
}
