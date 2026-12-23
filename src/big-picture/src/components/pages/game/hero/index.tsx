import { l } from "@shared/l";
import { sanitizeRichHtml } from "@shared";
import {
  DownloadSimpleIcon,
  HeartIcon,
  PlayIcon,
  PlusCircleIcon,
  XCircleIcon,
} from "@phosphor-icons/react";
import type { LibraryGame, ShopDetailsWithAssets } from "@types";
import { motion } from "framer-motion";
import { useEffect, useMemo, useState } from "react";
import { resolveImageSource } from "../../../../helpers";
import {
  FocusOverrides,
  FocusOverrideTarget,
} from "src/big-picture/src/services/navigation.service";
import {
  Button,
  Divider,
  HorizontalFocusGroup,
  Typography,
} from "../../../common";
import {
  GAME_HERO_ACTIONS_REGION_ID,
  GAME_HERO_DOWNLOAD_OPTIONS_ID,
  GAME_HERO_PRIMARY_ACTION_ID,
  GAME_HERO_TOGGLE_FAVORITE_ID,
} from "../navigation";

export interface HeroProps {
  shopDetails: ShopDetailsWithAssets;
  game: LibraryGame | null;
  isGameRunning: boolean;
  isFavorite: boolean;
  toggleFavorite: () => void;
  onPlay: () => void;
  onDownload: () => void;
  onAddToLibrary: () => void;
  onOpenDownloadOptions: () => void;
  onClose: () => void;
  isAddingToLibrary: boolean;
  canAddToLibrary: boolean;
  downNavigationTarget?: FocusOverrideTarget;
  sidebarEntryTarget?: FocusOverrideTarget;
}

export function Hero({
  shopDetails,
  game,
  isGameRunning,
  isFavorite,
  toggleFavorite,
  onPlay,
  onDownload,
  onAddToLibrary,
  onOpenDownloadOptions,
  onClose,
  isAddingToLibrary,
  canAddToLibrary,
  downNavigationTarget,
  sidebarEntryTarget,
}: Readonly<HeroProps>) {
  const heroDownNavigationTarget = useMemo<FocusOverrideTarget>(
    () => downNavigationTarget ?? { type: "block" },
    [downNavigationTarget]
  );
  const hasPrimaryAction =
    isGameRunning ||
    Boolean(game?.executablePath) ||
    Boolean(game) ||
    canAddToLibrary;
  const shouldShowCatalogActions = !game && canAddToLibrary;
  const shouldShowFavoriteButton = Boolean(game);
  const lastActionRightTarget = useMemo<FocusOverrideTarget>(
    () => sidebarEntryTarget ?? { type: "block" },
    [sidebarEntryTarget]
  );
  const favoriteLeftTargetId =
    shouldShowCatalogActions && hasPrimaryAction
      ? GAME_HERO_DOWNLOAD_OPTIONS_ID
      : hasPrimaryAction
        ? GAME_HERO_PRIMARY_ACTION_ID
        : null;

  const toggleFavoriteNavigationOverrides: FocusOverrides = {
    left: favoriteLeftTargetId
      ? { type: "item", itemId: favoriteLeftTargetId }
      : { type: "block" },
    right: lastActionRightTarget,
    down: heroDownNavigationTarget,
  };

  const { primaryActionButton, downloadOptionsButton } = useMemo(() => {
    const primaryActionRightTarget = shouldShowCatalogActions
      ? {
          type: "item" as const,
          itemId: GAME_HERO_DOWNLOAD_OPTIONS_ID,
        }
      : shouldShowFavoriteButton
        ? {
            type: "item" as const,
            itemId: GAME_HERO_TOGGLE_FAVORITE_ID,
          }
        : lastActionRightTarget;
    const primaryActionNavigationOverrides: FocusOverrides = {
      left: { type: "block" },
      right: primaryActionRightTarget,
      down: heroDownNavigationTarget,
    };
    const downloadOptionsNavigationOverrides: FocusOverrides = {
      left: {
        type: "item",
        itemId: GAME_HERO_PRIMARY_ACTION_ID,
      },
      right: shouldShowFavoriteButton
        ? {
            type: "item",
            itemId: GAME_HERO_TOGGLE_FAVORITE_ID,
          }
        : lastActionRightTarget,
      down: heroDownNavigationTarget,
    };

    if (isGameRunning) {
      return {
        primaryActionButton: (
          <Button
            focusId={GAME_HERO_PRIMARY_ACTION_ID}
            focusNavigationOverrides={primaryActionNavigationOverrides}
            variant="primary"
            icon={<XCircleIcon size={24} />}
            onClick={onClose}
          >
            {l("Fechar o jogo")}
          </Button>
        ),
        downloadOptionsButton: null,
      };
    }

    if (game?.executablePath) {
      return {
        primaryActionButton: (
          <Button
            focusId={GAME_HERO_PRIMARY_ACTION_ID}
            focusNavigationOverrides={primaryActionNavigationOverrides}
            variant="primary"
            iconPosition="right"
            icon={<PlayIcon size={24} weight="fill" />}
            onClick={onPlay}
          >
            {l("Jogar")}
          </Button>
        ),
        downloadOptionsButton: null,
      };
    }

    if (game) {
      return {
        primaryActionButton: (
          <Button
            focusId={GAME_HERO_PRIMARY_ACTION_ID}
            focusNavigationOverrides={primaryActionNavigationOverrides}
            variant="primary"
            icon={<DownloadSimpleIcon size={24} />}
            onClick={onDownload}
          >
            {l("Baixar o jogo")}
          </Button>
        ),
        downloadOptionsButton: null,
      };
    }

    if (!canAddToLibrary) {
      return {
        primaryActionButton: null,
        downloadOptionsButton: null,
      };
    }

    return {
      primaryActionButton: (
        <Button
          focusId={GAME_HERO_PRIMARY_ACTION_ID}
          focusNavigationOverrides={primaryActionNavigationOverrides}
          variant="primary"
          icon={<PlusCircleIcon size={24} />}
          onClick={onAddToLibrary}
          loading={isAddingToLibrary}
        >
          {l("Adicionar à biblioteca")}
        </Button>
      ),
      downloadOptionsButton: (
        <Button
          focusId={GAME_HERO_DOWNLOAD_OPTIONS_ID}
          focusNavigationOverrides={downloadOptionsNavigationOverrides}
          variant="secondary"
          icon={<DownloadSimpleIcon size={24} />}
          onClick={onOpenDownloadOptions}
        >
          {l("Baixar o jogo")}
        </Button>
      ),
    };
  }, [
    canAddToLibrary,
    game,
    heroDownNavigationTarget,
    isAddingToLibrary,
    isGameRunning,
    onAddToLibrary,
    onClose,
    onDownload,
    onOpenDownloadOptions,
    onPlay,
    shouldShowCatalogActions,
    shouldShowFavoriteButton,
    lastActionRightTarget,
  ]);

  const heroImage = resolveImageSource(shopDetails.assets?.libraryHeroImageUrl);
  const logo = resolveImageSource(shopDetails.assets?.logoImageUrl);
  const [hasLogoFailed, setHasLogoFailed] = useState(false);

  useEffect(() => setHasLogoFailed(false), [logo]);

  return (
    <section className="game-page__hero-shell">
      <motion.div
        initial={{ scale: 1, x: 0, y: 0 }}
        animate={{
          scale: 1.1,
          x: -10,
          y: -10,
        }}
        transition={{
          duration: 20,
          ease: "easeInOut",
          repeat: Infinity,
          repeatType: "mirror",
        }}
        className="game-page__hero"
        style={{
          backgroundImage: heroImage
            ? `url(${JSON.stringify(heroImage)})`
            : undefined,
        }}
      />

      <div className="game-page__hero-overlay">
        {logo && !hasLogoFailed ? (
          <img
            src={logo}
            alt={shopDetails.assets?.title || ""}
            className="game-page__hero-logo"
            onError={() => setHasLogoFailed(true)}
          />
        ) : (
          <h1 className="game-page__hero-title">
            {shopDetails.assets?.title ?? shopDetails.name}
          </h1>
        )}

        <Typography
          className="game-page__hero-description"
          dangerouslySetInnerHTML={{
            __html: sanitizeRichHtml(shopDetails.short_description),
          }}
        />

        <HorizontalFocusGroup
          regionId={GAME_HERO_ACTIONS_REGION_ID}
          className="game-page__hero-actions"
        >
          {primaryActionButton}
          {downloadOptionsButton}

          {primaryActionButton && shouldShowFavoriteButton && (
            <div className="game-page__hero-action-divider">
              <Divider orientation="vertical" color="var(--text-secondary)" />
            </div>
          )}

          {shouldShowFavoriteButton && (
            <Button
              variant="secondary"
              size="icon"
              aria-label={
                isFavorite
                  ? l("Tirar dos favoritos")
                  : l("Adicionar aos favoritos")
              }
              onClick={() => toggleFavorite()}
              focusId={GAME_HERO_TOGGLE_FAVORITE_ID}
              focusNavigationOverrides={toggleFavoriteNavigationOverrides}
            >
              {isFavorite ? (
                <HeartIcon size={24} weight="fill" />
              ) : (
                <HeartIcon size={24} />
              )}
            </Button>
          )}
        </HorizontalFocusGroup>
      </div>
    </section>
  );
}
