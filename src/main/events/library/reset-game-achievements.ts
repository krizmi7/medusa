import { registerEvent } from "../register-event";
import { findAchievementFiles } from "@main/services/achievements/find-achivement-files";
import { forgetSaveProgress } from "@main/services/achievements/achievement-tracking";
import fs from "fs";
import { achievementsLogger, WindowManager } from "@main/services";
import { getUnlockedAchievements } from "../user/get-unlocked-achievements";
import {
  gameAchievementsSublevel,
  gamesSublevel,
  levelKeys,
} from "@main/level";
import type { GameShop } from "@types";

const resetGameAchievements = async (
  _event: Electron.IpcMainInvokeEvent,
  shop: GameShop,
  objectId: string
) => {
  try {
    const levelKey = levelKeys.game(shop, objectId);
    const game = await gamesSublevel.get(levelKey);

    if (!game) return;

    const achievementFiles = findAchievementFiles(game);

    if (achievementFiles.length) {
      for (const achievementFile of achievementFiles) {
        achievementsLogger.log(`deleting ${achievementFile.filePath}`);
        await fs.promises.rm(achievementFile.filePath);
      }
    }

    await gameAchievementsSublevel
      .get(levelKey)
      .then(async (gameAchievements) => {
        if (gameAchievements) {
          await gameAchievementsSublevel.put(levelKey, {
            ...gameAchievements,
            unlockedAchievements: [],
            progress: undefined,
            // Sem isto, a próxima união com o Drive traria de volta as conquistas apagadas agora.
            resetAt: Date.now(),
          });
        }
      });


    // Jogos acompanhados pelo save: o progresso salvo volta a ser lido do zero na próxima
    // checagem (o save do jogo não é apagado — as conquistas que ele comprova voltam).
    forgetSaveProgress(game);

    const gameAchievements = await getUnlockedAchievements(
      game.objectId,
      game.shop,
      true
    );

    WindowManager.mainWindow?.webContents.send(
      `on-update-achievements-${game.objectId}-${game.shop}`,
      gameAchievements
    );
  } catch (error) {
    achievementsLogger.error(error);
    throw error;
  }
};

registerEvent("resetGameAchievements", resetGameAchievements);
