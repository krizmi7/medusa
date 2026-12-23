import { generateRandomGradient } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { l } from "@shared/l";
import { useCallback, useState } from "react";
import { IS_DESKTOP } from "../../constants";
import { useBigPictureToast } from "../../hooks";

/** Adiciona um jogo pelo .exe: a Medusa identifica o jogo depois, sozinha. */
export function useAddGame(onAdded: (gameId: string) => Promise<void> | void) {
  const { showErrorToast } = useBigPictureToast();
  const [isAdding, setIsAdding] = useState(false);

  const addGame = useCallback(async () => {
    if (!IS_DESKTOP || isAdding) return;

    setIsAdding(true);

    try {
      const { electron } = globalThis.window;
      const { filePaths } = await electron.showOpenDialog({
        properties: ["openFile"],
        filters: [{ name: l("Jogo"), extensions: ["exe"] }],
      });
      const executable = filePaths?.[0];
      if (!executable) return;

      const file = executable.split(/[\\/]/).pop() ?? "";
      const title = file.replace(/\.[^.]+$/, "") || file;
      const game = await electron.addCustomGameToLibrary(
        title,
        executable,
        "",
        "",
        generateRandomGradient()
      );

      await onAdded(`${game.shop}:${game.objectId}`);
      globalThis.window.dispatchEvent(new Event("library-update"));
    } catch (error) {
      logger.error("Failed to add custom game", error);
      showErrorToast(l("Não foi possível adicionar o jogo"), {
        message: l("Confira se ele já está na biblioteca."),
      });
    } finally {
      setIsAdding(false);
    }
  }, [isAdding, onAdded, showErrorToast]);

  return { addGame, isAdding };
}
