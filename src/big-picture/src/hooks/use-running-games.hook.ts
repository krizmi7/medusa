import { useEffect, useState } from "react";
import { IS_DESKTOP } from "../constants";

/** Ids ("loja:id") dos jogos abertos agora. */
export function useRunningGames() {
  const [running, setRunning] = useState<ReadonlySet<string>>(new Set());

  useEffect(() => {
    if (!IS_DESKTOP) return;

    return globalThis.window.electron.onGamesRunning((games) => {
      setRunning(new Set(games.map((game) => String(game.id))));
    });
  }, []);

  return running;
}
