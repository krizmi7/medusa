import { getDownloadDirectoryTitle, resolveDownloadDirectories } from "@shared";
import { l } from "@shared/l";
import type { UserPreferences } from "@types";

export interface DownloadLocation {
  title: string;
  path: string;
  freeBytes: number;
  totalBytes: number;
}

const DISK_FOLDER = "Medusa";

/** "D:\\Jogos" -> "D:"; caminhos sem letra de disco ficam sem rótulo. */
const getDriveLetter = (path: string) =>
  /^[a-z]:/i.exec(path)?.[0].toUpperCase() ?? null;

export function getLocationTitle(path: string) {
  const drive = getDriveLetter(path);
  const folder = getDownloadDirectoryTitle(path);

  if (!drive) return folder;
  if (folder.toUpperCase() === drive) return l("Disco {{drive}}", { drive });
  return l("Disco {{drive}} · {{folder}}", { drive, folder });
}

export async function getDownloadLocation(
  path: string
): Promise<DownloadLocation> {
  const usage = await globalThis.window.electron
    .getDiskFreeSpace(path)
    .catch(() => null);

  return {
    title: getLocationTitle(path),
    path,
    freeBytes: usage?.free ?? 0,
    totalBytes: usage?.total ?? 0,
  };
}

/** As pastas salvas nos Ajustes e, para cada disco do PC sem pasta salva, uma pasta pronta nele. */
export async function listDownloadLocations(
  preferences: UserPreferences | null
) {
  const { electron } = globalThis.window;
  const { allPaths, defaultPath } = resolveDownloadDirectories(
    preferences,
    await electron.getDefaultDownloadsPath()
  );
  const [saved, drives] = await Promise.all([
    Promise.all(allPaths.map(getDownloadLocation)),
    electron.getAvailableDrives().catch(() => []),
  ]);
  const usedDrives = new Set(allPaths.map(getDriveLetter));
  const otherDisks = drives
    .filter((drive) => {
      const letter = getDriveLetter(drive.root);
      return letter && drive.free > 0 && !usedDrives.has(letter);
    })
    .map<DownloadLocation>((drive) => {
      const path = `${drive.root.replace(/[\\/]+$/, "")}\\${DISK_FOLDER}`;

      return {
        title: getLocationTitle(path),
        path,
        freeBytes: drive.free,
        totalBytes: drive.total,
      };
    });

  return { defaultPath, locations: [...saved, ...otherDisks] };
}
