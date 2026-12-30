import { useEffect, useMemo, useState } from "react";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import { Button, Modal, Select, ToggleSwitch } from "../mooncellar-ui";
import type {
  AddAllToSteamOptions,
  AddAllToSteamResult,
  Launcher,
  SteamAccount,
} from "../types";

export function SteamBulkExportModal({
  open,
  launchers,
  steamAccounts,
  onClose,
  onDone,
  onNotify,
}: {
  open: boolean;
  launchers: Launcher[];
  steamAccounts: SteamAccount[];
  onClose: () => void;
  onDone: () => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [accountId, setAccountId] = useState("");
  const [downloadSgdb, setDownloadSgdb] = useState(true);
  const [overwriteArtwork, setOverwriteArtwork] = useState(false);
  const [skipSteamLaunchers, setSkipSteamLaunchers] = useState(true);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setAccountId(steamAccounts[0]?.id ?? "");
    setDownloadSgdb(true);
    setOverwriteArtwork(false);
    setSkipSteamLaunchers(true);
  }, [open, steamAccounts]);

  const steamLaunchersCount = useMemo(
    () => launchers.filter((l) => l.info.type.toLowerCase() === "steam").length,
    [launchers],
  );

  const exportCount = useMemo(
    () => (skipSteamLaunchers ? launchers.length - steamLaunchersCount : launchers.length),
    [launchers.length, skipSteamLaunchers, steamLaunchersCount],
  );

  const handleExportAll = async () => {
    setBusy(true);
    try {
      const options: AddAllToSteamOptions = {
        accountId: accountId || undefined,
        downloadSgdb,
        overwriteArtwork,
        skipSteamLaunchers,
      };
      const res = await invokeOrFallback<AddAllToSteamResult>(
        "add_all_launchers_to_steam",
        { options },
        () => ({
          accountId: accountId || "0",
          accountLabel: "Preview",
          added: exportCount,
          updated: 0,
          skipped: skipSteamLaunchers ? steamLaunchersCount : 0,
          artworksInstalled: 0,
          failed: [],
        }),
      );
      const failedSuffix =
        res.failed.length > 0
          ? t("steamExport.bulkResultFailedSuffix", { failed: res.failed.length })
          : "";
      onNotify(
        t("steamExport.toastTitle"),
        t("steamExport.bulkResultMsg", {
          added: res.added,
          updated: res.updated,
          account: res.accountLabel,
          artCount: res.artworksInstalled,
          failedSuffix,
        }),
      );
      onDone();
      onClose();
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      title={t("steamExport.bulkModalTitle")}
      onClose={busy ? () => {} : onClose}
      footer={
        <>
          <Button kind="ghost" onClick={onClose} disabled={busy}>
            {t("common.cancel")}
          </Button>
          <Button
            kind="accent"
            onClick={() => void handleExportAll()}
            disabled={busy || steamAccounts.length === 0 || exportCount === 0}
          >
            {busy
              ? t("common.loading")
              : t("steamExport.bulkAddBtn", { count: exportCount })}
          </Button>
        </>
      }
    >
      {steamAccounts.length === 0 ? (
        <p className="mc-caption">{t("steamExport.noAccounts")}</p>
      ) : launchers.length === 0 ? (
        <p className="mc-caption">{t("steamExport.bulkEmpty")}</p>
      ) : (
        <>
          <p className="mc-caption">
            {t("steamExport.bulkSummary", { count: exportCount })}
          </p>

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

          {steamLaunchersCount > 0 && (
            <ToggleSwitch
              label={t("steamExport.skipSteamToggle", { count: steamLaunchersCount })}
              checked={skipSteamLaunchers}
              onChange={setSkipSteamLaunchers}
            />
          )}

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

          <p className="mc-caption">{t("steamExport.bulkRestartHint")}</p>
        </>
      )}
    </Modal>
  );
}
