import fs from "node:fs";
import path from "node:path";
import { app } from "electron";
import { registerEvent } from "../register-event";

/** Só os arquivos criados por saveTempFile: "hydra-temp-*", direto na pasta temporária. */
const isOwnTempFile = (filePath: string) =>
  typeof filePath === "string" &&
  path.relative(app.getPath("temp"), path.dirname(path.resolve(filePath))) === "" &&
  path.basename(filePath).startsWith("hydra-temp-");

const deleteTempFile = async (
  _event: Electron.IpcMainInvokeEvent,
  filePath: string
): Promise<void> => {
  if (!isOwnTempFile(filePath)) return;
  try {
    if (fs.existsSync(filePath)) {
      fs.unlinkSync(filePath);
    }
  } catch (error) {
    // Silently fail - temp files will be cleaned up by OS eventually
    console.warn(`Failed to delete temp file: ${error}`);
  }
};

registerEvent("deleteTempFile", deleteTempFile);
