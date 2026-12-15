import { registerEvent } from "../register-event";
import { WindowManager } from "@main/services";

const showGameLauncherWindow = async () => {
  WindowManager.showGameLauncherWindow();
  return WindowManager.checkingGameSaves;
};

registerEvent("showGameLauncherWindow", showGameLauncherWindow);
