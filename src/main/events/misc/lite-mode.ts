import i18next from "i18next";
import { shortVersion } from "@main/constants";
import { app } from "electron";
import { registerEvent } from "../register-event";
import { isHardwareAccelerationDisabled, isLiteMode } from "@main/services/lite-mode";
import { switchLiteMode } from "@main/services/lite-mode-switch";
import { gamesPlaytime } from "@main/services/process-watcher";

/** Estado do Modo Lite para as duas interfaces (completa e compacta). */
registerEvent("getLiteInfo", async () => ({
  enabled: isLiteMode(),
  hardwareAccelerationDisabled: isHardwareAccelerationDisabled(),
  language: i18next.language,
  version: shortVersion(app.getVersion()),
  gameRunning: gamesPlaytime.size > 0,
}));

/** Liga/desliga o Modo Lite (reinicia o Medusa; recusa com um jogo aberto). */
registerEvent("switchLiteMode", async (_event, on: boolean) => switchLiteMode(on === true));

/**
 * Reinicia o app (pedido explícito do usuário): com o Modo Lite ligado, a nova execução já abre
 * sem aceleração de vídeo; desligado, volta com a GPU e os efeitos visuais.
 */
registerEvent("relaunchApp", async () => {
  app.relaunch();
  app.quit();
});
