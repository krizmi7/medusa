import {
  downloadsSublevel,
  gamesShopAssetsSublevel,
  gamesSublevel,
} from "@main/level";
import { logger } from "@main/services/logger";
import type { GameShop } from "@types";
import fs from "node:fs/promises";
import path from "node:path";

/** Cria a pasta escolhida (um disco novo ainda não tem a dela) e diz se dá para gravar nela. */
export const ensureDownloadFolder = async (folder: string) => {
  try {
    // Raiz de um disco (E:\\): já existe, e o Windows recusa "criar" mesmo assim.
    const exists = await fs.stat(folder).then(
      (info) => info.isDirectory(),
      () => false
    );
    if (!exists) await fs.mkdir(folder, { recursive: true });
    // No Windows só uma gravação de verdade mostra se a pasta aceita arquivos.
    await fs.rmdir(await fs.mkdtemp(path.join(folder, ".medusa-")));
    return true;
  } catch (error) {
    logger.error("Pasta de download indisponível", folder, error);
    return false;
  }
};

interface PrepareGameEntryParams {
  gameKey: string;
  title: string;
  objectId: string;
  shop: GameShop;
}

export const prepareGameEntry = async ({
  gameKey,
  title,
  objectId,
  shop,
}: PrepareGameEntryParams): Promise<void> => {
  const game = await gamesSublevel.get(gameKey);
  const gameAssets = await gamesShopAssetsSublevel.get(gameKey);

  await downloadsSublevel.del(gameKey);

  if (game) {
    await gamesSublevel.put(gameKey, {
      ...game,
      isDeleted: false,
    });
  } else {
    await gamesSublevel.put(gameKey, {
      title,
      iconUrl: gameAssets?.iconUrl ?? null,
      libraryHeroImageUrl: gameAssets?.libraryHeroImageUrl ?? null,
      logoImageUrl: gameAssets?.logoImageUrl ?? null,
      objectId,
      shop,
      remoteId: null,
      playTimeInMilliseconds: 0,
      lastTimePlayed: null,
      addedToLibraryAt: new Date(),
      isDeleted: false,
    });
  }
};
