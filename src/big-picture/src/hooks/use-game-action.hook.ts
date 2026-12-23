import { logger } from "@renderer/logger";
import { l } from "@shared/l";
import type { LibraryGame } from "@types";
import { useCallback } from "react";
import { useNavigate } from "react-router-dom";
import { IS_DESKTOP } from "../constants";
import { getGameActionKind } from "../helpers/game-action";
import { useBigPictureDownloadsStore } from "../stores";
import { useBigPictureToast } from "./use-big-picture-toast.hook";

interface UseGameActionOptions {
  onDownload: (game: LibraryGame) => void;
  onChanged?: () => Promise<void> | void;
}

/** Progresso do download em andamento, de 0 a 1, ou undefined quando não há. */
export function useLiveDownloadProgress(gameId?: string | null) {
  return useBigPictureDownloadsStore((state) =>
    gameId && state.lastPacket?.gameId === gameId
      ? state.lastPacket.progress
      : undefined
  );
}

/** Botão principal do jogo: jogar, fechar, baixar, acompanhar o download ou instalar. */
export function useGameAction({ onDownload, onChanged }: UseGameActionOptions) {
  const navigate = useNavigate();
  const { showErrorToast } = useBigPictureToast();

  const locateExecutable = useCallback(
    async (game: LibraryGame) => {
      if (!IS_DESKTOP) return;

      try {
        const { electron } = globalThis.window;
        const { filePaths } = await electron.showOpenDialog({
          properties: ["openFile"],
          defaultPath: game.download?.downloadPath || undefined,
          filters: [{ name: l("Jogo"), extensions: ["exe", "lnk"] }],
        });
        const executable = filePaths?.[0];
        if (!executable) return;

        await electron.updateExecutablePath(
          game.shop,
          game.objectId,
          executable
        );
        await onChanged?.();
        globalThis.window.dispatchEvent(new Event("library-update"));
      } catch (error) {
        logger.error("Failed to set the game executable", error);
        showErrorToast(l("Não foi possível usar este arquivo"), {
          message: l("Escolha o .exe que abre o jogo e tente de novo."),
        });
      }
    },
    [onChanged, showErrorToast]
  );

  const install = useCallback(
    async (game: LibraryGame) => {
      const wasOpened = await globalThis.window.electron
        .openGameInstaller(game.shop, game.objectId)
        .catch(() => false);

      if (wasOpened) return;
      showErrorToast(l("Não foi possível abrir o instalador"), {
        message: l("Confira se os arquivos baixados ainda estão no disco."),
      });
    },
    [showErrorToast]
  );

  const runGameAction = useCallback(
    async (game: LibraryGame, isRunning = false) => {
      if (!IS_DESKTOP) return;

      switch (getGameActionKind(game, isRunning)) {
        case "close":
          await globalThis.window.electron.closeGame(game.shop, game.objectId);
          return;
        case "play":
          await globalThis.window.electron.openGame(
            game.shop,
            game.objectId,
            game.executablePath!,
            game.launchOptions
          );
          return;
        case "downloading":
          navigate("/big-picture/downloads");
          return;
        case "install":
          await install(game);
          return;
        case "locate":
          await locateExecutable(game);
          return;
        default:
          onDownload(game);
      }
    },
    [install, locateExecutable, navigate, onDownload]
  );

  return { runGameAction, locateExecutable };
}
