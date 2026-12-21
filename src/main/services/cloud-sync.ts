import { levelKeys, gamesSublevel } from "@main/level";
import path from "node:path";
import fs from "node:fs";
import type { GameShop } from "@types";
import { backupsPath } from "@main/constants";
import { normalizePath, parseRegFile } from "@main/helpers";
import { WindowManager } from "./window-manager";
import { Ludusavi } from "./ludusavi";
import { logger } from "./logger";
import { writeBackupPlaytime } from "./libre-account";
import { formatDate } from "@shared";
import i18next, { t } from "i18next";
import { SystemPath } from "./system-path";
import { Wine } from "./wine";

export class CloudSync {
  public static getWindowsLikeUserProfilePath(winePrefixPath?: string | null) {
    if (process.platform === "linux") {
      if (!winePrefixPath) {
        throw new Error("Wine prefix path is required");
      }

      const userReg = fs.readFileSync(
        path.join(winePrefixPath, "user.reg"),
        "utf8"
      );

      const entries = parseRegFile(userReg);
      const volatileEnvironment = entries.find(
        (entry) => entry.path === "Volatile Environment"
      );

      if (!volatileEnvironment) {
        throw new Error("Volatile environment not found in user.reg");
      }

      const { values } = volatileEnvironment;
      const userProfile = String(values["USERPROFILE"]);

      if (userProfile) {
        return normalizePath(userProfile);
      } else {
        throw new Error("User profile not found in user.reg");
      }
    }

    return normalizePath(SystemPath.getPath("home"));
  }

  public static getBackupLabel(automatic: boolean) {
    const language = i18next.language;

    const date = formatDate(new Date(), language);

    if (automatic) {
      return t("automatic_backup_from", {
        ns: "game_details",
        date,
      });
    }

    return t("backup_from", {
      ns: "game_details",
      date,
    });
  }

  public static async uploadSaveGame(
    objectId: string,
    shop: GameShop,
    _downloadOptionTitle: string | null,
    _label?: string
  ) {
    /* Local-only: keep a single replaceable backup per game. */
    const game = await gamesSublevel.get(levelKeys.game(shop, objectId));
    const effectiveWinePrefixPath = Wine.getEffectivePrefixPath(
      game?.winePrefixPath,
      objectId
    );

    const backupPath = path.join(backupsPath, `${shop}-${objectId}`);

    await fs.promises.mkdir(backupsPath,{recursive:true});
    const stage=await fs.promises.mkdtemp(path.join(backupsPath,".backup-"));
    const result=await Ludusavi.backupGame(shop,objectId,stage,effectiveWinePrefixPath);
    if(!Object.keys(result.games).length) { await fs.promises.rm(stage,{recursive:true}); return; }
    // Medusa: as horas jogadas vão junto do save (voltam ao restaurar este backup).
    await writeBackupPlaytime(shop,objectId,stage).catch((e)=>logger.warn("Backup: tempo de jogo",e));
    const previous=backupPath+".previous-"+path.basename(stage);
    const hadPrevious=fs.existsSync(backupPath);
    if(hadPrevious) await fs.promises.rename(backupPath,previous);
    try {await fs.promises.rename(stage,backupPath);}
    catch(e){if(hadPrevious) await fs.promises.rename(previous,backupPath);throw e;}
    if(hadPrevious) await fs.promises.rm(previous,{recursive:true});
    WindowManager.mainWindow?.webContents.send(
      `on-upload-complete-${objectId}-${shop}`,
      true
    );
  }
}
