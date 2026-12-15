import { registerEvent } from "../register-event";
import { WindowManager } from "@main/services";

/**
 * Ajustes das notificações mudaram. A janela agora abre só quando precisa e lê os ajustes ao abrir:
 * basta fechá-la (e reabrir se houver jogo aberto). Desligadas, ela simplesmente não abre mais.
 */
const updateAchievementCustomNotificationWindow = async (
  _event: Electron.IpcMainInvokeEvent
) => {
  await WindowManager.refreshNotificationWindow();
};

registerEvent(
  "updateAchievementCustomNotificationWindow",
  updateAchievementCustomNotificationWindow
);
