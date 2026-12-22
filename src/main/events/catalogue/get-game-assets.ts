import { dropIconCovers } from "@main/services/art/cover-rules";
import type { GameShop, ShopAssets } from "@types";
import { registerEvent } from "../register-event";
import { HydraApi } from "@main/services";
import { gamesShopAssetsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { fixArtOrientation, localizeArt } from "@main/services/art/game-art";

const LOCAL_CACHE_EXPIRATION = 1000 * 60 * 60 * 8; // 8 hours
/**
 * Versão das regras de capa. Entradas gravadas antes do localizador de capas (pacotes da Steam,
 * jogos fora da Steam) podem ter URLs montadas que não existem: são buscadas de novo.
 */
const ART_RULES_VERSION = 2;

/** Jogos da biblioteca usam as capas do cache local (offline e sem baixar de novo). */
const withLocalArt = async (objectId: string, shop: GameShop, assets: ShopAssets | null) => {
  if (!assets) return assets;
  const game = await gamesSublevel.get(levelKeys.game(shop, objectId)).catch(() => null);
  return game && !game.isDeleted ? localizeArt(assets) : fixArtOrientation(assets);
};

/** URLs originais (remotas): usadas por atalhos e outros serviços do processo principal. */
export const getGameAssets = async (objectId: string, shop: GameShop) => {
  if (shop === "custom") {
    return null;
  }

  const cachedAssets = await gamesShopAssetsSublevel.get(
    levelKeys.game(shop, objectId)
  );

  if (
    cachedAssets &&
    cachedAssets.artV === ART_RULES_VERSION &&
    cachedAssets.updatedAt + LOCAL_CACHE_EXPIRATION > Date.now()
  ) {
    return cachedAssets;
  }

  return HydraApi.get<ShopAssets | null>(
    `/games/${shop}/${objectId}/assets`,
    null,
    {
      needsAuth: false,
    }
  ).then(async (assets) => {
    if (!assets) return null;

    // Preserve existing title if it differs from the incoming title (indicating it was customized)
    const shouldPreserveTitle =
      cachedAssets?.title && cachedAssets.title !== assets.title;

    await gamesShopAssetsSublevel.put(levelKeys.game(shop, objectId), {
      ...assets,
      title: shouldPreserveTitle ? cachedAssets.title : assets.title,
      updatedAt: Date.now(),
      artV: ART_RULES_VERSION,
    });

    return assets;
  });
};

const getGameAssetsEvent = async (
  _event: Electron.IpcMainInvokeEvent,
  objectId: string,
  shop: GameShop
) => {
  if (shop === "custom") {
    // Jogo adicionado pelo .exe: as capas ficam no cache local (preenchido por enrichCustomGames a
    // partir do jogo da Steam com o mesmo nome). Antes devolvia null e a tela de carregamento ficava
    // sem imagem.
    const stored = await gamesShopAssetsSublevel.get(levelKeys.game(shop, objectId)).catch(() => null);
    const game = await gamesSublevel.get(levelKeys.game(shop, objectId)).catch(() => null);
    const cached = stored ? dropIconCovers(stored, game?.iconUrl) : stored;
    if (!cached && !game) return null;
    const merged = {
      ...(cached ?? { objectId, shop, title: game?.title ?? "", logoPosition: null, downloadSources: [] }),
      coverImageUrl: game?.customCoverImageUrl || cached?.coverImageUrl || null,
      libraryHeroImageUrl: game?.customHeroImageUrl || cached?.libraryHeroImageUrl || game?.libraryHeroImageUrl || null,
      libraryImageUrl: cached?.libraryImageUrl ?? null,
      logoImageUrl: game?.customLogoImageUrl || cached?.logoImageUrl || game?.logoImageUrl || null,
      iconUrl: game?.customIconUrl || cached?.iconUrl || game?.iconUrl || null,
    } as ShopAssets;
    return localizeArt(merged);
  }
  return withLocalArt(objectId, shop, await getGameAssets(objectId, shop));
};

registerEvent("getGameAssets", getGameAssetsEvent);
