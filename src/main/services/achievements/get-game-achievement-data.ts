import type { GameShop, SteamAchievement } from "@types";
import { getAchievementSchema } from "./achievement-schema";

/**
 * Definições das conquistas do jogo (nome, descrição, ícones) — fontes gratuitas e locais,
 * com cache de 7 dias. O terceiro parâmetro é mantido por compatibilidade com o código original.
 */
export const getGameAchievementData = (
  objectId: string,
  shop: GameShop,
  _useCachedData: boolean
): Promise<SteamAchievement[]> => getAchievementSchema(objectId, shop);
