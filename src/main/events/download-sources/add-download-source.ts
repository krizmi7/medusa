import fs from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { registerEvent } from "../register-event";
import { HydraApi } from "@main/services/hydra-api";
import { downloadSourcesSublevel } from "@main/level";
import type { DownloadSource } from "@types";
import { logger } from "@main/services";
import { scheduleAccountSync } from "@main/services/libre-account";

/**
 * Medusa: fontes entram só por arquivo .json escolhido no PC (formato da Hydra Library:
 * { name, downloads: [{ title, uris, uploadDate, fileSize }] }). Fontes antigas adicionadas por
 * URL continuam no catálogo e sendo atualizadas normalmente.
 */
const addDownloadSource = async (
  _event: Electron.IpcMainInvokeEvent,
  filePath: string
) => {
  try {
    if (typeof filePath !== "string" || !path.isAbsolute(filePath) || path.extname(filePath).toLowerCase() !== ".json") {
      throw new Error("Escolha um arquivo .json de fonte.");
    }
    const stat = await fs.stat(filePath).catch(() => null);
    if (!stat?.isFile()) throw new Error("Arquivo não encontrado.");

    // pathToFileURL codifica "#", "%" e acentos corretamente (encodeURI não).
    const url = pathToFileURL(filePath).href;
    const existingSources = await downloadSourcesSublevel.values().all();
    if (existingSources.some((source) => source.url === url)) {
      throw new Error("Download source with this URL already exists");
    }

    const downloadSource = await HydraApi.post<DownloadSource>(
      "/download-sources",
      { url },
      { needsAuth: false }
    );

    await downloadSourcesSublevel.put(downloadSource.id, {
      ...downloadSource,
      isRemote: true,
      createdAt: new Date().toISOString(),
    });

    // Backup da conta: a fonte nova vai para o Drive.
    scheduleAccountSync(10_000);
    return downloadSource;
  } catch (error) {
    logger.error("Failed to add download source:", error);
    throw error;
  }
};

registerEvent("addDownloadSource", addDownloadSource);
