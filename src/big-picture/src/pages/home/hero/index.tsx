import { l } from "@shared/l";
import {
  DownloadSimpleIcon,
  PlayIcon,
  PlusCircleIcon,
} from "@phosphor-icons/react";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { TrendingGame } from "@types";
import { DownloadGameModal } from "../../../components/modals";
import { useNavigate } from "react-router-dom";
import cn from "classnames";
import {
  AnimatedHeroImage,
  Button,
  HorizontalFocusGroup,
} from "../../../components";
import { useLibraryLaunchGame } from "../../../components/pages/library/use-library-launch-game";
import { useHeroBackgroundLayers } from "../../../components/pages/library/hero/use-hero-background-layers";
import {
  buildLibraryToastOptions,
  getBigPictureGameDetailsPath,
  getItemFocusTarget,
  getGameActionKind,
  getGameActionLabel,
} from "../../../helpers";
import { useBigPictureToast, useLibraryGameState } from "../../../hooks";
import type { FocusOverrideTarget, FocusOverrides } from "../../../services";
import {
  HOME_HERO_ACTIONS_REGION_ID,
  HOME_HERO_ADD_TO_LIBRARY_ID,
  HOME_HERO_DOWNLOAD_ID,
  HOME_HERO_OPEN_GAME_PAGE_ID,
} from "../navigation";

import "./styles.scss";

interface HomePageHeroProps {
  featuredGame: TrendingGame | null;
  downNavigationTarget?: FocusOverrideTarget;
  upNavigationTarget?: FocusOverrideTarget;
}

export function HomePageHero({
  featuredGame,
  downNavigationTarget,
  upNavigationTarget,
}: Readonly<HomePageHeroProps>) {
  const navigate = useNavigate();
  const heroRef = useRef<HTMLElement | null>(null);
  const getScrollAnchor = useCallback(() => heroRef.current, []);
  const { showSuccessToast } = useBigPictureToast();
  const { updateLibrary, ...gameState } = useLibraryGameState(
    featuredGame?.shop,
    featuredGame?.objectId
  );
  const launchGame = useLibraryLaunchGame(
    useCallback(() => {
      setIsDownloadingGame(true);
    }, [])
  );
  const [isAddingToLibrary, setIsAddingToLibrary] = useState(false);
  const [shouldShowLogoFallback, setShouldShowLogoFallback] = useState(false);
  const { backgroundLayers, getLayerEventHandlers } = useHeroBackgroundLayers(
    featuredGame?.libraryHeroImageUrl
  );
  const isInLibrary = gameState.isInLibrary;
  const secondActionFocusId = isInLibrary
    ? HOME_HERO_DOWNLOAD_ID
    : HOME_HERO_ADD_TO_LIBRARY_ID;
  const [isDownloadingGame, setIsDownloadingGame] = useState(false);
  useEffect(() => {
    updateLibrary();
  }, [updateLibrary]);

  useEffect(() => {
    setShouldShowLogoFallback(false);
  }, [featuredGame?.logoImageUrl]);

  const openGamePage = () => {
    if (!featuredGame) return;
    navigate(
      getBigPictureGameDetailsPath({
        shop: featuredGame.shop,
        objectId: featuredGame.objectId,
        title: featuredGame.title,
      })
    );
  };

  const handleDownloadOrPlayClick = async () => {
    if (!gameState.libraryGame) {
      setIsDownloadingGame(true);
      return;
    }
    await launchGame(gameState.libraryGame);
  };

  const handleAddToLibrary = async () => {
    if (!featuredGame || isInLibrary || isAddingToLibrary) return;

    setIsAddingToLibrary(true);

    try {
      await globalThis.window.electron.addGameToLibrary(
        featuredGame.shop,
        featuredGame.objectId,
        featuredGame.title
      );
      await updateLibrary();

      const { title, ...toastOptions } = await buildLibraryToastOptions(
        featuredGame,
        "added"
      );
      showSuccessToast(title, toastOptions);
    } finally {
      setIsAddingToLibrary(false);
    }
  };

  const handleDownloadGameModalClose = () => {
    setIsDownloadingGame(false);
  };

  if (!featuredGame) return null;

  const heroDownNavigationTarget: FocusOverrideTarget =
    downNavigationTarget ?? {
      type: "block",
    };
  const heroUpNavigationTarget: FocusOverrideTarget = upNavigationTarget ?? {
    type: "block",
  };

  const addToLibraryNavigationOverrides: FocusOverrides = {
    left: getItemFocusTarget(HOME_HERO_OPEN_GAME_PAGE_ID),
    right: {
      type: "block",
    },
    up: heroUpNavigationTarget,
    down: heroDownNavigationTarget,
  };

  const downloadOrPlayNavigationOverrides: FocusOverrides = {
    left: getItemFocusTarget(HOME_HERO_OPEN_GAME_PAGE_ID),
    right: {
      type: "block",
    },
    up: heroUpNavigationTarget,
    down: heroDownNavigationTarget,
  };

  const openGamePageNavigationOverrides: FocusOverrides = {
    left: { type: "block" },
    right: getItemFocusTarget(secondActionFocusId),
    up: heroUpNavigationTarget,
    down: heroDownNavigationTarget,
  };

  let heroSecondaryAction: ReactNode;
  if (isInLibrary) {
    if (gameState.hasExecutable) {
      heroSecondaryAction = (
        <Button
          focusId={HOME_HERO_DOWNLOAD_ID}
          focusNavigationOverrides={downloadOrPlayNavigationOverrides}
          icon={<PlayIcon size={24} weight="fill" />}
          onClick={handleDownloadOrPlayClick}
          size="large"
          variant="primary"
        >
          {l("Jogar")}
        </Button>
      );
    } else {
      heroSecondaryAction = (
        <Button
          focusId={HOME_HERO_DOWNLOAD_ID}
          focusNavigationOverrides={downloadOrPlayNavigationOverrides}
          icon={<DownloadSimpleIcon size={24} />}
          onClick={handleDownloadOrPlayClick}
          size="large"
          variant="primary"
        >
          {gameState.libraryGame &&
            getGameActionLabel(
              getGameActionKind(gameState.libraryGame),
              gameState.libraryGame.download
            )}
        </Button>
      );
    }
  } else {
    heroSecondaryAction = (
      <Button
        focusId={HOME_HERO_ADD_TO_LIBRARY_ID}
        focusNavigationOverrides={addToLibraryNavigationOverrides}
        icon={<PlusCircleIcon size={24} />}
        onClick={handleAddToLibrary}
        loading={isAddingToLibrary}
        size="large"
        variant="secondary"
      >
        {l("Adicionar à biblioteca")}
      </Button>
    );
  }

  return (
    <section
      ref={heroRef}
      className="home-page-hero"
      aria-label={featuredGame.title}
    >
      {backgroundLayers.map((layer) => {
        const layerHandlers = getLayerEventHandlers(layer);

        return (
          <div
            key={layer.key}
            className={cn(
              `home-page-hero__bg-layer home-page-hero__bg-layer--${layer.role}`,
              layer.isVisible && "home-page-hero__bg-layer--visible"
            )}
            onTransitionEnd={layerHandlers.onTransitionEnd}
          >
            <AnimatedHeroImage
              className="home-page-hero__bg"
              imageUrl={layer.imageUrl}
              onLoad={layerHandlers.onLoad}
              onError={layerHandlers.onError}
            />
          </div>
        );
      })}

      <div className="home-page-hero__overlay" />

      <div className="home-page-hero__content">
        <div className="home-page-hero__main">
          <div className="home-page-hero__logo">
            {featuredGame.logoImageUrl && !shouldShowLogoFallback ? (
              <img
                src={featuredGame.logoImageUrl}
                alt={featuredGame.title}
                className="home-page-hero__logo-image"
                onError={() => setShouldShowLogoFallback(true)}
              />
            ) : (
              <span className="home-page-hero__logo-fallback">
                {featuredGame.title}
              </span>
            )}
          </div>

          {featuredGame.description && (
            <p className="home-page-hero__description">
              {featuredGame.description}
            </p>
          )}

          <HorizontalFocusGroup
            className="home-page-hero__actions"
            regionId={HOME_HERO_ACTIONS_REGION_ID}
            getScrollAnchor={getScrollAnchor}
          >
            <Button
              focusId={HOME_HERO_OPEN_GAME_PAGE_ID}
              focusNavigationOverrides={openGamePageNavigationOverrides}
              onClick={openGamePage}
              size="large"
              variant="primary"
            >
              {l("Página do jogo")}
            </Button>

            {heroSecondaryAction}
          </HorizontalFocusGroup>
        </div>
      </div>

      <DownloadGameModal
        visible={isDownloadingGame}
        onClose={handleDownloadGameModalClose}
        game={featuredGame}
      />
    </section>
  );
}
