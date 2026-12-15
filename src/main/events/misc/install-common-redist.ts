import { registerEvent } from "../register-event";
import { CommonRedistManager } from "@main/services/common-redist-manager";

/** Ajustes → "Baixar e instalar": baixa o que faltar e instala (o andamento chega por evento). */
const installCommonRedist = async (_event: Electron.IpcMainInvokeEvent) => {
  // Reset preflight status so the user can force a re-run
  await CommonRedistManager.resetPreflightStatus();
  void CommonRedistManager.installCommonRedist();
};

registerEvent("installCommonRedist", installCommonRedist);
