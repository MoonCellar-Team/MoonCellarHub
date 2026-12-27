import { useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { useI18n } from "../lib/i18n";
import { Box, Button, Input, Modal, SectionTitle, StatusBadge } from "../mooncellar-ui";
import type { LegendGame, LegendaryStatus } from "../types";

const LEGENDARY_AUTH_URL = "https://legendary.gl/epiclogin";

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
  onOpenAuthUrl,
  onSignInWithCode,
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
  onOpenAuthUrl: () => Promise<void>;
  onSignInWithCode: (code: string) => Promise<boolean>;
  onCopy: (text: string) => void;
}) {
  const { t } = useI18n();
  const [games, setGames] = useState<LegendGame[]>([]);
  const [installDir, setInstallDir] = useState(defaultDir);
  const [infoText, setInfoText] = useState<string | null>(null);
  const [authModalOpen, setAuthModalOpen] = useState(false);
  const [authCode, setAuthCode] = useState("");

  const load = async (installed: boolean) => {
    const list = await onFetchGames(installed);
    setGames(list);
  };

  const submitAuth = async () => {
    if (!authCode.trim() || busy) return;
    const ok = await onSignInWithCode(authCode);
    if (ok) {
      setAuthCode("");
      setAuthModalOpen(false);
    }
  };

  const requiresAuthDisabled = busy || !available || !signedIn;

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
        <Button
          kind={signedIn ? "accent" : "default"}
          onClick={() => load(true)}
          disabled={busy || !available}
        >
          {t("legendary.installedGames")}
        </Button>
        <Button onClick={() => load(false)} disabled={requiresAuthDisabled}>
          {t("legendary.allLibrary")}
        </Button>
        <Button onClick={() => onAction("check_updates")} disabled={requiresAuthDisabled}>
          {t("legendary.checkUpdates")}
        </Button>
        <Button onClick={() => onAction("upload_saves")} disabled={requiresAuthDisabled}>
          {t("legendary.uploadSaves")}
        </Button>
        {!signedIn ? (
          <Button
            kind="accent"
            onClick={() => {
              setAuthCode("");
              setAuthModalOpen(true);
            }}
            disabled={busy || !available}
          >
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
                  disabled={requiresAuthDisabled}
                >
                  {t("common.install")}
                </Button>
                <Button onClick={() => onAction("update", g.appName)} disabled={requiresAuthDisabled}>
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

      <Modal
        open={authModalOpen}
        title={t("legendary.authModalTitle")}
        onClose={() => {
          if (!busy) setAuthModalOpen(false);
        }}
        footer={
          <>
            <Button kind="ghost" onClick={() => setAuthModalOpen(false)} disabled={busy}>
              {t("common.cancel")}
            </Button>
            <Button
              kind="accent"
              onClick={submitAuth}
              disabled={busy || !authCode.trim()}
            >
              {busy ? t("legendary.signingIn") : t("legendary.confirmSignIn")}
            </Button>
          </>
        }
      >
        <div className="mch-auth-step">
          <span className="mch-field-label">{t("legendary.authStep1")}</span>
          <div className="mc-row">
            <Button kind="accent" onClick={() => void onOpenAuthUrl()} disabled={busy}>
              {t("legendary.openAuthPage")}
            </Button>
          </div>
          <CodeBox value={LEGENDARY_AUTH_URL} onCopy={onCopy} />
        </div>

        <div className="mch-auth-step">
          <span className="mch-field-label">
            {t("legendary.authStep2")}
          </span>
          <Input
            value={authCode}
            onChange={setAuthCode}
            placeholder={t("legendary.authCodePlaceholder")}
          />
        </div>
      </Modal>
    </Box>
  );
}
