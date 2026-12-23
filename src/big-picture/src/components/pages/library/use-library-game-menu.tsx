import type { LibraryGame } from "@types";
import { logger } from "@renderer/logger";
import { l } from "@shared/l";
import { type ReactNode, useCallback, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { IS_DESKTOP } from "../../../constants";
import {
  buildLibraryToastOptions,
  getBigPictureGameAchievementsPath,
} from "../../../helpers";
import {
  useBigPictureToast,
  useGameAction,
  useNavigationActions,
} from "../../../hooks";
import { ConfirmationModal, DownloadGameModal } from "../../modals";
import { LibraryGameContextMenu } from "./game-context-menu";
import { useLibraryFavorite } from "./use-library-favorite";

interface MenuState {
  game: LibraryGame | null;
  visible: boolean;
  position: { x: number; y: number };
  restoreFocusId: string | null;
}

interface PendingAction {
  type: "remove-files" | "remove-from-library";
  game: LibraryGame;
  restoreFocusId: string | null;
}

interface UseLibraryGameMenuOptions {
  /** Atualiza a biblioteca (e as coleções) depois de remover algo. */
  onLibraryChanged: () => Promise<void>;
  /** Para onde o foco vai quando o item que abriu o menu deixa de existir. */
  fallbackFocusId?: string;
}

/** Jogar, baixar, favoritar e remover um jogo da biblioteca: menu de opções e janelas. */
export function useLibraryGameMenu({
  onLibraryChanged,
  fallbackFocusId,
}: UseLibraryGameMenuOptions) {
  const navigate = useNavigate();
  const { setFocus } = useNavigationActions();
  const { showSuccessToast, showErrorToast } = useBigPictureToast();
  const { favoriteLoadingGameId, toggleFavorite } =
    useLibraryFavorite(onLibraryChanged);
  const [menu, setMenu] = useState<MenuState>({
    game: null,
    visible: false,
    position: { x: 0, y: 0 },
    restoreFocusId: null,
  });
  const [downloadGame, setDownloadGame] = useState<LibraryGame | null>(null);
  const downloadRestoreFocusIdRef = useRef<string | null>(null);
  const [pending, setPending] = useState<PendingAction | null>(null);
  const [isSubmitting, setIsSubmitting] = useState(false);

  const focusLater = useCallback(
    (focusId: string | null | undefined) => {
      if (!focusId) return;

      globalThis.window.requestAnimationFrame(() => {
        setFocus(focusId);
      });
    },
    [setFocus]
  );

  const openMenu = useCallback(
    (
      game: LibraryGame,
      position: { x: number; y: number },
      restoreFocusId: string
    ) => {
      setMenu({ game, visible: true, position, restoreFocusId });
    },
    []
  );

  const closeMenu = useCallback(() => {
    setMenu((current) => ({ ...current, visible: false }));
  }, []);

  const openDownload = useCallback(
    (game: LibraryGame, restoreFocusId: string | null) => {
      downloadRestoreFocusIdRef.current = restoreFocusId;

      globalThis.window.requestAnimationFrame(() => {
        setDownloadGame(game);
      });
    },
    []
  );

  const closeDownload = useCallback(() => {
    setDownloadGame(null);
    focusLater(downloadRestoreFocusIdRef.current);
    downloadRestoreFocusIdRef.current = null;
  }, [focusLater]);

  const { runGameAction: launchFromMenu, locateExecutable } = useGameAction({
    onDownload: useCallback(
      (game: LibraryGame) => openDownload(game, menu.restoreFocusId),
      [menu.restoreFocusId, openDownload]
    ),
    onChanged: onLibraryChanged,
  });

  const openAchievements = useCallback(
    (game: LibraryGame) => navigate(getBigPictureGameAchievementsPath(game)),
    [navigate]
  );

  const requestRemoval = useCallback(
    (type: PendingAction["type"], game: LibraryGame) => {
      setPending({ type, game, restoreFocusId: menu.restoreFocusId });
    },
    [menu.restoreFocusId]
  );

  const closePending = useCallback(() => {
    focusLater(pending?.restoreFocusId);
    setPending(null);
    setIsSubmitting(false);
  }, [focusLater, pending?.restoreFocusId]);

  const confirmPending = useCallback(async () => {
    if (!pending || !IS_DESKTOP) return;

    const { game, type, restoreFocusId } = pending;
    const { electron } = globalThis.window;

    setIsSubmitting(true);

    try {
      if (
        game.download?.status === "active" ||
        game.download?.status === "extracting" ||
        game.download?.extracting
      ) {
        await electron.cancelGameDownload(game.shop, game.objectId);
      } else if (
        type === "remove-files" &&
        game.download?.status === "seeding"
      ) {
        await electron.pauseGameSeed(game.shop, game.objectId);
      }

      if (type === "remove-files") {
        await electron.deleteGameFolder(game.shop, game.objectId);
      } else {
        await electron.removeGameFromLibrary(game.shop, game.objectId);
      }

      await onLibraryChanged();

      if (type === "remove-from-library") {
        const { title, ...toastOptions } = await buildLibraryToastOptions(
          game,
          "removed"
        );
        showSuccessToast(title, toastOptions);
      }

      setPending(null);
      focusLater(
        type === "remove-from-library"
          ? fallbackFocusId
          : (restoreFocusId ?? fallbackFocusId)
      );
    } catch (error) {
      logger.error("Failed to execute library action", error);
      showErrorToast(l("Não foi possível remover agora"), {
        message: l("Feche o jogo e tente de novo."),
      });
    } finally {
      setIsSubmitting(false);
    }
  }, [
    fallbackFocusId,
    focusLater,
    onLibraryChanged,
    pending,
    showErrorToast,
    showSuccessToast,
  ]);

  const elements: ReactNode = (
    <>
      <LibraryGameContextMenu
        game={menu.game}
        visible={menu.visible}
        position={menu.position}
        restoreFocusId={menu.restoreFocusId}
        isFavoriteLoading={favoriteLoadingGameId === menu.game?.id}
        onClose={closeMenu}
        onLaunchOrDownload={(game) => launchFromMenu(game)}
        onLocateExecutable={locateExecutable}
        onToggleFavorite={toggleFavorite}
        onViewAchievements={openAchievements}
        onUninstall={(game) => requestRemoval("remove-files", game)}
        onRemoveFromLibrary={(game) =>
          requestRemoval("remove-from-library", game)
        }
      />

      {pending ? (
        <ConfirmationModal
          visible
          title={
            pending.type === "remove-files"
              ? l("Apagar os arquivos baixados?")
              : l("Remover da biblioteca?")
          }
          description={
            pending.type === "remove-files"
              ? l("Os arquivos deste jogo serão apagados do disco.")
              : l(
                  "{{title}} sai da sua biblioteca. Os arquivos baixados continuam no disco.",
                  { title: pending.game.title }
                )
          }
          confirmLabel={
            pending.type === "remove-files"
              ? l("Apagar arquivos")
              : l("Remover")
          }
          danger
          loading={isSubmitting}
          onClose={closePending}
          onConfirm={confirmPending}
        />
      ) : null}

      {downloadGame ? (
        <DownloadGameModal
          key={downloadGame.id}
          visible
          onClose={closeDownload}
          game={downloadGame}
        />
      ) : null}
    </>
  );

  return {
    elements,
    favoriteLoadingGameId,
    locateExecutable,
    menuGameId: menu.visible ? (menu.game?.id ?? null) : null,
    openDownload,
    openMenu,
    toggleFavorite,
  };
}
