import { ipcMain } from "electron";
import fs from "fs";
import path from "path";
import { ASSETS_PATH } from "@main/constants";

const getCustomGamesAssetsPath = () => {
  return path.join(ASSETS_PATH, "custom-games");
};

const getAllCustomGameAssets = async (): Promise<string[]> => {
  const assetsPath = getCustomGamesAssetsPath();

  if (!fs.existsSync(assetsPath)) {
    return [];
  }

  const files = await fs.promises.readdir(assetsPath);
  return files.map((file) => path.join(assetsPath, file));
};

const getUsedAssetPaths = async (): Promise<Set<string>> => {
  const { gamesSublevel } = await import("@main/level");
  const allGames = await gamesSublevel.iterator().all();

  // Todas as imagens próprias de todos os jogos (personalizados ou não) ficam nessa pasta.
  const games = allGames
    .map(([_key, game]) => game)
    .filter((game) => !game.isDeleted);

  const usedPaths = new Set<string>();

  for (const game of games) {
    for (const url of [
      game.iconUrl,
      game.logoImageUrl,
      game.libraryHeroImageUrl,
      game.customIconUrl,
      game.customLogoImageUrl,
      game.customHeroImageUrl,
      game.customCoverImageUrl,
    ]) {
      if (url?.startsWith("local:")) usedPaths.add(url.replace("local:", ""));
    }
  }

  return usedPaths;
};

export const cleanupUnusedAssets = async (): Promise<{
  deletedCount: number;
  errors: string[];
}> => {
  try {
    const allAssets = await getAllCustomGameAssets();
    const usedAssets = await getUsedAssetPaths();

    const errors: string[] = [];
    let deletedCount = 0;

    for (const assetPath of allAssets) {
      if (!usedAssets.has(assetPath)) {
        try {
          await fs.promises.unlink(assetPath);
          deletedCount++;
        } catch (error) {
          errors.push(`Failed to delete ${assetPath}: ${error}`);
        }
      }
    }

    return { deletedCount, errors };
  } catch (error) {
    throw new Error(`Failed to cleanup unused assets: ${error}`);
  }
};

ipcMain.handle("cleanupUnusedAssets", cleanupUnusedAssets);
