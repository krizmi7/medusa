import { gamesShopAssetsSublevel, gamesSublevel } from "@main/level";
import { ART_FIELDS, prefetchArt, pruneArtCache } from "./game-art";
import { logger } from "../logger";
import { isLiteMode } from "../lite-mode";

/**
 * Ao iniciar: baixa em segundo plano as capas que faltam dos jogos da biblioteca
 * (para funcionarem offline) e apaga do cache as de jogos que saíram dela.
 */
export async function maintainLibraryArt() {
  // Modo Lite: nenhuma imagem é baixada em segundo plano.
  if (isLiteMode()) return;
  try {
    const urls: (string | null | undefined)[] = [];
    for (const [key, game] of await gamesSublevel.iterator().all()) {
      if (game.isDeleted) continue;
      const assets = await gamesShopAssetsSublevel.get(key).catch(() => null);
      for (const field of ART_FIELDS) {
        urls.push((game as unknown as Record<string, string | null | undefined>)[field], assets?.[field]);
      }
    }
    for (const url of urls) prefetchArt(url);
    await pruneArtCache(urls);
  } catch (error) {
    logger.warn("Manutenção do cache de capas", error);
  }
}
