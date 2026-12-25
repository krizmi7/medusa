import fs from "node:fs";
import path from "node:path";
import { Cracker } from "@shared";
import { achievementsLogger } from "../logger";
import { readFormat, type FileAchievement } from "./achievement-formats";

/** Arquivos que existem mas não puderam ser lidos: a página do jogo avisa. */
const unreadable = new Set<string>();
export const isUnreadable = (filePath: string) =>
  unreadable.has(filePath.toLowerCase());

/** Tudo o que o arquivo diz: as desbloqueadas e o progresso das outras (achievement-formats.ts). */
export function parseAchievementFile(
  filePath: string,
  type: Cracker
): FileAchievement[] {
  const key = filePath.toLowerCase();
  if (!fs.existsSync(filePath)) {
    unreadable.delete(key);
    return [];
  }
  try {
    // FLT: uma pasta, com um arquivo por conquista desbloqueada.
    const list =
      type === Cracker.flt
        ? fs
            .readdirSync(filePath)
            .map((name) => ({ name, unlockTime: Date.now() }))
        : readFormat(type, fs.readFileSync(filePath), path.basename(filePath));
    if (!list)
      achievementsLogger.log(
        `Unprocessed ${type} achievements found on ${filePath}`
      );
    unreadable.delete(key);
    return list ?? [];
  } catch (error) {
    achievementsLogger.error(`Error parsing ${type} - ${filePath}`, error);
    unreadable.add(key);
    return [];
  }
}
