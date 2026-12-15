import { registerEvent } from "../register-event";
import { getRandomRecommendation } from "@main/services/recommendations";

/**
 * "Surpreenda-me": um jogo aleatório entre os mais indicados para o usuário que têm download nas
 * fontes instaladas (antes: lista da steam250.com, sem relação com as fontes).
 */
const getRandomGame = async (_event: Electron.IpcMainInvokeEvent) => getRandomRecommendation();

registerEvent("getRandomGame", getRandomGame);
