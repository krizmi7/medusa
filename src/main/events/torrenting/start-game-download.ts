import { registerEvent } from "../register-event";
import type { Download, StartGameDownloadPayload } from "@types";
import { DownloadManager, DownloadOrchestrator, logger } from "@main/services";
import { l } from "@shared/l";
import { downloadsSublevel, levelKeys } from "@main/level";
import {
  ensureDownloadFolder,
  handleDownloadError,
  isKnownDownloadError,
  prepareGameEntry,
} from "@main/helpers";

const startGameDownload = async (
  _event: Electron.IpcMainInvokeEvent,
  payload: StartGameDownloadPayload
) => {
  const {
    objectId,
    title,
    shop,
    downloadPath,
    downloader,
    uri,
    automaticallyExtract,
    automaticallyDeleteArchiveFiles,
    fileIndices,
    selectedFilesSize,
  } = payload;

  const gameKey = levelKeys.game(shop, objectId);

  if (!(await ensureDownloadFolder(downloadPath))) {
    return {
      ok: false,
      error: l("Não foi possível gravar nesta pasta. Escolha outro disco."),
    };
  }

  logger.log(
    `[Downloads] Start requested for ${gameKey} (downloader=${downloader})`
  );

  await prepareGameEntry({ gameKey, title, objectId, shop });
  await DownloadManager.cancelDownload(gameKey);

  const download: Download = {
    shop,
    objectId,
    status: "paused",
    progress: 0,
    bytesDownloaded: 0,
    downloadPath,
    downloader,
    uri,
    folderName: null,
    shouldSeed: false,
    timestamp: Date.now(),
    queued: true,
    pinnedToHero: false,
    extracting: false,
    automaticallyExtract,
    automaticallyDeleteArchiveFiles,
    fileIndices,
    selectedFilesSize,
    fileSize: selectedFilesSize ?? null,
  };

  try {
    await downloadsSublevel.put(gameKey, download);
    await DownloadOrchestrator.startPreparedDownload(download);

    // Local-only: do not notify remote server or sync game.
    return { ok: true };
  } catch (err: unknown) {
    await downloadsSublevel.del(gameKey).catch(() => null);
    await DownloadOrchestrator.syncAfterDownloadRemoved({ shop, objectId });

    if (isKnownDownloadError(err)) {
      logger.warn("Failed to start download with expected download error", err);
    } else {
      logger.error("Failed to start download", err);
    }
    return handleDownloadError(err, downloader);
  }
};

registerEvent("startGameDownload", startGameDownload);
