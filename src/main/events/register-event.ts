import { ipcMain } from "electron";
import { lmsg } from "@shared/l";

export const registerEvent = (
  name: string,
  listener: (event: Electron.IpcMainInvokeEvent, ...args: any[]) => any
) => {
  ipcMain.handle(name, async (event: Electron.IpcMainInvokeEvent, ...args) => {
    try {
      const result = await listener(event, ...args);
      if (!result) return result;
      return JSON.parse(JSON.stringify(result));
    } catch (error) {
      // Os erros da Medusa são escritos em português: a tela recebe no idioma escolhido.
      if (error instanceof Error && error.message) error.message = lmsg(error.message);
      throw error;
    }
  });
};
