import { LibraryGame } from "@types";
import { useGameCard } from "@renderer/hooks";
import { memo, useEffect, useState } from "react";
import type { MouseEvent } from "react";
import {
  ClockIcon,
  AlertFillIcon,
  TrophyIcon,
  CheckCircleFillIcon,
  CircleIcon,
} from "@renderer/components/icons";
import "./library-game-card.scss";
import { GameCoverPlaceholder } from "@renderer/components/game-cover/game-cover-placeholder";
import { logger } from "@renderer/logger";

interface LibraryGameCardProps {
  game: LibraryGame;
  onMouseEnter: () => void;
  onMouseLeave: () => void;
  onContextMenu: (
    game: LibraryGame,
    position: { x: number; y: number }
  ) => void;
  onShowTooltip?: (gameId: string) => void;
  onHideTooltip?: () => void;
  selectable?: boolean;
  selected?: boolean;
  onToggleSelect?: (game: LibraryGame) => void;
}

export const LibraryGameCard = memo(function LibraryGameCard({
  game,
  onMouseEnter,
  onMouseLeave,
  onContextMenu,
  selectable = false,
  selected = false,
  onToggleSelect,
}: Readonly<LibraryGameCardProps>) {
  const { formatPlayTime, handleCardClick, handleContextMenuClick } =
    useGameCard(game, onContextMenu);

  const handleClick = (event: MouseEvent<HTMLButtonElement>) => {
    if (selectable) {
      event.preventDefault();
      onToggleSelect?.(game);
      return;
    }

    handleCardClick();
  };

  // Capa escolhida pelo usuário > capa vertical da loja > imagem da biblioteca > ícones.
  const covers = [game.customCoverImageUrl, game.coverImageUrl, game.libraryImageUrl].filter(
    (url) => url && url.trim() !== ""
  );
  const sources = [...covers, game.customIconUrl, game.iconUrl].filter((url) => url && url.trim() !== "");

  const [fallbackIndex, setFallbackIndex] = useState(0);
  const [imageError, setImageError] = useState(false);
  // Proporção real da imagem carregada: uma imagem larga (cabeçalho da Steam, 460x215) num card
  // vertical ficava cortada/ampliada. Larga = mostrada inteira, centralizada, com ela desfocada atrás.
  const [wideCover, setWideCover] = useState(false);

  const resolveImageSource = (imageUrl: string | null | undefined): string => {
    if (!imageUrl) return "";

    const trimmedImageUrl = imageUrl.trim();
    if (!trimmedImageUrl) return "";

    if (
      trimmedImageUrl.startsWith("http://") ||
      trimmedImageUrl.startsWith("https://") ||
      trimmedImageUrl.startsWith("data:") ||
      trimmedImageUrl.startsWith("blob:")
    ) {
      return trimmedImageUrl;
    }

    if (trimmedImageUrl.startsWith("local:")) {
      const normalizedLocalPath = trimmedImageUrl
        .slice("local:".length)
        .replaceAll("\\", "/");
      return `local:${normalizedLocalPath}`;
    }

    const normalizedPath = trimmedImageUrl.replaceAll("\\", "/");
    if (/^[A-Za-z]:\//.test(normalizedPath) || normalizedPath.startsWith("/")) {
      return `local:${normalizedPath}`;
    }

    return normalizedPath;
  };

  const activeImageSource = resolveImageSource(sources[fallbackIndex]);

  const handleImageError = () => {
    logger.warn(`Image failed to load for ${game.title}`, {
      failedUrl: sources[fallbackIndex],
      level: fallbackIndex,
    });

    if (fallbackIndex < sources.length - 1) {
      setFallbackIndex((prevIndex) => prevIndex + 1);
    } else {
      setImageError(true);
    }
  };

  useEffect(() => {
    setFallbackIndex(0);
    setImageError(false);
    setWideCover(false);
  }, [game.id, game.customCoverImageUrl, game.coverImageUrl]);

  return (
    <button
      type="button"
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className={`library-game-card__wrapper${
        selectable ? " library-game-card__wrapper--selectable" : ""
      }${selected ? " library-game-card__wrapper--selected" : ""}`}
      title={game.title}
      onClick={handleClick}
      onContextMenu={handleContextMenuClick}
    >
      {selectable && (
        <div className="library-game-card__select-indicator">
          {selected ? (
            <CheckCircleFillIcon size={20} />
          ) : (
            <CircleIcon size={20} />
          )}
        </div>
      )}

      <div className="library-game-card__overlay">
        <div className="library-game-card__top-section">
          <div className="library-game-card__playtime">
            {game.hasManuallyUpdatedPlaytime ? (
              <AlertFillIcon
                size={11}
                className="library-game-card__manual-playtime"
              />
            ) : (
              <ClockIcon size={11} />
            )}
            <span className="library-game-card__playtime-long">
              {formatPlayTime(game.playTimeInMilliseconds)}
            </span>
            <span className="library-game-card__playtime-short">
              {formatPlayTime(game.playTimeInMilliseconds, true)}
            </span>
          </div>
        </div>

        {(game.achievementCount ?? 0) > 0 && (
          <div className="library-game-card__achievements">
            <div className="library-game-card__achievement-header">
              <div className="library-game-card__achievements-gap">
                <TrophyIcon
                  size={13}
                  className="library-game-card__achievement-trophy"
                />
                <span className="library-game-card__achievement-count">
                  {game.unlockedAchievementCount ?? 0} /{" "}
                  {game.achievementCount ?? 0}
                </span>
              </div>
              <span className="library-game-card__achievement-percentage">
                {Math.round(
                  ((game.unlockedAchievementCount ?? 0) /
                    (game.achievementCount ?? 1)) *
                    100
                )}
                %
              </span>
            </div>
            <div className="library-game-card__achievement-progress">
              <div
                className="library-game-card__achievement-bar"
                style={{
                  width: `${((game.unlockedAchievementCount ?? 0) / (game.achievementCount ?? 1)) * 100}%`,
                }}
              />
            </div>
          </div>
        )}
      </div>

      {imageError || !activeImageSource ? (
        <GameCoverPlaceholder
          title={game.title}
          className="library-game-card__cover-placeholder"
        />
      ) : fallbackIndex >= covers.length ? (
        // Só há o ícone (32x32 da Steam ou do .exe): esticá-lo na capa inteira deixava a imagem
        // borrada. Fica pequeno e nítido no centro, com ele mesmo desfocado de fundo.
        <span className="library-game-card__icon-cover">
          <img src={activeImageSource} alt="" aria-hidden="true" className="library-game-card__icon-cover-bg" />
          <img
            src={activeImageSource}
            alt={game.title}
            className="library-game-card__icon-cover-icon"
            loading="lazy"
            onError={handleImageError}
          />
          <strong>{game.title}</strong>
        </span>
      ) : wideCover ? (
        <span className="library-game-card__wide-cover">
          <img src={activeImageSource} alt="" aria-hidden="true" className="library-game-card__icon-cover-bg" />
          <img src={activeImageSource} alt={game.title} className="library-game-card__wide-cover-image" />
          <strong>{game.title}</strong>
        </span>
      ) : (
        <img
          src={activeImageSource}
          alt={game.title}
          className="library-game-card__game-image"
          loading="lazy"
          onError={handleImageError}
          onLoad={(event) => {
            const { naturalWidth: w, naturalHeight: h } = event.currentTarget;
            // Capa vertical tem ~2:3 (0,67). Acima de 0,9 já não é capa: mostra inteira.
            if (w && h && w / h > 0.9) setWideCover(true);
          }}
        />
      )}
    </button>
  );
});
