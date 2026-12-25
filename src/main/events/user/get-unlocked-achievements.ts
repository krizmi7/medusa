import type { AchievementOrigin, GameShop, SteamAchievement, UserAchievement, UserPreferences } from "@types";
import { registerEvent } from "../register-event";
import { getGameAchievementData } from "@main/services/achievements/get-game-achievement-data";
import { prettifyAchievementName } from "@main/services/achievements/achievement-schema";
import { db, gameAchievementsSublevel, levelKeys } from "@main/level";
import { AchievementWatcherManager } from "@main/services/achievements/achievement-watcher-manager";

/** Nome técnico usado como nome de exibição (esquema provisório de versões antigas). */
const looksTechnical = (item: SteamAchievement) => !item.displayName || item.displayName === item.name;

/**
 * Lista completa de conquistas do jogo: definições do esquema + o que foi desbloqueado.
 * Desbloqueios sem definição (esquema indisponível) aparecem com nome legível, nunca somem.
 */
export const getUnlockedAchievements = async (
  objectId: string,
  shop: GameShop,
  useCachedData: boolean
): Promise<UserAchievement[]> => {
  const userPreferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, { valueEncoding: "json" })
    .catch(() => null);
  const showHiddenAchievementsDescription = userPreferences?.showHiddenAchievementsDescription || false;

  const definitions = await getGameAchievementData(objectId, shop, useCachedData);
  const stored = await gameAchievementsSublevel.get(levelKeys.game(shop, objectId)).catch(() => null);
  const unlocked = new Map<string, number>();
  const origins = new Map<string, AchievementOrigin>();
  for (const item of stored?.unlockedAchievements ?? []) {
    const key = item.name?.trim().toUpperCase();
    if (!key) continue;
    const time = unlocked.get(key);
    if (time === undefined || item.unlockTime < time) unlocked.set(key, item.unlockTime);
    if (item.origin) origins.set(key, item.origin);
  }

  const seen = new Set<string>();
  const list: UserAchievement[] = definitions.map((definition) => {
    const key = definition.name.toUpperCase();
    seen.add(key);
    const displayName = looksTechnical(definition) ? prettifyAchievementName(definition.name) : definition.displayName;
    const icongray = !definition.icongray || definition.icongray.endsWith("/") ? definition.icon : definition.icongray;
    const unlockTime = unlocked.get(key);
    if (unlockTime !== undefined) {
      return { ...definition, displayName, icongray, unlocked: true, unlockTime, origin: origins.get(key) };
    }
    return {
      ...definition,
      displayName,
      icongray,
      unlocked: false,
      unlockTime: null,
      progress: stored?.progress?.[definition.name],
      description: !definition.hidden || showHiddenAchievementsDescription ? definition.description : undefined,
    };
  });

  // Desbloqueios que o esquema não conhece (ou esquema ainda indisponível).
  for (const item of stored?.unlockedAchievements ?? []) {
    const key = item.name?.trim().toUpperCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    list.push({
      name: item.name,
      displayName: prettifyAchievementName(item.name),
      icon: "",
      icongray: "",
      hidden: false,
      unlocked: true,
      unlockTime: unlocked.get(key) ?? item.unlockTime,
      origin: origins.get(key),
    });
  }

  return list.sort((a, b) => {
    if (a.unlocked !== b.unlocked) return a.unlocked ? -1 : 1;
    if (a.unlocked && b.unlocked) return b.unlockTime! - a.unlockTime!;
    if (a.hidden !== b.hidden) return Number(a.hidden) - Number(b.hidden);
    // Bloqueadas: as mais comuns (mais fáceis) primeiro.
    return (b.percent ?? -1) - (a.percent ?? -1);
  });
};

const getUnlockedAchievementsEvent = async (
  _event: Electron.IpcMainInvokeEvent,
  objectId: string,
  shop: GameShop
): Promise<UserAchievement[]> => {
  await AchievementWatcherManager.firstSyncWithRemoteIfNeeded(shop, objectId);
  return getUnlockedAchievements(objectId, shop, false);
};

registerEvent("getUnlockedAchievements", getUnlockedAchievementsEvent);
