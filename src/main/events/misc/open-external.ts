import { safeOpenExternal } from "@main/services/privacy";
import { registerEvent } from "../register-event";

// A Medusa: só abre links http(s)/mailto (ver services/privacy.ts).
const openExternal = async (_event: Electron.IpcMainInvokeEvent, src: string) => {
  await safeOpenExternal(src);
};

registerEvent("openExternal", openExternal);
