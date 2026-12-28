import { useEffect, useRef, useState } from "react";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import { Button, Input, Modal, Scrollbar, Segmented } from "../mooncellar-ui";
import type {
  ArtworkKind,
  ArtworkUpdateResult,
  LauncherArtwork,
  SgdbDownloadAllResult,
  SgdbGame,
  SgdbIcon,
} from "../types";

const KINDS: ArtworkKind[] = ["icon", "poster", "banner", "hero", "logo"];

export function SgdbModal({
  open,
  launcherName,
  initialKind = "poster",
  initialGameId,
  onClose,
  onArtworkUpdated,
  onGameSelected,
  onNotify,
}: {
  open: boolean;
  launcherName: string;
  initialKind?: ArtworkKind;
  initialGameId?: number;
  onClose: () => void;
  onArtworkUpdated: (name: string, artwork: LauncherArtwork, iconDataUrl?: string | null) => void;
  onGameSelected?: (gameId: number) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<ArtworkKind>(initialKind);
  const [loading, setLoading] = useState(false);
  const [games, setGames] = useState<SgdbGame[]>([]);
  const [selectedGame, setSelectedGame] = useState<SgdbGame | null>(null);
  const [assets, setAssets] = useState<SgdbIcon[]>([]);
  const reqSeqRef = useRef(0);

  const kindLabels = [
    t("artwork.icon"),
    t("artwork.poster"),
    t("artwork.banner"),
    t("artwork.hero"),
    t("artwork.logo"),
  ];

  const loadAssets = async (game: SgdbGame, targetKind: ArtworkKind) => {
    const seq = ++reqSeqRef.current;
    setSelectedGame(game);
    setLoading(true);
    try {
      const list = await invokeOrFallback<SgdbIcon[]>(
        "sgdb_assets",
        { gameId: game.id, kind: targetKind },
        () => [],
      );
      if (reqSeqRef.current === seq) {
        setAssets(list);
      }
    } catch (err) {
      if (reqSeqRef.current === seq) {
        onNotify(t("editor.sgdbErrorTitle"), String(err));
      }
    } finally {
      if (reqSeqRef.current === seq) {
        setLoading(false);
      }
    }
  };

  const search = async (rawQuery: string, targetKind: ArtworkKind) => {
    const q = rawQuery.trim();
    if (!q) return;
    setLoading(true);
    setSelectedGame(null);
    setAssets([]);
    try {
      const list = await invokeOrFallback<SgdbGame[]>("sgdb_search", { query: q }, () => []);
      setGames(list);
      if (list.length === 0) {
        onNotify("SteamGridDB", t("editor.sgdbNoGames"));
      } else {
        const preferred =
          (initialGameId ? list.find((g) => g.id === initialGameId) : undefined) ?? list[0];
        if (preferred) {
          await loadAssets(preferred, targetKind);
        }
      }
    } catch (err) {
      onNotify(t("editor.sgdbErrorTitle"), String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    const trimmed = launcherName.trim();
    setKind(initialKind);
    setQuery(trimmed);
    setGames([]);
    setSelectedGame(null);
    setAssets([]);
    if (trimmed) {
      void search(trimmed, initialKind);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, launcherName, initialKind]);

  const handleKindChange = (idx: number) => {
    const next = KINDS[idx] ?? "poster";
    setKind(next);
    if (selectedGame) {
      void loadAssets(selectedGame, next);
    }
  };

  const pickAsset = async (asset: SgdbIcon) => {
    const name = launcherName.trim();
    if (!name) {
      onNotify(t("artwork.toastTitle"), t("editor.iconEnterNameFirst"));
      return;
    }
    setLoading(true);
    try {
      const url = kind === "icon" ? asset.thumb || asset.url : asset.url || asset.thumb;
      const updated = await invokeOrFallback<ArtworkUpdateResult>(
        "set_launcher_artwork_url",
        { name, kind, url },
        () => ({ artwork: {} }),
      );
      if (selectedGame) {
        onGameSelected?.(selectedGame.id);
      }
      onArtworkUpdated(name, updated.artwork, updated.iconDataUrl);
      onNotify(
        t("artwork.toastTitle"),
        t("artwork.downloadedKind", { kind: kindLabels[KINDS.indexOf(kind)], name }),
      );
    } catch (err) {
      onNotify(t("artwork.errorTitle"), String(err));
    } finally {
      setLoading(false);
    }
  };

  const downloadAll = async () => {
    const name = launcherName.trim();
    if (!name || !selectedGame) return;
    setLoading(true);
    try {
      const res = await invokeOrFallback<SgdbDownloadAllResult>(
        "sgdb_download_all_artwork",
        { name, gameId: selectedGame.id, overwrite: true },
        () => ({ artwork: {}, downloaded: [] }),
      );
      onGameSelected?.(selectedGame.id);
      onArtworkUpdated(name, res.artwork, res.iconDataUrl);
      onNotify(
        "SteamGridDB",
        t("artwork.downloadedAllCount", { count: res.downloaded.length, name }),
      );
      onClose();
    } catch (err) {
      onNotify(t("artwork.errorTitle"), String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <Modal
      open={open}
      title={t("artwork.sgdbModalTitle")}
      size="wide"
      onClose={onClose}
      footer={
        <>
          {selectedGame && (
            <Button kind="accent" onClick={() => void downloadAll()} disabled={loading}>
              {t("artwork.downloadAllForGame")}
            </Button>
          )}
          <Button kind="ghost" onClick={onClose}>
            {t("common.close")}
          </Button>
        </>
      }
    >
      <div className="mc-row">
        <Input
          value={query}
          onChange={setQuery}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !loading) {
              e.preventDefault();
              void search(query, kind);
            }
          }}
          placeholder={t("editor.sgdbQueryPlaceholder")}
        />
        <Button kind="accent" onClick={() => void search(query, kind)} disabled={loading}>
          {loading ? t("editor.sgdbSearching") : t("editor.sgdbFind")}
        </Button>
      </div>

      {games.length > 0 && (
        <Scrollbar maxHeight={150} contentClassName="mch-list">
          {games.map((g) => (
            <div key={g.id} className="mch-list-row">
              <span className="mch-list-row__title">{g.name}</span>
              <Button
                kind={selectedGame?.id === g.id ? "accent" : "default"}
                onClick={() => void loadAssets(g, kind)}
                disabled={loading}
              >
                {t("artwork.selectGame")}
              </Button>
            </div>
          ))}
        </Scrollbar>
      )}

      {selectedGame && (
        <>
          <div className="mc-row mc-row--between">
            <span className="mc-caption">
              {t("artwork.sgdbAssetsFor", { name: selectedGame.name })}
            </span>
          </div>
          <Segmented
            items={kindLabels}
            current={Math.max(0, KINDS.indexOf(kind))}
            onChange={handleKindChange}
          />
          {loading ? (
            <div className="mch-loading-state" role="status" aria-live="polite">
              <span className="mch-spinner" aria-hidden="true" />
              <span>{t("common.loading")}</span>
            </div>
          ) : assets.length === 0 ? (
            <span className="mc-caption">{t("artwork.sgdbAssetsEmpty")}</span>
          ) : (
            <Scrollbar maxHeight={280} contentClassName={`mch-sgdb-grid mch-sgdb-grid--${kind}`}>
              {assets.map((asset) => (
                <button
                  key={asset.id}
                  type="button"
                  data-mc-focusable=""
                  className={`mch-sgdb-pick mch-sgdb-pick--${kind}`}
                  disabled={loading}
                  onClick={() => void pickAsset(asset)}
                >
                  <img src={asset.thumb || asset.url} alt="" draggable={false} loading="lazy" />
                  <span>
                    {asset.width}×{asset.height}
                  </span>
                </button>
              ))}
            </Scrollbar>
          )}
        </>
      )}
    </Modal>
  );
}
