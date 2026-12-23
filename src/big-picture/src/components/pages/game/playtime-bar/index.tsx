import { l } from "@shared/l";
import { Typography } from "../../../common";

import type { LibraryGame } from "@types";
import { formatRelativeDate } from "../../../../helpers";
import { useFormat } from "../../../../hooks";

export interface PlaytimeBarProps {
  game: LibraryGame | null;
}

export function PlaytimeBar({ game }: Readonly<PlaytimeBarProps>) {
  const { formatPlayTime } = useFormat();

  const playTimeInSeconds = (game?.playTimeInMilliseconds ?? 0) / 1000;

  return (
    <div className="game-page__playtime-bar">
      <div className="game-page__playtime-bar-copy">
        <Typography className="game-page__playtime-bar-title">
          {l("Jogado por")}{" "}
          <strong className="game-page__playtime-bar-value">
            {formatPlayTime(playTimeInSeconds)}
          </strong>
        </Typography>
        <Typography className="game-page__playtime-bar-subtitle">
          {game?.lastTimePlayed
            ? l("Última vez {{when}}", {
                when: formatRelativeDate(game.lastTimePlayed),
              })
            : l("Você ainda não jogou {{title}}", { title: game?.title ?? "" })}
        </Typography>
      </div>
    </div>
  );
}
