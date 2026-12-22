import {
  ChevronDownIcon,
  DownloadIcon,
  GearIcon,
  HeartFillIcon,
  HeartIcon,
  PlayIcon,
  PlusCircleIcon,
} from "@renderer/components/icons";
import { Button } from "@renderer/components";
import { XCircle } from "lucide-react";
import { useDownload, useLibrary, useToast } from "@renderer/hooks";
import { useContext, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { gameDetailsContext } from "@renderer/context";

import "./hero-panel-actions.scss";
import { GameVersionsMenu } from "./game-versions-menu";
import { useEffect } from "react";
import { l } from "@shared/l";

/**
 * Medusa: as ações da página do jogo ficam numa barra no estilo das bibliotecas de PC — a ação
 * principal (Jogar / Baixar / Fechar) à esquerda, em destaque, e as secundárias (favoritar,
 * opções) à direita. `slot` escolhe qual grupo renderizar.
 */
export function HeroPanelActions({ slot = "all" }: Readonly<{ slot?: "primary" | "secondary" | "all" }> = {}) {
  const [toggleLibraryGameDisabled, setToggleLibraryGameDisabled] =
    useState(false);
  const [versionsOpen, setVersionsOpen] = useState(false);
  const playSplitRef = useRef<HTMLDivElement>(null);

  const { isGameDeleting } = useDownload();

  const {
    game,
    repacks,
    isGameRunning,
    shop,
    objectId,
    gameTitle,
    setShowGameOptionsModal,
    setGameOptionsInitialCategory,
    setShowRepacksModal,
    setRepacksMode,
    updateGame,
    selectGameExecutable,
    isTransferring,
    transferProgress,
  } = useContext(gameDetailsContext);

  const { lastPacket } = useDownload();

  const isGameDownloading =
    game?.download?.status === "active" && lastPacket?.gameId === game?.id;

  const { updateLibrary } = useLibrary();

  const { showSuccessToast } = useToast();

  const { t } = useTranslation("game_details");

  useEffect(() => {
    const onFavoriteToggled = () => {
      updateLibrary();
      updateGame();
    };

    const onGameRemoved = () => {
      updateLibrary();
      updateGame();
    };

    const onFilesRemoved = () => {
      updateLibrary();
      updateGame();
    };

    window.addEventListener(
      "hydra:game-favorite-toggled",
      onFavoriteToggled as EventListener
    );
    window.addEventListener(
      "hydra:game-removed-from-library",
      onGameRemoved as EventListener
    );
    window.addEventListener(
      "hydra:game-files-removed",
      onFilesRemoved as EventListener
    );

    return () => {
      window.removeEventListener(
        "hydra:game-favorite-toggled",
        onFavoriteToggled as EventListener
      );
      window.removeEventListener(
        "hydra:game-removed-from-library",
        onGameRemoved as EventListener
      );
      window.removeEventListener(
        "hydra:game-files-removed",
        onFilesRemoved as EventListener
      );
    };
  }, [updateLibrary, updateGame]);

  const addGameToLibrary = async () => {
    setToggleLibraryGameDisabled(true);

    try {
      await window.electron.addGameToLibrary(shop, objectId!, gameTitle);

      updateLibrary();
      updateGame();
    } finally {
      setToggleLibraryGameDisabled(false);
    }
  };

  const toggleGameFavorite = async () => {
    setToggleLibraryGameDisabled(true);

    try {
      if (game?.favorite && objectId) {
        await window.electron
          .removeGameFromFavorites(shop, objectId)
          .then(() => {
            showSuccessToast(t("game_removed_from_favorites"));
          });
      } else {
        if (!objectId) return;

        await window.electron.addGameToFavorites(shop, objectId).then(() => {
          showSuccessToast(t("game_added_to_favorites"));
        });
      }

      updateLibrary();
      updateGame();
    } finally {
      setToggleLibraryGameDisabled(false);
    }
  };

  const openGame = async () => {
    if (game) {
      if (game.executablePath) {
        window.electron.openGame(
          game.shop,
          game.objectId,
          game.executablePath,
          game.launchOptions
        );
        return;
      }

      const gameExecutablePath = await selectGameExecutable();
      if (gameExecutablePath)
        window.electron.openGame(
          game.shop,
          game.objectId,
          gameExecutablePath,
          game.launchOptions
        );
    }
  };

  const closeGame = () => {
    if (game) window.electron.closeGame(game.shop, game.objectId);
  };

  const deleting = game ? isGameDeleting(game?.id) : false;

  const addGameToLibraryButton = (
    <Button
      theme="outline"
      disabled={toggleLibraryGameDisabled}
      onClick={addGameToLibrary}
      className="hero-panel-actions__action"
    >
      <PlusCircleIcon />
      {t("add_to_library")}
    </Button>
  );

  const showDownloadOptionsButton = (
    <Button
      onClick={() => setShowRepacksModal(true)}
      theme="outline"
      disabled={deleting}
      className="hero-panel-actions__action"
    >
      {t("open_download_options")}
    </Button>
  );

  const gameActionButton = () => {
    if (isTransferring) {
      const percent = Math.round(transferProgress * 100);
      return (
        <Button
          theme="outline"
          className="hero-panel-actions__action"
          onClick={() => {
            setGameOptionsInitialCategory("locations");
            setShowGameOptionsModal(true);
          }}
        >
          Transferring {percent}%
        </Button>
      );
    }

    if (isGameRunning) {
      return (
        <Button
          onClick={closeGame}
          theme="outline"
          disabled={deleting}
          className="hero-panel-actions__action"
        >
          <XCircle size={18} />
          {t("close")}
        </Button>
      );
    }

    if (game?.executablePath) {
      // Jogar + seta: a seta abre o menu de versões do jogo (mesma entrada na biblioteca).
      return (
        <div className="play-split" ref={playSplitRef}>
          <Button
            onClick={openGame}
            theme="primary"
            disabled={deleting || isGameRunning}
            className="hero-panel-actions__action hero-panel-actions__action--primary"
          >
            <PlayIcon />
            {t("play")}
          </Button>
          <button
            type="button"
            className="play-split__toggle"
            onClick={() => setVersionsOpen((value) => !value)}
            disabled={deleting}
            aria-haspopup="dialog"
            aria-expanded={versionsOpen}
            title={l("Versões do jogo")}
          >
            <ChevronDownIcon size={16} />
          </button>
          {versionsOpen && (
            <GameVersionsMenu
              shop={game.shop}
              objectId={game.objectId}
              anchor={playSplitRef.current}
              onClose={() => setVersionsOpen(false)}
              onDownloadVersion={() => {
                setRepacksMode("version");
                setShowRepacksModal(true);
              }}
              onChanged={() => {
                updateGame();
                updateLibrary();
              }}
            />
          )}
        </div>
      );
    }

    return (
      <Button
        onClick={() => setShowRepacksModal(true)}
        theme="primary"
        disabled={isGameDownloading || repacks.length === 0}
        className="hero-panel-actions__action hero-panel-actions__action--primary"
      >
        <DownloadIcon />
        {t("download")}
      </Button>
    );
  };

  if (repacks.length && !game) {
    if (slot === "primary") {
      return (
        <Button
          onClick={() => setShowRepacksModal(true)}
          theme="primary"
          disabled={deleting}
          className="hero-panel-actions__action hero-panel-actions__action--primary"
        >
          <DownloadIcon />
          {t("open_download_options")}
        </Button>
      );
    }
    if (slot === "secondary") return addGameToLibraryButton;
    return (
      <>
        {addGameToLibraryButton}
        {showDownloadOptionsButton}
      </>
    );
  }

  if (game) {
    const secondary = (
      <>
        <Button
          onClick={toggleGameFavorite}
          theme="outline"
          disabled={deleting}
          className="hero-panel-actions__action hero-panel-actions__action--icon"
          title={game.favorite ? t("remove_from_favorites", { defaultValue: l("Remover dos favoritos") }) : t("add_to_favorites", { defaultValue: l("Favoritar") })}
        >
          {game.favorite ? <HeartFillIcon /> : <HeartIcon />}
        </Button>

        <Button
          onClick={() => {
            setGameOptionsInitialCategory("general");
            setShowGameOptionsModal(true);
          }}
          theme="outline"
          disabled={deleting}
          className="hero-panel-actions__action"
        >
          <GearIcon />
          {t("options")}
        </Button>
      </>
    );

    if (slot === "primary") return gameActionButton();
    if (slot === "secondary") return secondary;

    return (
      <div className="hero-panel-actions__container">
        {gameActionButton()}
        <div className="hero-panel-actions__separator" />
        {secondary}
      </div>
    );
  }

  if (slot === "secondary") return null;
  if (slot === "primary") {
    return (
      <Button
        theme="primary"
        disabled={toggleLibraryGameDisabled}
        onClick={addGameToLibrary}
        className="hero-panel-actions__action hero-panel-actions__action--primary"
      >
        <PlusCircleIcon />
        {t("add_to_library")}
      </Button>
    );
  }
  return addGameToLibraryButton;
}
