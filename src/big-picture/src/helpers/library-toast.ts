import { l } from "@shared/l";
import type { BigPictureToastOptions } from "../stores";
import { getDominantColorFromImage } from "./color";
import { resolveImageSource } from "./image";

type LibraryToastMutation = "added" | "removed";
type FavoriteToastMutation = "added" | "removed";

export interface LibraryToastSource {
  title: string;
  iconUrl?: string | null;
  coverImageUrl?: string | null;
  libraryImageUrl?: string | null;
  libraryHeroImageUrl?: string | null;
}

const dominantColorCache = new Map<string, string | null>();

function getFirstResolvedImageSource(
  ...sources: Array<string | null | undefined>
): string | undefined {
  for (const source of sources) {
    const resolvedSource = resolveImageSource(source);

    if (resolvedSource) {
      return resolvedSource;
    }
  }

  return undefined;
}

async function getCachedDominantColor(
  imageUrl: string | undefined
): Promise<string | undefined> {
  if (!imageUrl) return undefined;

  if (dominantColorCache.has(imageUrl)) {
    return dominantColorCache.get(imageUrl) ?? undefined;
  }

  const color = await getDominantColorFromImage(imageUrl);
  dominantColorCache.set(imageUrl, color);

  return color ?? undefined;
}

function getToastTitle(title: string, mutation: LibraryToastMutation) {
  if (mutation === "added") {
    return l("{{title}} entrou na sua biblioteca", { title });
  }

  return l("{{title}} saiu da sua biblioteca", { title });
}

function getToastMessage(mutation: LibraryToastMutation) {
  if (mutation === "added") {
    return l("Já está pronto na sua biblioteca.");
  }

  return l("Você pode adicionar de novo pelo catálogo quando quiser.");
}

function getFavoriteToastTitle(
  title: string,
  _mutation: FavoriteToastMutation
) {
  return title;
}

function getFavoriteToastMessage(mutation: FavoriteToastMutation) {
  if (mutation === "added") {
    return l("Entrou nos seus favoritos.");
  }

  return l("Saiu dos seus favoritos.");
}

export async function buildGameToastVisualOptions(
  game: LibraryToastSource,
  options: { color?: string | null } = {}
): Promise<Pick<BigPictureToastOptions, "imageUrl" | "color">> {
  const imageUrl = getFirstResolvedImageSource(
    game.coverImageUrl,
    game.libraryImageUrl,
    game.iconUrl
  );
  const colorSource = getFirstResolvedImageSource(
    game.libraryHeroImageUrl,
    game.libraryImageUrl,
    game.coverImageUrl,
    game.iconUrl
  );
  const color = options.color ?? (await getCachedDominantColor(colorSource));

  return {
    imageUrl,
    color: color ?? undefined,
  };
}

export async function buildLibraryToastOptions(
  game: LibraryToastSource,
  mutation: LibraryToastMutation,
  options: { color?: string | null } = {}
): Promise<{ title: string } & BigPictureToastOptions> {
  const { imageUrl, color } = await buildGameToastVisualOptions(game, options);

  return {
    title: getToastTitle(game.title, mutation),
    message: getToastMessage(mutation),
    imageUrl,
    color: color ?? undefined,
  };
}

export async function buildFavoriteToastOptions(
  game: LibraryToastSource,
  mutation: FavoriteToastMutation,
  options: { color?: string | null } = {}
): Promise<{ title: string } & BigPictureToastOptions> {
  const { imageUrl, color } = await buildGameToastVisualOptions(game, options);

  return {
    title: getFavoriteToastTitle(game.title, mutation),
    message: getFavoriteToastMessage(mutation),
    imageUrl,
    color: color ?? undefined,
  };
}
