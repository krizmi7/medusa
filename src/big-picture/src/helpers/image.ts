import type { LibraryGame } from "@types";

export interface GameCoverImageSource {
  coverImageUrl?: string | null;
  libraryImageUrl?: string | null;
  iconUrl?: string | null;
}

export function resolveImageSource(
  imageUrl: string | null | undefined
): string {
  if (!imageUrl) return "";

  const trimmedImageUrl = imageUrl.trim();
  if (!trimmedImageUrl) return "";

  if (
    trimmedImageUrl.startsWith("http://") ||
    trimmedImageUrl.startsWith("https://") ||
    trimmedImageUrl.startsWith("data:") ||
    trimmedImageUrl.startsWith("blob:")
  ) {
    return trimmedImageUrl;
  }

  if (trimmedImageUrl.startsWith("local:")) {
    const normalizedLocalPath = trimmedImageUrl
      .slice("local:".length)
      .replaceAll("\\", "/");

    return `local:${normalizedLocalPath}`;
  }

  const normalizedPath = trimmedImageUrl.replaceAll("\\", "/");

  if (/^[A-Za-z]:\//.test(normalizedPath) || normalizedPath.startsWith("/")) {
    return `local:${normalizedPath}`;
  }

  return normalizedPath;
}

type GameArtFields = Partial<
  Pick<
    LibraryGame,
    | "customHeroImageUrl"
    | "customIconUrl"
    | "libraryHeroImageUrl"
    | "libraryImageUrl"
    | "capsuleImageUrl"
    | "coverImageUrl"
    | "iconUrl"
  >
>;

function getImageSources(images: (string | null | undefined)[]) {
  const sources = images.map((image) => resolveImageSource(image));

  return [...new Set(sources)].filter(Boolean);
}

/** Artes para um espaço vertical (2:3), da mais parecida com ele para a menos. */
export function getGameImageSources(game: GameArtFields) {
  return getImageSources([
    game.coverImageUrl,
    game.libraryImageUrl,
    game.capsuleImageUrl,
    game.customIconUrl,
    game.iconUrl,
  ]);
}

/** Artes para uma miniatura larga (460×215), com o nome do jogo quando existir. */
export function getGameThumbnailSources(game: GameArtFields) {
  return getImageSources([
    game.libraryImageUrl,
    game.capsuleImageUrl,
    game.customHeroImageUrl,
    game.libraryHeroImageUrl,
    game.coverImageUrl,
    game.customIconUrl,
    game.iconUrl,
  ]);
}

/** Artes para um fundo ou faixa larga (1920×620), da mais larga para a mais estreita. */
export function getGameBackdropSources(game: GameArtFields) {
  return getImageSources([
    game.customHeroImageUrl,
    game.libraryHeroImageUrl,
    game.capsuleImageUrl,
    game.libraryImageUrl,
    game.coverImageUrl,
  ]);
}

export function getGameCoverImageSource(game: GameCoverImageSource) {
  return game.coverImageUrl ?? game.libraryImageUrl ?? game.iconUrl;
}

export function getGameLandscapeImageSource(game: GameCoverImageSource) {
  return game.libraryImageUrl ?? game.coverImageUrl ?? game.iconUrl;
}
