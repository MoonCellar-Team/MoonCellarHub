import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { PathPicker } from "../components/PathPicker";
import { TvLegendaryView } from "../components/tv/TvLegendaryView";
import type { TvHudPrompt } from "../mooncellar-ui";
import { formatEta, formatSpeed, isActiveDownload } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { useDownloads } from "../lib/liveStore";
import {
  Box,
  Button,
  Input,
  LoadingState,
  Modal,
  ProgressBar,
  StatusBadge,
  SubTabs,
} from "../mooncellar-ui";
import type { DownloadTask, LegendGame, LegendaryStatus, LegendaryUpdateInfo } from "../types";

const LEGENDARY_AUTH_URL = "https://legendary.gl/epiclogin";
type ListTab = 0 | 1;

interface LegendaryInfoPayload {
  game?: {
    app_name?: string;
    title?: string;
    version?: string;
    cloud_saves_supported?: boolean;
    cloud_save_folder?: string | null;
    cloud_save_folder_mac?: string | null;
  };
  install?: {
    install_path?: string;
    install_size?: number;
    version?: string;
    platform?: string;
  } | null;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(idx >= 2 ? 2 : 0)} ${units[idx]}`;
}

function initialsFor(title: string): string {
  const words = title.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0] ?? ""}${words[1][0] ?? ""}`.toUpperCase();
}

export function LegendaryPage({
  available,
  status,
  signedIn,
  accountId,
  defaultDir,
  busy,
  downloads: downloadsProp,
  onFetchGames,
  onFetchInfo,
  onCheckUpdates,
  onStartDownload,
  onCancelDownload,
  onOpenDownloads,
  onCreateLauncher,
  onAction,
  onOpenPackages,
  onOpenAuthUrl,
  onSignInWithCode,
  onCopy,
  onNotify,
  tvMode = false,
  tvActionSignal = null,
  onTvHudChange,
}: {
  available: boolean;
  status: LegendaryStatus;
  signedIn: boolean;
  accountId: string | null;
  defaultDir: string;
  busy: boolean;
  downloads?: DownloadTask[];
  onFetchGames: (installed: boolean) => Promise<LegendGame[]>;
  onFetchInfo: (appName: string) => Promise<unknown>;
  onCheckUpdates: () => Promise<LegendaryUpdateInfo[]>;
  onStartDownload: (
    action: "install" | "update" | "verify" | "repair",
    game: LegendGame,
    basePath?: string,
  ) => Promise<DownloadTask | null>;
  onCancelDownload: (id: string) => Promise<void>;
  onOpenDownloads: () => void;
  onCreateLauncher: (game: LegendGame) => void;
  onAction: (kind: string, appName?: string, path?: string) => Promise<boolean>;
  onOpenPackages: () => void;
  onOpenAuthUrl: () => Promise<void>;
  onSignInWithCode: (code: string) => Promise<boolean>;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
  tvMode?: boolean;
  tvActionSignal?: { type: string; seq: number } | null;
  onTvHudChange?: (prompts: TvHudPrompt[]) => void;
}) {
  const { t } = useI18n();
  const liveDownloads = useDownloads();
  const downloads = downloadsProp ?? liveDownloads;
  const [listTab, setListTab] = useState<ListTab>(0);
  const [gamesByTab, setGamesByTab] = useState<Record<ListTab, LegendGame[] | null>>({
    0: null,
    1: null,
  });
  const [loadingTab, setLoadingTab] = useState<ListTab | null>(null);
  const [errorByTab, setErrorByTab] = useState<Record<ListTab, string | null>>({
    0: null,
    1: null,
  });
  const [installDir, setInstallDir] = useState(defaultDir);
  const [infoGame, setInfoGame] = useState<LegendGame | null>(null);
  const [infoPayload, setInfoPayload] = useState<LegendaryInfoPayload | null>(null);
  const [infoLoading, setInfoLoading] = useState(false);
  const [infoError, setInfoError] = useState<string | null>(null);
  const [infoShowJson, setInfoShowJson] = useState(false);
  const [authModalOpen, setAuthModalOpen] = useState(false);
  const [authCode, setAuthCode] = useState("");
  const [updatesByApp, setUpdatesByApp] = useState<Record<string, LegendaryUpdateInfo>>({});
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateCheckDone, setUpdateCheckDone] = useState(false);
  const requestSeqRef = useRef(0);
  const infoSeqRef = useRef(0);
  const requestedTabsRef = useRef<Record<ListTab, boolean>>({ 0: false, 1: false });
  const autoCheckedRef = useRef(false);
  const prevActiveLegendaryIdsRef = useRef<Set<string>>(new Set());
  const onFetchGamesRef = useRef(onFetchGames);
  onFetchGamesRef.current = onFetchGames;
  const onCheckUpdatesRef = useRef(onCheckUpdates);
  onCheckUpdatesRef.current = onCheckUpdates;
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;

  const runUpdateCheck = useCallback(async (silent: boolean) => {
    setCheckingUpdates(true);
    try {
      const list = await onCheckUpdatesRef.current();
      const map: Record<string, LegendaryUpdateInfo> = {};
      let availableCount = 0;
      for (const item of list) {
        map[item.appName] = item;
        if (item.updateAvailable) availableCount += 1;
      }
      setUpdatesByApp(map);
      setUpdateCheckDone(true);
      if (!silent || availableCount > 0) {
        onNotifyRef.current(
          "Legendary",
          availableCount > 0
            ? t("legendary.updatesAvailable", { count: availableCount })
            : t("legendary.upToDate"),
        );
      }
    } catch (err) {
      if (!silent) {
        onNotifyRef.current(
          "Legendary",
          t("legendary.updateCheckError", { error: String(err) }),
        );
      }
    } finally {
      setCheckingUpdates(false);
    }
  }, [t]);

  const loadTab = useCallback(async (tab: ListTab) => {
    const seq = ++requestSeqRef.current;
    requestedTabsRef.current[tab] = true;
    setLoadingTab(tab);
    setErrorByTab((prev) => (prev[tab] === null ? prev : { ...prev, [tab]: null }));
    try {
      const list = await onFetchGamesRef.current(tab === 0);
      if (requestSeqRef.current !== seq) return;
      setGamesByTab((prev) => ({ ...prev, [tab]: list }));
    } catch (err) {
      if (requestSeqRef.current !== seq) return;
      setErrorByTab((prev) => ({ ...prev, [tab]: String(err) }));
    } finally {
      if (requestSeqRef.current === seq) {
        setLoadingTab(null);
      }
    }
  }, []);

  useEffect(() => {
    if (defaultDir && !installDir) {
      setInstallDir(defaultDir);
    }
  }, [defaultDir, installDir]);

  useEffect(() => {
    if (!signedIn) {
      requestedTabsRef.current[1] = false;
      autoCheckedRef.current = false;
      setUpdatesByApp({});
      setUpdateCheckDone(false);
      setGamesByTab((prev) => (prev[1] === null ? prev : { ...prev, 1: null }));
      setErrorByTab((prev) => (prev[1] === null ? prev : { ...prev, 1: null }));
    }
  }, [signedIn]);

  useEffect(() => {
    if (!available) return;
    if (listTab === 1 && !signedIn) return;
    if (requestedTabsRef.current[listTab]) return;
    void loadTab(listTab);
  }, [available, signedIn, listTab, loadTab]);

  // Automatic update check on mount/sign-in and periodically every 15 minutes
  useEffect(() => {
    if (!available || !signedIn) return;
    if (!autoCheckedRef.current) {
      autoCheckedRef.current = true;
      void runUpdateCheck(true);
    }
    const timer = window.setInterval(() => {
      void runUpdateCheck(true);
    }, 15 * 60 * 1000);
    return () => window.clearInterval(timer);
  }, [available, signedIn, runUpdateCheck]);

  // Auto-refresh installed list & update status when any Legendary download finishes
  useEffect(() => {
    const currentActive = new Set<string>();
    let anyCompleted = false;
    for (const d of downloads) {
      if (d.kind !== "legendary") continue;
      if (isActiveDownload(d)) {
        currentActive.add(d.id);
      } else if (d.status === "completed" && prevActiveLegendaryIdsRef.current.has(d.id)) {
        anyCompleted = true;
      }
    }
    prevActiveLegendaryIdsRef.current = currentActive;
    if (anyCompleted && available) {
      requestedTabsRef.current[0] = false;
      void loadTab(0);
      if (signedIn) {
        void runUpdateCheck(true);
      }
    }
  }, [downloads, available, signedIn, loadTab, runUpdateCheck]);

  const activeTaskByApp = useMemo(() => {
    const map: Record<string, DownloadTask> = {};
    for (const d of downloads) {
      if (d.kind === "legendary" && isActiveDownload(d)) {
        map[d.gameSlug] = d;
      }
    }
    return map;
  }, [downloads]);

  const installedAppSet = useMemo(() => {
    const set = new Set<string>();
    for (const g of gamesByTab[0] ?? []) {
      set.add(g.appName);
    }
    return set;
  }, [gamesByTab]);

  const updatesAvailableCount = useMemo(
    () => Object.values(updatesByApp).filter((u) => u.updateAvailable).length,
    [updatesByApp],
  );

  const submitAuth = async () => {
    if (!authCode.trim() || busy) return;
    const ok = await onSignInWithCode(authCode);
    if (ok) {
      setAuthCode("");
      setAuthModalOpen(false);
      requestedTabsRef.current[1] = false;
      setGamesByTab((prev) => ({ ...prev, 1: null }));
    }
  };

  const runAction = async (kind: string, appName?: string, path?: string) => {
    const ok = await onAction(kind, appName, path);
    if (ok && (kind === "install" || kind === "update" || kind === "repair" || kind === "uninstall")) {
      requestedTabsRef.current[0] = false;
      if (listTab === 0) {
        void loadTab(0);
      } else {
        setGamesByTab((prev) => ({ ...prev, 0: null }));
      }
    }
  };

  const openInfoModal = async (game: LegendGame) => {
    const seq = ++infoSeqRef.current;
    setInfoGame(game);
    setInfoPayload(null);
    setInfoError(null);
    setInfoShowJson(false);
    setInfoLoading(true);
    try {
      const data = await onFetchInfo(game.appName);
      if (infoSeqRef.current !== seq) return;
      setInfoPayload((data ?? {}) as LegendaryInfoPayload);
    } catch (err) {
      if (infoSeqRef.current !== seq) return;
      setInfoError(String(err));
    } finally {
      if (infoSeqRef.current === seq) {
        setInfoLoading(false);
      }
    }
  };

  const closeInfoModal = () => {
    infoSeqRef.current += 1;
    setInfoGame(null);
    setInfoPayload(null);
    setInfoError(null);
    setInfoLoading(false);
    setInfoShowJson(false);
  };

  const requiresAuthDisabled = busy || !available || !signedIn;
  const canDownloadAuth = available && signedIn;
  const isLoadingCurrent = loadingTab === listTab;
  const currentGames = gamesByTab[listTab];
  const currentError = errorByTab[listTab];
  const canLoadCurrent = available && (listTab === 0 || signedIn);
  const tabLabels = [t("legendary.installedGames"), t("legendary.allLibrary")];

  useEffect(() => {
    if (!tvMode || !tvActionSignal) return;
    if (tvActionSignal.type === "back") {
      if (infoGame) {
        closeInfoModal();
      } else if (authModalOpen && !busy) {
        setAuthModalOpen(false);
      }
    }
  }, [tvActionSignal]);

  return (
    <>
      {tvMode ? (
        <TvLegendaryView
          available={available}
          signedIn={signedIn}
          accountId={accountId}
          busy={busy}
          listTab={listTab}
          onSelectTab={setListTab}
          installedCount={gamesByTab[0]?.length ?? null}
          libraryCount={gamesByTab[1]?.length ?? null}
          games={currentGames}
          isLoading={isLoadingCurrent}
          error={currentError}
          installedAppSet={installedAppSet}
          updatesByApp={updatesByApp}
          updatesAvailableCount={updatesAvailableCount}
          checkingUpdates={checkingUpdates}
          activeTaskByApp={activeTaskByApp}
          installDir={installDir}
          onInstallDirChange={setInstallDir}
          onRefreshList={() => void loadTab(listTab)}
          onCheckUpdates={() => void runUpdateCheck(false)}
          onUploadSaves={() => void runAction("upload_saves")}
          onOpenAuthModal={() => {
            setAuthCode("");
            setAuthModalOpen(true);
          }}
          onSignOut={() => void runAction("sign_out")}
          onOpenPackages={onOpenPackages}
          onOpenDownloads={onOpenDownloads}
          onStartDownload={(action, game, basePath) => void onStartDownload(action, game, basePath)}
          onCancelDownload={(id) => void onCancelDownload(id)}
          onCreateLauncher={onCreateLauncher}
          onOpenInfo={(game) => void openInfoModal(game)}
          onUninstall={(appName) => void runAction("uninstall", appName)}
          modalOpen={infoGame !== null || authModalOpen}
          tvActionSignal={tvActionSignal}
          onTvHudChange={onTvHudChange}
        />
      ) : (
        <Box>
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
        {available && signedIn && checkingUpdates && (
          <StatusBadge tone="accent">{t("legendary.checkingUpdates")}</StatusBadge>
        )}
        {available && signedIn && !checkingUpdates && updatesAvailableCount > 0 && (
          <StatusBadge tone="attention">
            {t("legendary.updatesAvailable", { count: updatesAvailableCount })}
          </StatusBadge>
        )}
        {available && signedIn && !checkingUpdates && updateCheckDone && updatesAvailableCount === 0 && (
          <StatusBadge tone="positive">{t("legendary.upToDate")}</StatusBadge>
        )}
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
          onClick={() => void runUpdateCheck(false)}
          disabled={!canDownloadAuth || checkingUpdates}
        >
          {checkingUpdates ? t("legendary.checkingUpdates") : t("legendary.checkUpdates")}
        </Button>
        <Button onClick={() => void runAction("upload_saves")} disabled={requiresAuthDisabled}>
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
          <Button kind="danger" onClick={() => void runAction("sign_out")} disabled={busy || !available}>
            {t("legendary.signOut")}
          </Button>
        )}
      </div>

      <div className="mch-field-col">
        <span className="mch-field-label">{t("legendary.installDirLabel")}</span>
        <PathPicker
          mode="dir"
          value={installDir}
          onChange={setInstallDir}
          placeholder="/path/to/EpicGames"
          title={t("legendary.installDirLabel")}
        />
      </div>

      {!tvMode && (
        <div className="mc-row mc-row--between">
          <SubTabs
            items={tabLabels}
            current={listTab}
            onChange={(idx) => setListTab(idx as ListTab)}
            ariaLabel="Legendary"
          />
          <Button
            onClick={() => void loadTab(listTab)}
            disabled={busy || !canLoadCurrent || isLoadingCurrent}
          >
            {isLoadingCurrent ? t("common.loading") : t("legendary.refreshList")}
          </Button>
        </div>
      )}

      {isLoadingCurrent ? (
        <LoadingState
          label={listTab === 0 ? t("legendary.loadingInstalled") : t("legendary.loadingLibrary")}
        />
      ) : listTab === 1 && !signedIn ? (
        <div className="mc-row mc-row--between">
          <p className="mc-caption">{t("legendary.signInToViewLibrary")}</p>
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
        </div>
      ) : currentError ? (
        <p className="mc-caption">{t("legendary.loadError", { error: currentError })}</p>
      ) : currentGames && currentGames.length === 0 ? (
        <p className="mc-caption">
          {listTab === 0 ? t("legendary.emptyInstalled") : t("legendary.emptyLibrary")}
        </p>
      ) : currentGames && currentGames.length > 0 ? (
        <div className="mch-list">
          {currentGames.map((g) => {
            const isInstalled = listTab === 0 || installedAppSet.has(g.appName);
            const updateInfo = updatesByApp[g.appName];
            const hasUpdate = Boolean(updateInfo?.updateAvailable);
            const activeTask = activeTaskByApp[g.appName];
            const activePct = activeTask
              ? Math.round(Math.max(0, Math.min(1, activeTask.progress)) * 1000) / 10
              : 0;
            return (
              <div
                key={g.appName}
                className="mch-list-row"
                style={{
                  flexDirection: "column",
                  flexWrap: "nowrap",
                  alignItems: "stretch",
                  gap: "var(--gap-x3)",
                }}
              >
                <div
                  className="mc-row mc-row--between"
                  style={{ width: "100%", gap: "var(--gap-x3)", flexWrap: "wrap" }}
                >
                  <div className="mch-game-lead">
                    <div className="mch-game-thumb">
                      {g.bannerUrl || g.posterUrl ? (
                        <img
                          src={g.bannerUrl ?? g.posterUrl ?? ""}
                          alt=""
                          loading="lazy"
                          decoding="async"
                        />
                      ) : (
                        <span>{initialsFor(g.appTitle)}</span>
                      )}
                    </div>
                    <div className="mch-list-row__main">
                      <div className="mc-row" style={{ gap: "var(--gap-x2)", flexWrap: "wrap" }}>
                        <span className="mch-list-row__title">{g.appTitle}</span>
                        {hasUpdate && (
                          <StatusBadge tone="attention">
                            {updateInfo?.availableVersion
                              ? t("legendary.updateBadge", { version: updateInfo.availableVersion })
                              : t("legendary.updateAvailableShort")}
                          </StatusBadge>
                        )}
                        {listTab === 1 && isInstalled && (
                          <StatusBadge tone="positive">{t("legendary.installedBadge")}</StatusBadge>
                        )}
                      </div>
                      <span className="mch-list-row__sub">
                        {g.appName}
                        {updateInfo?.installedVersion ? ` · v${updateInfo.installedVersion}` : ""}
                      </span>
                    </div>
                  </div>
                  <div className="mc-row">
                    {activeTask ? (
                      <>
                        <Button kind="ghost" onClick={onOpenDownloads}>
                          {t("legendary.openDownloads")}
                        </Button>
                        <Button
                          kind="danger"
                          onClick={() => void onCancelDownload(activeTask.id)}
                        >
                          {t("downloads.cancel")}
                        </Button>
                      </>
                    ) : isInstalled ? (
                      <>
                        <Button
                          kind={hasUpdate ? undefined : "accent"}
                          onClick={() => onCreateLauncher(g)}
                        >
                          {t("legendary.createLauncher")}
                        </Button>
                        <Button
                          kind={hasUpdate ? "accent" : undefined}
                          onClick={() => void onStartDownload("update", g)}
                          disabled={!canDownloadAuth}
                        >
                          {t("common.update")}
                        </Button>
                        <Button
                          onClick={() => void onStartDownload("verify", g)}
                          disabled={!available}
                        >
                          {t("legendary.verify")}
                        </Button>
                        <Button onClick={() => void openInfoModal(g)}>
                          {t("legendary.info")}
                        </Button>
                        <Button
                          kind="danger"
                          onClick={() => void runAction("uninstall", g.appName)}
                          disabled={busy}
                        >
                          {t("common.delete")}
                        </Button>
                      </>
                    ) : (
                      <>
                        <Button
                          kind="accent"
                          onClick={() =>
                            void onStartDownload("install", g, installDir.trim() || undefined)
                          }
                          disabled={!canDownloadAuth}
                        >
                          {t("common.install")}
                        </Button>
                        <Button onClick={() => void openInfoModal(g)}>
                          {t("legendary.info")}
                        </Button>
                      </>
                    )}
                  </div>
                </div>
                {activeTask && (
                  <div style={{ display: "flex", flexDirection: "column", gap: "var(--gap-x2)" }}>
                    <ProgressBar fraction={activeTask.progress} />
                    <div className="mc-row mc-row--between">
                      <span className="mc-caption">
                        {activeTask.releaseTitle} · {activePct.toFixed(1)}%
                      </span>
                      <span className="mc-caption">
                        {activeTask.speedBps > 0 ? formatSpeed(activeTask.speedBps) : ""}
                        {activeTask.etaSecs !== null && activeTask.etaSecs !== undefined
                          ? `${activeTask.speedBps > 0 ? " · " : ""}ETA ${formatEta(activeTask.etaSecs)}`
                          : ""}
                      </span>
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      ) : null}
        </Box>
      )}

      <Modal
        open={infoGame !== null}
        size="wide"
        title={infoGame ? infoGame.appTitle : t("legendary.gameInfoTitle")}
        onClose={closeInfoModal}
        footer={
          <>
            {infoPayload && (
              <Button kind="ghost" onClick={() => setInfoShowJson((v) => !v)}>
                {infoShowJson ? t("legendary.hideRawJson") : t("legendary.showRawJson")}
              </Button>
            )}
            <Button kind="accent" onClick={closeInfoModal}>
              {t("common.close")}
            </Button>
          </>
        }
      >
        {infoGame && (infoGame.bannerUrl || infoGame.posterUrl) && (
          <div className="mch-info-banner">
            <img
              src={infoGame.bannerUrl ?? infoGame.posterUrl ?? ""}
              alt={infoGame.appTitle}
              loading="lazy"
              decoding="async"
            />
          </div>
        )}

        {infoLoading ? (
          <LoadingState label={t("legendary.loadingInfo")} />
        ) : infoError ? (
          <p className="mc-caption">{t("legendary.infoError", { error: infoError })}</p>
        ) : infoPayload && infoGame ? (
          <>
            <div className="mch-info-grid">
              <div className="mch-info-card">
                <span className="mch-info-card__label">{t("legendary.infoAppId")}</span>
                <span className="mch-info-card__value">{infoGame.appName}</span>
              </div>
              <div className="mch-info-card">
                <span className="mch-info-card__label">{t("legendary.infoStatus")}</span>
                <span className="mch-info-card__value">
                  {infoPayload.install ? t("legendary.infoInstalled") : t("legendary.infoNotInstalled")}
                </span>
              </div>
              {(infoPayload.install?.version || infoPayload.game?.version) && (
                <div className="mch-info-card">
                  <span className="mch-info-card__label">{t("legendary.infoVersion")}</span>
                  <span className="mch-info-card__value">
                    {infoPayload.install?.version ?? infoPayload.game?.version}
                  </span>
                </div>
              )}
              {infoPayload.install?.install_size ? (
                <div className="mch-info-card">
                  <span className="mch-info-card__label">{t("legendary.infoInstallSize")}</span>
                  <span className="mch-info-card__value">
                    {formatBytes(infoPayload.install.install_size)}
                  </span>
                </div>
              ) : null}
              <div className="mch-info-card">
                <span className="mch-info-card__label">{t("legendary.infoCloudSaves")}</span>
                <span className="mch-info-card__value">
                  {infoPayload.game?.cloud_saves_supported
                    ? t("legendary.infoSupported")
                    : t("legendary.infoNotSupported")}
                </span>
              </div>
            </div>

            {infoPayload.install?.install_path && (
              <div className="mch-field-col">
                <span className="mch-field-label">{t("legendary.infoInstallPath")}</span>
                <CodeBox value={infoPayload.install.install_path} onCopy={onCopy} />
              </div>
            )}

            {infoPayload.game?.cloud_save_folder && (
              <div className="mch-field-col">
                <span className="mch-field-label">{t("legendary.infoCloudFolder")}</span>
                <CodeBox value={infoPayload.game.cloud_save_folder} onCopy={onCopy} />
              </div>
            )}

            {infoShowJson && (
              <CodeBox value={JSON.stringify(infoPayload, null, 2)} onCopy={onCopy} />
            )}
          </>
        ) : null}
      </Modal>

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
    </>
  );
}
