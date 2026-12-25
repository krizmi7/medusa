import path from "node:path";
import fs from "node:fs";
import type { Game, AchievementFile } from "@types";
import { Cracker } from "@shared";
import { achievementsLogger } from "../logger";
import { SystemPath } from "../system-path";
import { getSteamLocation, getSteamUsersIds } from "../steam";
import { Wine } from "../wine";
import { inspectInstall } from "./game-identity";

const getAppDataPath = () => {
  if (process.platform === "win32") {
    return SystemPath.getPath("appData");
  }

  const user = SystemPath.getPath("home").split("/").pop();

  return path.join("drive_c", "users", user || "", "AppData", "Roaming");
};

const getDocumentsPath = () => {
  if (process.platform === "win32") {
    return SystemPath.getPath("documents");
  }

  const user = SystemPath.getPath("home").split("/").pop();

  return path.join("drive_c", "users", user || "", "Documents");
};

const getPublicDocumentsPath = () => {
  if (process.platform === "win32") {
    return path.join("C:", "Users", "Public", "Documents");
  }

  return path.join("drive_c", "users", "Public", "Documents");
};

const getLocalAppDataPath = () => {
  if (process.platform === "win32") {
    return path.join(appData, "..", "Local");
  }

  const user = SystemPath.getPath("home").split("/").pop();

  return path.join("drive_c", "users", user || "", "AppData", "Local");
};

const getProgramDataPath = () => {
  if (process.platform === "win32") {
    return path.join("C:", "ProgramData");
  }

  return path.join("drive_c", "ProgramData");
};

//TODO: change to a automatized method
const publicDocuments = getPublicDocumentsPath();
const programData = getProgramDataPath();
const appData = getAppDataPath();
const documents = getDocumentsPath();
const localAppData = getLocalAppDataPath();

const crackers = [
  Cracker.codex,
  Cracker.goldberg,
  Cracker.rune,
  Cracker.onlineFix,
  Cracker.userstats,
  Cracker.rld,
  Cracker.creamAPI,
  Cracker.skidrow,
  Cracker.smartSteamEmu,
  Cracker.empress,
  Cracker.flt,
  Cracker.razor1911,
  Cracker.rle,
];

const getPathFromCracker = (cracker: Cracker) => {
  if (cracker === Cracker.codex) {
    return [
      {
        folderPath: path.join(publicDocuments, "Steam", "CODEX"),
        fileLocation: ["<objectId>", "achievements.ini"],
      },
      {
        folderPath: path.join(appData, "Steam", "CODEX"),
        fileLocation: ["<objectId>", "achievements.ini"],
      },
    ];
  }

  if (cracker === Cracker.rune) {
    return [
      {
        folderPath: path.join(publicDocuments, "Steam", "RUNE"),
        fileLocation: ["<objectId>", "achievements.ini"],
      },
    ];
  }

  if (cracker === Cracker.onlineFix) {
    return [
      {
        folderPath: path.join(publicDocuments, "OnlineFix"),
        fileLocation: ["<objectId>", "Stats", "Achievements.ini"],
      },
      {
        folderPath: path.join(publicDocuments, "OnlineFix"),
        fileLocation: ["<objectId>", "Achievements.ini"],
      },
    ];
  }

  if (cracker === Cracker.goldberg) {
    return [
      {
        folderPath: path.join(appData, "Goldberg SteamEmu Saves"),
        fileLocation: ["<objectId>", "achievements.json"],
      },
      {
        folderPath: path.join(appData, "GSE Saves"),
        fileLocation: ["<objectId>", "achievements.json"],
      },
    ];
  }

  if (cracker === Cracker.userstats) {
    return [];
  }

  if (cracker === Cracker.rld) {
    return [
      {
        folderPath: path.join(programData, "RLD!"),
        fileLocation: ["<objectId>", "achievements.ini"],
      },
      {
        folderPath: path.join(programData, "Steam", "Player"),
        fileLocation: ["<objectId>", "stats", "achievements.ini"],
      },
      {
        folderPath: path.join(programData, "Steam", "RLD!"),
        fileLocation: ["<objectId>", "stats", "achievements.ini"],
      },
      {
        folderPath: path.join(programData, "Steam", "dodi"),
        fileLocation: ["<objectId>", "stats", "achievements.ini"],
      },
    ];
  }

  if (cracker === Cracker.empress) {
    return [
      {
        folderPath: path.join(appData, "EMPRESS", "remote"),
        fileLocation: ["<objectId>", "achievements.json"],
      },
      {
        folderPath: path.join(publicDocuments, "EMPRESS"),
        fileLocation: [
          "<objectId>",
          "remote",
          "<objectId>",
          "achievements.json",
        ],
      },
    ];
  }

  if (cracker === Cracker.skidrow) {
    return [
      {
        folderPath: path.join(documents, "SKIDROW"),
        fileLocation: ["<objectId>", "SteamEmu", "UserStats", "achiev.ini"],
      },
      {
        folderPath: path.join(documents, "Player"),
        fileLocation: ["<objectId>", "SteamEmu", "UserStats", "achiev.ini"],
      },
      {
        folderPath: path.join(localAppData, "SKIDROW"),
        fileLocation: ["<objectId>", "SteamEmu", "UserStats", "achiev.ini"],
      },
    ];
  }

  if (cracker === Cracker.creamAPI) {
    return [
      {
        folderPath: path.join(appData, "CreamAPI"),
        fileLocation: ["<objectId>", "stats", "CreamAPI.Achievements.cfg"],
      },
    ];
  }

  if (cracker === Cracker.smartSteamEmu) {
    return [
      {
        folderPath: path.join(appData, "SmartSteamEmu"),
        fileLocation: ["<objectId>", "User", "Achievements.ini"],
      },
      {
        folderPath: path.join(appData, "SmartSteamEmu"),
        fileLocation: ["<objectId>", "stats.bin"],
      },
    ];
  }

  if (cracker === Cracker._3dm) {
    return [];
  }

  if (cracker === Cracker.flt) {
    return [
      // {
      //   folderPath: path.join(appData, "FLT"),
      //   fileLocation: ["stats"],
      // },
    ];
  }

  if (cracker == Cracker.rle) {
    return [
      {
        folderPath: path.join(appData, "RLE"),
        fileLocation: ["<objectId>", "achievements.ini"],
      },
      {
        folderPath: path.join(appData, "RLE"),
        fileLocation: ["<objectId>", "Achievements.ini"],
      },
    ];
  }

  if (cracker == Cracker.razor1911) {
    return [
      {
        folderPath: path.join(appData, ".1911"),
        fileLocation: ["<objectId>", "achievement"],
      },
    ];
  }

  achievementsLogger.error(`Cracker ${cracker} not implemented`);
  throw new Error(`Cracker ${cracker} not implemented`);
};

/**
 * IDs usados para achar os arquivos de conquistas do jogo: todos os AppIDs Steam que a
 * instalação declara (loja, título casado, steam_appid.txt, steam_settings, .ini de emulador —
 * inclusive RealAppId/FakeAppId) + o objectId + variações conhecidas. Não depende do nome do
 * .exe e aceita atalho .lnk ou lançador numa subpasta (ver game-identity).
 */
export const getAchievementIds = (game: Game) => {
  const ids = new Set<string>();
  for (const id of [...inspectInstall(game).appIds, game.objectId]) {
    if (id) for (const alternative of getAlternativeObjectIds(id)) ids.add(alternative);
  }
  return [...ids];
};

/**
 * Todos os lugares onde cada emulador gravaria as conquistas deste jogo — existindo ou não.
 * Usado pelo diagnóstico ("o Medusa está vigiando aqui") e para notar o arquivo assim que nasce.
 */
export const expectedAchievementPaths = (game: Game): AchievementFile[] => {
  const effectiveWinePrefixPath =
    Wine.getEffectivePrefixPath(game.winePrefixPath, game.objectId) ?? "";
  const result: AchievementFile[] = [];
  for (const cracker of crackers) {
    for (const { folderPath, fileLocation } of getPathFromCracker(cracker)) {
      for (const objectId of getAchievementIds(game)) {
        result.push({
          type: cracker,
          filePath: path.join(effectiveWinePrefixPath, folderPath, ...mapFileLocationWithObjectId(fileLocation, objectId)),
        });
      }
    }
  }
  return result;
};

export const getAlternativeObjectIds = (objectId: string) => {
  // Dishonored
  if (objectId === "205100") {
    return ["205100", "217980", "31292"];
  }

  return [objectId];
};

/** Jogos da GOG com um emulador no lugar da DLL dela: os arquivos usam o número do jogo na GOG. */
function gogEmulatorFiles(game: Game, folders: string[]): AchievementFile[] {
  const id = inspectInstall(game).gog?.gameId;
  const prefix = Wine.getEffectivePrefixPath(game.winePrefixPath, game.objectId) ?? "";
  const data = path.join("UniverseLANData", "Achievements.ini");
  const files = folders.map((folder) => ({ type: Cracker.universeLan, filePath: path.join(prefix, folder, data) }));
  if (!id) return files;
  files.push({ type: Cracker.universeLan, filePath: path.join(prefix, localAppData, "UniverseLAN", id, data) });
  // Uma pasta por usuário do emulador.
  const users = path.join(prefix, appData, "NemirtingasGalaxyEmu");
  const names = fs.existsSync(users) ? fs.readdirSync(users) : [];
  return [
    ...files,
    ...names.map((name) => ({ type: Cracker.nemirtingasGalaxy, filePath: path.join(users, name, id, "achievements.json") })),
  ];
}

export const findAchievementFiles = (game: Game) => {
  const achievementFiles: AchievementFile[] = [];
  const effectiveWinePrefixPath =
    Wine.getEffectivePrefixPath(game.winePrefixPath, game.objectId) ?? "";

  for (const cracker of crackers) {
    for (const { folderPath, fileLocation } of getPathFromCracker(cracker)) {
      for (const objectId of getAchievementIds(game)) {
        const filePath = path.join(
          effectiveWinePrefixPath,
          folderPath,
          ...mapFileLocationWithObjectId(fileLocation, objectId)
        );

        if (fs.existsSync(filePath)) {
          achievementFiles.push({
            type: cracker,
            filePath,
          });
        }
      }
    }
  }

  const achievementFileInsideDirectory =
    findAchievementFileInExecutableDirectory(game);

  return achievementFiles.concat(achievementFileInsideDirectory);
};

const steamUserIds = await getSteamUsersIds();
const steamPath = await getSteamLocation().catch(() => null);

export const findAchievementFileInSteamPath = (game: Game) => {
  if (!steamUserIds.length) {
    return [];
  }

  if (!steamPath) {
    return [];
  }

  const achievementFiles: AchievementFile[] = [];
  const appIds = inspectInstall(game).appIds;
  if (!appIds.length) return [];

  for (const steamUserId of steamUserIds) for (const appId of appIds) {
    const gameAchievementPath = path.join(
      steamPath,
      "userdata",
      steamUserId.toString(),
      "config",
      "librarycache",
      `${appId}.json`
    );

    if (fs.existsSync(gameAchievementPath)) {
      achievementFiles.push({
        type: Cracker.Steam,
        filePath: gameAchievementPath,
      });
    }
  }

  return achievementFiles;
};

/** Pastas de saves do GSE definidas em steam_settings/configs.user.ini da pasta do jogo. */
function gseSaveTargets(gameDir: string): string[] {
  let text = "";
  try {
    text = fs.readFileSync(path.join(gameDir, "steam_settings", "configs.user.ini"), "utf8");
  } catch {
    return [];
  }
  const value = (key: string) => {
    const match = new RegExp(`^\\s*${key}\\s*=\\s*(.+?)\\s*$`, "im").exec(text);
    return match ? match[1].replace(/^["']|["']$/g, "").trim() : "";
  };
  const targets: string[] = [];
  const local = value("local_save_path");
  if (local) targets.push(path.resolve(gameDir, local));
  const folder = value("saves_folder_name");
  if (folder && !/[\\/]/.test(folder)) targets.push(path.join(appData, folder));
  return targets;
}

export const findAchievementFileInExecutableDirectory = (
  game: Game
): AchievementFile[] => {
  // Atalho .lnk resolvido: os arquivos ficam ao lado do executável real.
  const executablePath = inspectInstall(game).executable ?? game.executablePath;
  if (!executablePath) {
    return [];
  }

  const effectiveWinePrefixPath =
    Wine.getEffectivePrefixPath(game.winePrefixPath, game.objectId) ?? "";
  const gameDir = path.join(effectiveWinePrefixPath, executablePath, "..");

  // Goldberg/GSE com "local_save": as conquistas ficam numa pasta ao lado do jogo.
  const localSaveFolders = new Set(["GSE Saves", "Goldberg SteamEmu Saves"]);
  try {
    const custom = fs.readFileSync(path.join(gameDir, "steam_settings", "local_save.txt"), "utf8").trim();
    if (custom) localSaveFolders.add(custom);
  } catch {
    /* sem local_save */
  }
  const localGoldberg: AchievementFile[] = [];
  for (const folder of localSaveFolders) {
    for (const id of getAchievementIds(game)) {
      localGoldberg.push({ type: Cracker.goldberg, filePath: path.join(gameDir, folder, id, "achievements.json") });
    }
  }
  // GSE (gbe_fork): steam_settings/configs.user.ini pode trocar a pasta dos saves por jogo
  // ([user::saves] saves_folder_name = nome dentro do AppData; local_save_path = pasta portátil).
  for (const target of gseSaveTargets(gameDir)) {
    for (const id of getAchievementIds(game)) {
      localGoldberg.push({ type: Cracker.goldberg, filePath: path.join(target, id, "achievements.json") });
    }
  }

  return [
    ...localGoldberg,
    ...gogEmulatorFiles(game, inspectInstall(game).folders),
    {
      type: Cracker.userstats,
      filePath: path.join(
        effectiveWinePrefixPath,
        executablePath,
        "..",
        "SteamData",
        "user_stats.ini"
      ),
    },
    {
      type: Cracker._3dm,
      filePath: path.join(
        effectiveWinePrefixPath,
        executablePath,
        "..",
        "3DMGAME",
        "Player",
        "stats",
        "achievements.ini"
      ),
    },
  ].filter((file) => fs.existsSync(file.filePath)) as AchievementFile[];
};

const mapFileLocationWithObjectId = (
  fileLocation: string[],
  objectId: string
) => {
  return fileLocation.map((location) =>
    location.replace("<objectId>", objectId)
  );
};

let allFilesCache: { at: number; map: Map<string, AchievementFile[]> } | null = null;
/** Varredura das pastas dos emuladores, com cache de 30 s (o vigia roda a cada 2 s). */
export const findAllAchievementFiles = (maxAgeMs = 30_000) => {
  if (allFilesCache && Date.now() - allFilesCache.at < maxAgeMs) return allFilesCache.map;
  const map = scanAllAchievementFiles();
  allFilesCache = { at: Date.now(), map };
  return map;
};

const scanAllAchievementFiles = () => {
  const gameAchievementFiles = new Map<string, AchievementFile[]>();

  for (const cracker of crackers) {
    for (const { folderPath, fileLocation } of getPathFromCracker(cracker)) {
      if (!fs.existsSync(folderPath)) {
        continue;
      }

      const objectIds = fs.readdirSync(folderPath);

      for (const objectId of objectIds) {
        const filePath = path.join(
          folderPath,
          ...mapFileLocationWithObjectId(fileLocation, objectId)
        );

        if (!fs.existsSync(filePath)) continue;

        const achivementFile = {
          type: cracker,
          filePath,
        };

        gameAchievementFiles.get(objectId)
          ? gameAchievementFiles.get(objectId)!.push(achivementFile)
          : gameAchievementFiles.set(objectId, [achivementFile]);
      }
    }
  }

  return gameAchievementFiles;
};
