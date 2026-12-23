import { l } from "@shared/l";
import { sanitizeRichHtml } from "@shared";
import {
  DownloadSimpleIcon,
  FileIcon,
  HeartIcon,
  PackageIcon,
  PlayIcon,
  PlusCircleIcon,
  XCircleIcon,
} from "@phosphor-icons/react";
import type { LibraryGame, ShopDetailsWithAssets } from "@types";
import { motion } from "framer-motion";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import {
  type GameActionKind,
  getGameActionKind,
  getGameActionLabel,
  getGameBackdropSources,
  resolveImageSource,
} from "../../../../helpers";
import { useGameAction, useLiveDownloadProgress } from "../../../../hooks";
import type { FocusOverrides, FocusOverrideTarget } from "../../../../services";
import {
  Button,
  Divider,
  HorizontalFocusGroup,
  Typography,
  GameArt,
} from "../../../common";
import {
  GAME_HERO_ACTIONS_REGION_ID,
  GAME_HERO_DOWNLOAD_OPTIONS_ID,
  GAME_HERO_PRIMARY_ACTION_ID,
  GAME_HERO_TOGGLE_FAVORITE_ID,
} from "../navigation";

const ACTION_ICONS: Record<GameActionKind, ReactNode> = {
  close: <XCircleIcon size={24} />,
  play: <PlayIcon size={24} weight="fill" />,
  downloading: <DownloadSimpleIcon size={24} />,
  install: <PackageIcon size={24} />,
  locate: <FileIcon size={24} />,
  download: <DownloadSimpleIcon size={24} />,
};

export interface HeroProps {
  shopDetails: ShopDetailsWithAssets;
  game: LibraryGame | null;
  isGameRunning: boolean;
  isFavorite: boolean;
  toggleFavorite: () => void;
  onDownload: () => void;
  onGameChanged: () => Promise<void> | void;
  onAddToLibrary: () => void;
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
  onDownload,
  onGameChanged,
  onAddToLibrary,
  isAddingToLibrary,
  canAddToLibrary,
  downNavigationTarget,
  sidebarEntryTarget,
}: Readonly<HeroProps>) {
  const { runGameAction, locateExecutable } = useGameAction({
    onDownload,
    onChanged: onGameChanged,
  });
  // Com o foco nos botões, a página volta ao começo e mostra a imagem inteira.
  const shellRef = useRef<HTMLElement | null>(null);
  const getScrollAnchor = useCallback(() => shellRef.current, []);
  const liveProgress = useLiveDownloadProgress(game?.id);
  const actionKind = game ? getGameActionKind(game, isGameRunning) : "download";
  const shouldShowFavoriteButton = Boolean(game);
  const hasPrimaryAction = Boolean(game) || canAddToLibrary;
  const hasSecondaryAction = game
    ? actionKind === "download" || actionKind === "install"
    : canAddToLibrary;

  // Da esquerda para a direita, só os botões que estão na tela.
  const buttonIds = [
    hasPrimaryAction && GAME_HERO_PRIMARY_ACTION_ID,
    hasSecondaryAction && GAME_HERO_DOWNLOAD_OPTIONS_ID,
    shouldShowFavoriteButton && GAME_HERO_TOGGLE_FAVORITE_ID,
  ].filter((id): id is string => Boolean(id));
  const getNavigationOverrides = (id: string): FocusOverrides => {
    const index = buttonIds.indexOf(id);
    const previousId = buttonIds[index - 1];
    const nextId = buttonIds[index + 1];

    return {
      left: previousId
        ? { type: "item", itemId: previousId }
        : { type: "block" },
      right: nextId
        ? { type: "item", itemId: nextId }
        : (sidebarEntryTarget ?? { type: "block" }),
      down: downNavigationTarget ?? { type: "block" },
    };
  };

  // Jogo personalizado não tem página na loja: usa as artes da biblioteca.
  const heroSources = [
    ...new Set([
      ...(game ? getGameBackdropSources(game).slice(0, 1) : []),
      ...getGameBackdropSources(shopDetails.assets ?? {}),
      ...(game ? getGameBackdropSources(game) : []),
    ]),
  ];
  const logo = resolveImageSource(shopDetails.assets?.logoImageUrl);
  const [hasLogoFailed, setHasLogoFailed] = useState(false);

  useEffect(() => setHasLogoFailed(false), [logo]);

  return (
    <section ref={shellRef} className="game-page__hero-shell">
      <motion.div
        initial={{ scale: 1 }}
        animate={{
          scale: 1.03,
        }}
        transition={{
          duration: 20,
          ease: "easeInOut",
          repeat: Infinity,
          repeatType: "mirror",
        }}
        className="game-page__hero"
      >
        <GameArt sources={heroSources} />
      </motion.div>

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
          getScrollAnchor={getScrollAnchor}
        >
          {hasPrimaryAction && (
            <Button
              focusId={GAME_HERO_PRIMARY_ACTION_ID}
              focusNavigationOverrides={getNavigationOverrides(
                GAME_HERO_PRIMARY_ACTION_ID
              )}
              variant="primary"
              icon={ACTION_ICONS[actionKind]}
              onClick={() =>
                game ? void runGameAction(game, isGameRunning) : onDownload()
              }
            >
              {getGameActionLabel(actionKind, game?.download, liveProgress)}
            </Button>
          )}

          {hasSecondaryAction &&
            (game ? (
              <Button
                focusId={GAME_HERO_DOWNLOAD_OPTIONS_ID}
                focusNavigationOverrides={getNavigationOverrides(
                  GAME_HERO_DOWNLOAD_OPTIONS_ID
                )}
                variant="secondary"
                icon={<FileIcon size={24} />}
                onClick={() => void locateExecutable(game)}
              >
                {l("Escolher o .exe")}
              </Button>
            ) : (
              <Button
                focusId={GAME_HERO_DOWNLOAD_OPTIONS_ID}
                focusNavigationOverrides={getNavigationOverrides(
                  GAME_HERO_DOWNLOAD_OPTIONS_ID
                )}
                variant="secondary"
                icon={<PlusCircleIcon size={24} />}
                onClick={onAddToLibrary}
                loading={isAddingToLibrary}
              >
                {l("Adicionar à biblioteca")}
              </Button>
            ))}

          {hasPrimaryAction && shouldShowFavoriteButton && (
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
              focusNavigationOverrides={getNavigationOverrides(
                GAME_HERO_TOGGLE_FAVORITE_ID
              )}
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
