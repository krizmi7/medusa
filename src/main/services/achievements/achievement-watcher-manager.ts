import { parseAchievementFile } from "./parse-achievement-file";
import { mergeAchievements, notifyRenderer, recordProgress } from "./merge-achievements";
import type { FileAchievement } from "./achievement-formats";
import fs, { readdirSync } from "node:fs";
import {
  findAchievementFileInExecutableDirectory,
  findAchievementFileInSteamPath,
  findAchievementFiles,
  findAllAchievementFiles,
  getAchievementIds,
} from "./find-achivement-files";
import type {
  AchievementFile,
  Game,
  GameShop,
  UnlockedAchievement,
  UserPreferences,
} from "@types";
import { achievementsLogger } from "../logger";
import { Cracker } from "@shared";
import { publishCombinedNewAchievementNotification } from "../notifications";
import { db, gamesSublevel, levelKeys } from "@main/level";
import { WindowManager } from "../window-manager";
import { setTimeout } from "node:timers/promises";
import { Wine } from "../wine";
import {
  enableAutoSaveAchievements,
  originOfFile,
  syncSaveProgress,
  type LocateSaves,
} from "./achievement-tracking";
import { InstallWatch, ReadFiles } from "./unlocked-list";
import { ensureEmulatorAchievements } from "./emulator-setup";
import { forgetInstallInfo } from "./game-identity";

/** Jogos abertos agora (o process-watcher informa): vigiados com mais atenção. */
let runningGames: () => Iterable<string> = () => [];
const isRunning = (game: Game) => {
  const key = levelKeys.game(game.shop, game.objectId);
  for (const running of runningGames()) if (running === key) return true;
  return false;
};

/**
 * O vigia roda a cada 2 s. Jogo aberto (ou fechado há pouco: muitos gravam ao sair) é conferido em
 * todas as passadas; os parados, a cada 30 s — o mesmo intervalo em que a varredura das pastas dos
 * emuladores já era refeita. Antes todos eram lidos do disco a cada 2 s, mesmo sem nenhum jogo aberto.
 */
const IDLE_CHECK_MS = 30_000;
const RECENT_MS = 60_000;
let lastIdleCheck = 0;
const lastSeenRunning = new Map<string, number>();

const installs = new InstallWatch();
/** Jogos com executável novo, sendo lidos pela primeira vez: o progresso antigo entra sem avisos. */
const settling = new Set<string>();
let locateSaves: LocateSaves | undefined;

/** Refaz para um jogo o que a Medusa faz ao abrir: emulador, arquivos de conquistas e saves. */
async function readInstall(game: Game) {
  const key = levelKeys.game(game.shop, game.objectId);
  if (settling.has(key)) return;
  settling.add(key);
  try {
    achievementsLogger.log("Executável novo: conferindo as conquistas", game.title);
    forgetInstallInfo();
    await ensureEmulatorAchievements(game);
    AchievementWatcherManager.alreadySyncedGames.delete(key);
    await AchievementWatcherManager.firstSyncWithRemoteIfNeeded(game.shop, game.objectId);
    await enableAutoSaveAchievements(game, locateSaves);
  } catch (error) {
    achievementsLogger.error("Conquistas do executável novo", game.title, error);
  } finally {
    settling.delete(key);
    await notifyRenderer(game);
  }
}

function gamesToCheck(all: Game[]) {
  for (const game of installs.changed(all)) void readInstall(game);
  const games = all.filter((game) => !settling.has(levelKeys.game(game.shop, game.objectId)));
  const now = Date.now();
  for (const key of runningGames()) lastSeenRunning.set(key, now);
  if (now - lastIdleCheck >= IDLE_CHECK_MS) {
    lastIdleCheck = now;
    return games;
  }
  return games.filter((game) => {
    const seen = lastSeenRunning.get(levelKeys.game(game.shop, game.objectId));
    return seen !== undefined && now - seen < RECENT_MS;
  });
}

const readFiles = new ReadFiles();
const fltFiles: Map<string, Set<string>> = new Map();

const watchAchievementsWindows = async () => {
  const games = await gamesSublevel
    .values()
    .all()
    .then((games) => gamesToCheck(games.filter((game) => !game.isDeleted)));

  if (games.length === 0) return;

  const achievementFiles = findAllAchievementFiles();

  const userPreferences = await db.get<string, UserPreferences | null>(
    levelKeys.userPreferences,
    {
      valueEncoding: "json",
    }
  );
  const enableSteamAchievements =
    userPreferences?.enableSteamAchievements ?? false;

  for (const game of games) {
    const files = windowsFilesFor(game, achievementFiles, enableSteamAchievements);
    // Jogo aberto: confere também os caminhos exatos dele, para notar na hora o arquivo de
    // conquistas que o emulador cria ao desbloquear a primeira (a varredura geral tem cache).
    if (isRunning(game)) {
      const known = new Set(files.map((file) => file.filePath.toLowerCase()));
      for (const file of findAchievementFiles(game)) {
        if (!known.has(file.filePath.toLowerCase())) files.push(file);
      }
    }
    for (const file of files) {
      await compareFile(game, file);
    }
    // Jogos que não informam conquistas: regras do progresso salvo (só relê se o save mudou).
    await syncSaveProgress(game, true).catch((error) => achievementsLogger.error("Progresso salvo", game.title, error));
  }
};

/** Arquivos de conquistas de um jogo no Windows, sem repetições. */
const windowsFilesFor = (
  game: Game,
  achievementFiles: Map<string, AchievementFile[]>,
  enableSteamAchievements: boolean
) => {
  const files: AchievementFile[] = [];
  for (const id of getAchievementIds(game)) files.push(...(achievementFiles.get(id) ?? []));
  files.push(...findAchievementFileInExecutableDirectory(game));
  if (enableSteamAchievements) files.push(...findAchievementFileInSteamPath(game));
  const seen = new Set<string>();
  return files.filter((file) => {
    const key = file.filePath.toLowerCase();
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
};

const watchAchievementsWithWine = async () => {
  const games = await gamesSublevel
    .values()
    .all()
    .then((games) =>
      gamesToCheck(
        games.filter(
          (game) =>
            !game.isDeleted &&
            !!Wine.getEffectivePrefixPath(game.winePrefixPath, game.objectId)
        )
      )
    );

  if (games.length === 0) return;

  const userPreferences = await db.get<string, UserPreferences | null>(
    levelKeys.userPreferences,
    {
      valueEncoding: "json",
    }
  );
  const enableSteamAchievements =
    userPreferences?.enableSteamAchievements ?? false;

  for (const game of games) {
    const gameAchievementFiles = findAchievementFiles(game);

    if (enableSteamAchievements) {
      gameAchievementFiles.push(...findAchievementFileInSteamPath(game));
    }

    const seen = new Set<string>();
    for (const file of gameAchievementFiles) {
      if (seen.has(file.filePath)) continue;
      seen.add(file.filePath);
      await compareFile(game, file);
    }
    await syncSaveProgress(game, true).catch((error) => achievementsLogger.error("Progresso salvo", game.title, error));
  }
};

const compareFltFolder = async (game: Game, file: AchievementFile) => {
  try {
    const currentAchievements = new Set(readdirSync(file.filePath));
    const previousAchievements = fltFiles.get(file.filePath);

    fltFiles.set(file.filePath, currentAchievements);
    if (
      !previousAchievements ||
      currentAchievements.difference(previousAchievements).size === 0
    ) {
      return;
    }

    achievementsLogger.log("Detected change in FLT folder", file.filePath);
    await processAchievementFileDiff(game, file);
  } catch (err) {
    achievementsLogger.error(err);
    fltFiles.set(file.filePath, new Set());
  }
};

const compareFile = (game: Game, file: AchievementFile) => {
  if (file.type === Cracker.flt) {
    return compareFltFolder(game, file);
  }

  let time: number;
  try {
    time = fs.statSync(file.filePath).mtimeMs;
  } catch {
    readFiles.forget(file.filePath);
    return;
  }
  if (!readFiles.needsRead(file.filePath, time)) return;
  achievementsLogger.log("Arquivo de conquistas novo ou alterado", file.filePath, time);
  // Um arquivo com problema não impede os dos outros jogos de serem vistos; ele é tentado de novo.
  return processAchievementFileDiff(game, file, time).catch((error) => {
    achievementsLogger.error("Conquistas não registradas agora", file.filePath, error);
    return 0;
  });
};

/** Conquistas desbloqueadas de um arquivo, cada uma com a origem (Goldberg, outro emulador ou Steam). */
const unlockedIn = (list: FileAchievement[], type: AchievementFile["type"]): UnlockedAchievement[] => {
  const origin = originOfFile(type);
  return list.flatMap(({ name, unlockTime }) => (unlockTime === null ? [] : [{ name, unlockTime, origin }]));
};

const processAchievementFileDiff = async (
  game: Game,
  file: AchievementFile,
  time?: number
) => {
  const list = parseAchievementFile(file.filePath, file.type);
  const achievements = unlockedIn(list, file.type);
  // Registra antes de marcar o arquivo como lido: se a gravação falhar, ele é relido.
  const added = achievements.length ? await mergeAchievements(game, achievements, true) : 0;
  await recordProgress(game, list);
  if (time !== undefined) readFiles.done(file.filePath, time, list.length > 0);
  return added;
};

export class AchievementWatcherManager {
  private static _hasFinishedPreSearch = false;

  public static get hasFinishedPreSearch() {
    return this._hasFinishedPreSearch;
  }

  public static readonly alreadySyncedGames: Map<string, boolean> = new Map();

  /** O process-watcher informa quais jogos estão abertos (evita import circular). */
  public static setRunningGamesSource(source: () => Iterable<string>) {
    runningGames = source;
  }

  /** Onde os jogos salvam (também evita import circular). */
  public static setSaveLocator(locate: LocateSaves) {
    locateSaves = locate;
  }

  public static async firstSyncWithRemoteIfNeeded(
    shop: GameShop,
    objectId: string
  ) {
    const gameKey = levelKeys.game(shop, objectId);
    if (this.alreadySyncedGames.get(gameKey)) return;

    this.alreadySyncedGames.set(gameKey, true);

    const game = await gamesSublevel.get(gameKey).catch(() => null);
    if (!game || game.isDeleted) return;

    const userPreferences = await db.get<string, UserPreferences | null>(
      levelKeys.userPreferences,
      {
        valueEncoding: "json",
      }
    );

    const gameAchievementFiles =
      process.platform === "win32"
        ? windowsFilesFor(game, findAllAchievementFiles(0), !!userPreferences?.enableSteamAchievements)
        : findAchievementFiles(game);

    if (process.platform !== "win32" && userPreferences?.enableSteamAchievements) {
      gameAchievementFiles.push(...findAchievementFileInSteamPath(game));
    }

    const unlockedAchievements: UnlockedAchievement[] = [];
    const progress: FileAchievement[] = [];

    for (const achievementFile of gameAchievementFiles) {
      const list = parseAchievementFile(achievementFile.filePath, achievementFile.type);
      unlockedAchievements.push(...unlockedIn(list, achievementFile.type));
      progress.push(...list.filter((item) => item.progress));
    }

    let newAchievements = await mergeAchievements(
      game,
      unlockedAchievements,
      false
    );
    await recordProgress(game, progress);
    newAchievements += await syncSaveProgress(game, false).catch(() => 0);

    if (newAchievements > 0) {
      this.notifyCombinedAchievementsUnlocked(1, newAchievements);
    }
  }

  public static watchAchievements() {
    if (!this.hasFinishedPreSearch) return;

    if (process.platform === "win32") {
      return watchAchievementsWindows();
    }

    return watchAchievementsWithWine();
  }

  private static async preProcessGameAchievementFiles(
    game: Game,
    gameAchievementFiles: AchievementFile[]
  ) {
    const unlockedAchievements: UnlockedAchievement[] = [];
    const progress: FileAchievement[] = [];
    for (const achievementFile of gameAchievementFiles) {
      // A data é vista antes de ler: se o emulador gravar durante a leitura, o arquivo é relido.
      let time: number | null = null;
      try {
        time = fs.statSync(achievementFile.filePath).mtimeMs;
      } catch {
        /* o arquivo ainda não existe */
      }
      const list = parseAchievementFile(achievementFile.filePath, achievementFile.type);
      const parsedAchievements = unlockedIn(list, achievementFile.type);
      if (time !== null && achievementFile.type !== Cracker.flt) {
        readFiles.done(achievementFile.filePath, time, list.length > 0);
      }
      progress.push(...list.filter((item) => item.progress));

      if (parsedAchievements.length) {
        unlockedAchievements.push(...parsedAchievements);

        achievementsLogger.log(
          "Achievement file for",
          game.title,
          achievementFile.filePath,
          parsedAchievements
        );
      }
    }

    const added = unlockedAchievements.length ? await mergeAchievements(game, unlockedAchievements, false) : 0;
    await recordProgress(game, progress);
    return added;
  }

  private static async getGameAchievementFilesWindows() {
    const games = await gamesSublevel
      .values()
      .all()
      .then((games) => games.filter((game) => !game.isDeleted));

    const gameAchievementFilesMap = findAllAchievementFiles(0);

    const userPreferences = await db.get<string, UserPreferences | null>(
      levelKeys.userPreferences,
      {
        valueEncoding: "json",
      }
    );
    const enableSteamAchievements =
      userPreferences?.enableSteamAchievements ?? false;

    return Promise.all(
      games.map(async (game) => ({
        game,
        achievementFiles: windowsFilesFor(game, gameAchievementFilesMap, enableSteamAchievements),
      }))
    );
  }

  private static async getGameAchievementFilesLinux() {
    const games = await gamesSublevel
      .values()
      .all()
      .then((games) => games.filter((game) => !game.isDeleted));

    const userPreferences = await db.get<string, UserPreferences | null>(
      levelKeys.userPreferences,
      {
        valueEncoding: "json",
      }
    );
    const enableSteamAchievements =
      userPreferences?.enableSteamAchievements ?? false;

    return Promise.all(
      games.map(async (game) => {
        const achievementFiles = findAchievementFiles(game);

        if (enableSteamAchievements) {
          achievementFiles.push(...findAchievementFileInSteamPath(game));
        }

        return { game, achievementFiles };
      })
    );
  }

  private static async notifyCombinedAchievementsUnlocked(
    totalNewGamesWithAchievements: number,
    totalNewAchievements: number
  ) {
    const userPreferences = await db.get<string, UserPreferences>(
      levelKeys.userPreferences,
      {
        valueEncoding: "json",
      }
    );

    const shouldUseCustomNotification =
      userPreferences.achievementCustomNotificationsEnabled !== false &&
      process.platform !== "darwin";

    // A janela das notificações abre sob demanda; sem ela (desligada), notificação do sistema.
    const shown =
      shouldUseCustomNotification &&
      (await WindowManager.sendToNotificationWindow(
        "on-combined-achievements-unlocked",
        1,
        totalNewGamesWithAchievements,
        totalNewAchievements,
        userPreferences.achievementCustomNotificationPosition ?? "top-left"
      ));

    if (!shown) {
      publishCombinedNewAchievementNotification(
        totalNewAchievements,
        totalNewGamesWithAchievements
      );
    }
  }

  public static async preSearchAchievements() {
    try {
      const gameAchievementFiles =
        process.platform === "win32"
          ? await this.getGameAchievementFilesWindows()
          : await this.getGameAchievementFilesLinux();

      const newAchievementsCount = await Promise.all(
        gameAchievementFiles.map(async ({ game, achievementFiles }) => {
          const fromFiles = await this.preProcessGameAchievementFiles(game, achievementFiles);
          const fromSaves = await syncSaveProgress(game, false).catch(() => 0);
          return fromFiles + fromSaves;
        })
      );

      const totalNewGamesWithAchievements = newAchievementsCount.filter(
        (achievements) => achievements
      ).length;

      const totalNewAchievements = newAchievementsCount.reduce(
        (acc, val) => acc + val,
        0
      );

      if (totalNewAchievements > 0) {
        await setTimeout(4000);
        this.notifyCombinedAchievementsUnlocked(
          totalNewGamesWithAchievements,
          totalNewAchievements
        );
      }
    } catch (err) {
      achievementsLogger.error("Error on preSearchAchievements", err);
    }

    this._hasFinishedPreSearch = true;
  }
}
