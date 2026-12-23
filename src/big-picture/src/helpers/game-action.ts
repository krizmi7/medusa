import { l } from "@shared/l";
import type { Download, LibraryGame } from "@types";

/** O que o botão principal de um jogo faz agora. */
export type GameActionKind =
  | "close"
  | "play"
  | "downloading"
  | "install"
  | "locate"
  | "download";

type GameWithDownload = Pick<LibraryGame, "shop" | "executablePath"> & {
  download?: Download | null;
};

export function isDownloadFinished(download?: Download | null) {
  return (
    !!download &&
    !download.extracting &&
    (download.status === "complete" || download.status === "seeding")
  );
}

export function isDownloadPending(download?: Download | null) {
  if (!download || isDownloadFinished(download)) return false;
  if (download.extracting || download.queued) return true;

  return (
    download.status === "active" ||
    download.status === "waiting" ||
    download.status === "extracting" ||
    download.status === "paused" ||
    download.status === "error"
  );
}

export function getGameActionKind(
  game: GameWithDownload,
  isRunning = false
): GameActionKind {
  if (isRunning) return "close";
  if (game.executablePath) return "play";
  if (isDownloadPending(game.download)) return "downloading";
  if (isDownloadFinished(game.download)) return "install";
  // Jogo adicionado pelo .exe não existe nas fontes: só dá para apontar o arquivo.
  if (game.shop === "custom") return "locate";
  return "download";
}

/** `progress` vai de 0 a 1 e vem do download ao vivo, quando existe. */
export function getDownloadStateText(download: Download, progress?: number) {
  const percent = Math.floor((progress ?? download.progress) * 100);

  if (download.extracting || download.status === "extracting") {
    return l("Extraindo");
  }
  if (download.status === "error") return l("O download parou");
  if (download.status === "active") {
    return l("Baixando {{percent}}%", { percent });
  }
  if (download.queued) return l("Na fila");
  return l("Pausado em {{percent}}%", { percent });
}

export function getGameActionLabel(
  kind: GameActionKind,
  download?: Download | null,
  progress?: number
) {
  switch (kind) {
    case "close":
      return l("Fechar o jogo");
    case "play":
      return l("Jogar");
    case "downloading":
      return download
        ? getDownloadStateText(download, progress)
        : l("Ver o download");
    case "install":
      return l("Instalar");
    case "locate":
      return l("Escolher o .exe");
    default:
      return l("Baixar");
  }
}
