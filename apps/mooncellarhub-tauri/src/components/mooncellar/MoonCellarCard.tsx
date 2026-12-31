import { memo } from "react";
import { useI18n } from "../../lib/i18n";
import { formatPlatformShort } from "../../lib/platforms";
import { Button } from "../../mooncellar-ui";
import type { MoonCellarGame } from "../../types";
import { mooncellarStatusLabel } from "./helpers";

export const MoonCellarCard = memo(function MoonCellarCard({
  game,
  statusKey,
  userRating,
  downloadedDir,
  onSelect,
  onOpenOnWeb,
  onCreateLauncher,
}: {
  game: MoonCellarGame;
  statusKey: string | null;
  userRating?: number | null;
  downloadedDir: string | null;
  onSelect: (game: MoonCellarGame) => void;
  onOpenOnWeb: (slug: string) => void;
  onCreateLauncher: (game: MoonCellarGame, installDir: string) => void;
}) {
  const { t } = useI18n();
  const communityRating = game.rating ?? game.averageRating;

  return (
    <div
      role="button"
      tabIndex={0}
      className="mch-mc-card"
      onClick={() => onSelect(game)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect(game);
        }
      }}
    >
      <div className="mch-mc-card__cover">
        {game.cover ? (
          <img src={game.cover} alt={game.name} loading="lazy" decoding="async" />
        ) : (
          <span className="mc-caption mch-mc-card__fallback">{game.name}</span>
        )}
        <div className="mch-mc-card__scrim" />
        <div className="mch-mc-card__top">
          <div>
            {statusKey && (
              <span className={`mch-mc-chip mch-mc-chip--${statusKey}`}>
                {mooncellarStatusLabel(statusKey, t)}
              </span>
            )}
          </div>
          <button
            type="button"
            className="mch-mc-card__ext"
            title={t("mc.openOnSiteShort")}
            aria-label={t("mc.openOnSiteShort")}
            onClick={(e) => {
              e.stopPropagation();
              onOpenOnWeb(game.slug);
            }}
          >
            ↗
          </button>
        </div>
        {(communityRating != null || userRating != null) && (
          <div className="mch-mc-card__bottom">
            <div>
              {communityRating != null && (
                <span className="mch-mc-chip">★ {communityRating.toFixed(1)}</span>
              )}
            </div>
            <div>
              {userRating != null && (
                <span className="mch-mc-chip mch-mc-chip--user-rating">★ {userRating}</span>
              )}
            </div>
          </div>
        )}
      </div>

      <div className="mch-mc-card__body">
        <div className="mch-list-row__title mch-mc-card__title" title={game.name}>
          {game.name}
        </div>
        <div className="mch-list-row__sub mch-mc-card__sub">
          {game.releaseYear && <span className="mch-mc-card__year">{game.releaseYear}</span>}
          {game.releaseYear && game.genres && game.genres.length > 0 ? " · " : ""}
          {game.genres && game.genres.length > 0
            ? game.genres.slice(0, 2).join(", ")
            : !game.releaseYear && !game.platforms?.length
              ? game.slug
              : ""}
        </div>
        {game.platforms && game.platforms.length > 0 && (
          <div className="mch-mc-platforms" title={game.platforms.join(", ")}>
            {game.platforms.slice(0, 3).map((platform) => (
              <span className="mch-mc-platform-tag" key={platform}>
                {formatPlatformShort(platform)}
              </span>
            ))}
            {game.platforms.length > 3 && (
              <span className="mch-mc-platform-tag mch-mc-platform-tag--more">
                +{game.platforms.length - 3}
              </span>
            )}
          </div>
        )}
        <div
          className="mch-mc-card__actions"
          onClick={(e) => e.stopPropagation()}
          onKeyDown={(e) => e.stopPropagation()}
        >
          <Button
            kind={downloadedDir ? "accent" : "ghost"}
            disabled={!downloadedDir}
            title={
              downloadedDir
                ? t("mc.createLauncherFromDownload")
                : t("mc.notDownloadedHint")
            }
            onClick={() => {
              if (downloadedDir) {
                onCreateLauncher(game, downloadedDir);
              }
            }}
          >
            {t("mc.createLauncherFromDownload")}
          </Button>
        </div>
      </div>
    </div>
  );
});
