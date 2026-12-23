import { downloadsSublevel, levelKeys } from "@main/level";
import { registerEvent } from "../register-event";
import { DownloadManager, WindowManager } from "@main/services";
import type { GameShop } from "@types";

/** Tira um download terminado da lista. Não apaga nada do disco. */
const dismissDownload = async (
  _event: Electron.IpcMainInvokeEvent,
  shop: GameShop,
  objectId: string
) => {
  const downloadKey = levelKeys.game(shop, objectId);
  const download = await downloadsSublevel.get(downloadKey);

  if (download?.status !== "complete" && download?.status !== "seeding") return;

  await downloadsSublevel.put(downloadKey, {
    ...download,
    status: "complete",
    shouldSeed: false,
    dismissed: true,
  });
  WindowManager.sendDownloadsUpdated();

  if (download.status === "seeding") {
    await DownloadManager.pauseSeeding(downloadKey);
  }
};

registerEvent("dismissDownload", dismissDownload);
