import { useEffect, useState } from "react";
import { useI18n } from "../lib/i18n";
import { formatPlatformShort } from "../lib/platforms";
import { invokeOrFallback } from "../lib/tauri";
import { Button, Input, Modal, Scrollbar, Segmented, ToggleSwitch } from "../mooncellar-ui";
import type { MoonCellarGame, MoonCellarSearchResult } from "../types";

export function MoonCellarLinkModal({
  open,
  initialQuery,
  onClose,
  onSelect,
  onNotify,
}: {
  open: boolean;
  initialQuery: string;
  onClose: () => void;
  onSelect: (game: MoonCellarGame, autoSyncArtwork: boolean) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [mode, setMode] = useState(0); // 0 = search by title, 1 = slug / ID / URL
  const [query, setQuery] = useState("");
  const [directInput, setDirectInput] = useState("");
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<MoonCellarGame[]>([]);
  const [resolved, setResolved] = useState<MoonCellarGame | null>(null);
  const [autoSyncArtwork, setAutoSyncArtwork] = useState(true);

  const runSearch = async (raw: string) => {
    const q = raw.trim();
    if (!q) return;
    setLoading(true);
    try {
      const res = await invokeOrFallback<MoonCellarSearchResult>(
        "mooncellar_search_games",
        { query: q, page: 1, take: 20 },
        () => ({ results: [], total: 0 }),
      );
      setResults(res.results);
    } catch (err) {
      onNotify("MoonCellar", String(err));
    } finally {
      setLoading(false);
    }
  };

  const runResolve = async () => {
    const input = directInput.trim();
    if (!input) return;
    setLoading(true);
    setResolved(null);
    try {
      const game = await invokeOrFallback<MoonCellarGame>(
        "mooncellar_resolve_game",
        { input },
        () => {
          throw new Error("Tauri runtime required");
        },
      );
      setResolved(game);
    } catch (err) {
      onNotify("MoonCellar", String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    const q = initialQuery.trim();
    setQuery(q);
    setDirectInput("");
    setResolved(null);
    setResults([]);
    if (q) {
      void runSearch(q);
    }
  }, [open, initialQuery]);

  return (
    <Modal
      open={open}
      title={t("mc.modalTitle")}
      size="wide"
      onClose={onClose}
      footer={
        <div className="mc-row mc-row--between" style={{ width: "100%" }}>
          <ToggleSwitch
            label={t("mc.autoSyncArtwork")}
            checked={autoSyncArtwork}
            onChange={setAutoSyncArtwork}
          />
          <Button kind="ghost" onClick={onClose}>
            {t("common.close")}
          </Button>
        </div>
      }
    >
      <div style={{ display: "flex", flexDirection: "column", gap: "var(--gap-x3)" }}>
        <Segmented
          items={[t("mc.searchTab"), t("mc.directTab")]}
          current={mode}
          onChange={setMode}
        />

        {mode === 0 ? (
          <>
            <div className="mc-row">
              <Input
                value={query}
                onChange={setQuery}
                placeholder={t("mc.searchPlaceholder")}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void runSearch(query);
                }}
              />
              <Button
                kind="accent"
                disabled={loading || !query.trim()}
                onClick={() => void runSearch(query)}
              >
                {t("mc.searchAction")}
              </Button>
            </div>
            <Scrollbar maxHeight={360}>
              <div className="mch-list">
                {results.length === 0 && !loading && (
                  <p className="mc-caption">{t("mc.noGamesFound")}</p>
                )}
                {results.map((game) => (
                  <div className="mch-list-row" key={game.id}>
                    {game.cover && (
                      <img
                        src={game.cover}
                        alt=""
                        loading="lazy"
                        decoding="async"
                        style={{
                          width: 40,
                          height: 54,
                          objectFit: "cover",
                          borderRadius: 6,
                          flexShrink: 0,
                        }}
                      />
                    )}
                    <div className="mch-list-row__main">
                      <span className="mch-list-row__title">
                        {game.name}
                        {game.releaseYear && (
                          <span className="mch-mc-card__year"> ({game.releaseYear})</span>
                        )}
                      </span>
                      <span className="mch-list-row__sub">
                        {game.slug} · {game.id}
                      </span>
                      {game.platforms && game.platforms.length > 0 && (
                        <div
                          className="mch-mc-platforms"
                          title={game.platforms.join(", ")}
                        >
                          {game.platforms.slice(0, 5).map((platform) => (
                            <span className="mch-mc-platform-tag" key={platform}>
                              {formatPlatformShort(platform)}
                            </span>
                          ))}
                          {game.platforms.length > 5 && (
                            <span className="mch-mc-platform-tag mch-mc-platform-tag--more">
                              +{game.platforms.length - 5}
                            </span>
                          )}
                        </div>
                      )}
                    </div>
                    <Button
                      kind="accent"
                      onClick={() => {
                        onSelect(game, autoSyncArtwork);
                        onClose();
                      }}
                    >
                      {t("mc.selectAndLink")}
                    </Button>
                  </div>
                ))}
              </div>
            </Scrollbar>
          </>
        ) : (
          <>
            <div className="mc-row">
              <Input
                value={directInput}
                onChange={setDirectInput}
                placeholder={t("mc.directPlaceholder")}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void runResolve();
                }}
              />
              <Button
                kind="accent"
                disabled={loading || !directInput.trim()}
                onClick={() => void runResolve()}
              >
                {t("mc.resolve")}
              </Button>
            </div>
            {resolved && (
              <div className="mch-list-row">
                {resolved.cover && (
                  <img
                    src={resolved.cover}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    style={{
                      width: 48,
                      height: 64,
                      objectFit: "cover",
                      borderRadius: 6,
                      flexShrink: 0,
                    }}
                  />
                )}
                <div className="mch-list-row__main">
                  <span className="mch-list-row__title">
                    {resolved.name}
                    {resolved.releaseYear && (
                      <span className="mch-mc-card__year"> ({resolved.releaseYear})</span>
                    )}
                  </span>
                  <span className="mch-list-row__sub">
                    {resolved.slug} · {resolved.id}
                  </span>
                  {resolved.platforms && resolved.platforms.length > 0 && (
                    <div
                      className="mch-mc-platforms"
                      title={resolved.platforms.join(", ")}
                    >
                      {resolved.platforms.slice(0, 6).map((platform) => (
                        <span className="mch-mc-platform-tag" key={platform}>
                          {formatPlatformShort(platform)}
                        </span>
                      ))}
                      {resolved.platforms.length > 6 && (
                        <span className="mch-mc-platform-tag mch-mc-platform-tag--more">
                          +{resolved.platforms.length - 6}
                        </span>
                      )}
                    </div>
                  )}
                </div>
                <Button
                  kind="accent"
                  onClick={() => {
                    onSelect(resolved, autoSyncArtwork);
                    onClose();
                  }}
                >
                  {t("mc.selectAndLink")}
                </Button>
              </div>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
