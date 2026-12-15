import { downloadSourcesSublevel } from "@main/level";
import { registerEvent } from "../register-event";
import { notifyCatalogueUpdated } from "@main/services/libre-runtime";
import { scheduleAccountSync } from "@main/services/libre-account";

const removeDownloadSource = async (
  _event: Electron.IpcMainInvokeEvent,
  removeAll = false,
  downloadSourceId?: string
) => {
  if (removeAll) {
    await downloadSourcesSublevel.clear();
  } else if (downloadSourceId) {
    await downloadSourcesSublevel.del(downloadSourceId);
  }
  // A página inicial refaz as recomendações sem a fonte removida.
  notifyCatalogueUpdated();
  scheduleAccountSync(10_000);
};

registerEvent("removeDownloadSource", removeDownloadSource);
