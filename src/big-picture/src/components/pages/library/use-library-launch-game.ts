import type { LibraryGame } from "@types";
import { useCallback } from "react";
import { useGameAction } from "../../../hooks";

/** Ação principal de um jogo da biblioteca; `onDownload` abre a escolha do download. */
export function useLibraryLaunchGame(onDownload: (game: LibraryGame) => void) {
  const { runGameAction } = useGameAction({ onDownload });

  return useCallback(
    (game: LibraryGame) => runGameAction(game),
    [runGameAction]
  );
}
