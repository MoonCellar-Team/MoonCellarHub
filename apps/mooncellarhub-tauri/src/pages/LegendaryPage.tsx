import { useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { useI18n } from "../lib/i18n";
import { Box, Button, Input, SectionTitle, StatusBadge } from "../mooncellar-ui";
import type { LegendGame, LegendaryStatus } from "../types";

export function LegendaryPage({
  available,
  status,
  signedIn,
  accountId,
  defaultDir,
  busy,
  onFetchGames,
  onFetchInfo,
  onAction,
  onOpenPackages,
  onCopy,
}: {
  available: boolean;
  status: LegendaryStatus;
  signedIn: boolean;
  accountId: string | null;
  defaultDir: string;
  busy: boolean;
  onFetchGames: (installed: boolean) => Promise<LegendGame[]>;
  onFetchInfo: (appName: string) => Promise<unknown>;
  onAction: (kind: string, appName?: string, path?: string) => void;
  onOpenPackages: () => void;
  onCopy: (text: string) => void;
}) {
  const { t } = useI18n();
  const [games, setGames] = useState<LegendGame[]>([]);
  const [installDir, setInstallDir] = useState(defaultDir);
  const [infoText, setInfoText] = useState<string | null>(null);

  const load = async (installed: boolean) => {
    const list = await onFetchGames(installed);
    setGames(list);
  };

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>Legendary (Epic Games)</SectionTitle>
        <div className="mc-row">
          <StatusBadge tone={available ? "positive" : "negative"}>
            {available ? t("legendary.found") : t("legendary.notInstalled")}
          </StatusBadge>
          {available && !status.inPath && (
            <StatusBadge tone="attention">{t("legendary.outsidePath")}</StatusBadge>
          )}
          <StatusBadge tone={signedIn ? "positive" : "attention"}>
            {signedIn
              ? t("legendary.signedIn", { account: accountId ?? t("legendary.active") })
              : t("legendary.notSignedIn")}
          </StatusBadge>
        </div>
      </div>

      {!available && (
        <div className="mc-row mc-row--between">
          <p className="mc-caption">
            {t("legendary.installInPackagesHint")}
          </p>
          <Button kind="ghost" onClick={onOpenPackages}>
            {t("legendary.goToPackages")}
          </Button>
        </div>
      )}

      <div className="mc-row">
        <Button kind="accent" onClick={() => load(true)} disabled={busy || !available}>
          {t("legendary.installedGames")}
        </Button>
        <Button onClick={() => load(false)} disabled={busy || !available}>
          {t("legendary.allLibrary")}
        </Button>
        <Button onClick={() => onAction("check_updates")} disabled={busy || !available}>
          {t("legendary.checkUpdates")}
        </Button>
        <Button onClick={() => onAction("upload_saves")} disabled={busy || !available}>
          {t("legendary.uploadSaves")}
        </Button>
        {!signedIn ? (
          <Button onClick={() => onAction("sign_in")} disabled={busy || !available}>
            {t("legendary.signIn")}
          </Button>
        ) : (
          <Button kind="danger" onClick={() => onAction("sign_out")} disabled={busy || !available}>
            {t("legendary.signOut")}
          </Button>
        )}
      </div>

      <div className="mch-field-col">
        <span className="mch-field-label">{t("legendary.installDirLabel")}</span>
        <Input value={installDir} onChange={setInstallDir} placeholder="/path/to/EpicGames" />
      </div>

      {games.length > 0 && (
        <div className="mch-list">
          {games.map((g) => (
            <div key={g.appName} className="mch-list-row">
              <div className="mch-list-row__main">
                <span className="mch-list-row__title">{g.appTitle}</span>
                <span className="mch-list-row__sub">{g.appName}</span>
              </div>
              <div className="mc-row">
                <Button
                  kind="accent"
                  onClick={() => onAction("install", g.appName, installDir)}
                  disabled={busy}
                >
                  {t("common.install")}
                </Button>
                <Button onClick={() => onAction("update", g.appName)} disabled={busy}>
                  {t("common.update")}
                </Button>
                <Button onClick={() => onAction("verify", g.appName)} disabled={busy}>
                  {t("legendary.verify")}
                </Button>
                <Button
                  onClick={async () => {
                    const data = await onFetchInfo(g.appName);
                    setInfoText(JSON.stringify(data, null, 2));
                  }}
                  disabled={busy}
                >
                  {t("legendary.info")}
                </Button>
                <Button kind="danger" onClick={() => onAction("uninstall", g.appName)} disabled={busy}>
                  {t("common.delete")}
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}

      {infoText && (
        <>
          <SectionTitle>{t("legendary.gameInfoTitle")}</SectionTitle>
          <CodeBox value={infoText.slice(0, 2500)} onCopy={onCopy} />
        </>
      )}
    </Box>
  );
}
