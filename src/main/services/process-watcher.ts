import { WindowManager } from "./window-manager";
import { diagnoseGame } from "./compatibility";
import { createGame, trackGamePlaytime } from "./library-sync";
import type { Game, GameRunning, UserPreferences } from "@types";
import { loadExecutables, gameSave, notifySaveError, saveInfo, locateSaves } from "./libre-runtime";
import { learnSaveLocation } from "./save-locations";
import { storeVersionSaves } from "./game-versions";
import { db, gamesSublevel, levelKeys } from "@main/level";
import { CloudSync } from "./cloud-sync";
import { logger, networkLogger } from "./logger";
import { PowerSaveBlockerManager } from "./power-save-blocker";
import path from "node:path";
import type { ChildProcess } from "node:child_process";
import { AchievementWatcherManager } from "./achievements/achievement-watcher-manager";
import { INTERVALS } from "@main/constants";
import { Wine } from "./wine";
import { NativeAddon } from "./native-addon";
import { recordSavePlaytime, scheduleAccountSync } from "./libre-account";
import { awaitGalaxy, finishGalaxy } from "./achievements/galaxy-service";
import { countQuietTime, enableAutoSaveAchievements, settleDependency, watchDependency } from "./achievements/achievement-tracking";
import { notifyRenderer } from "./achievements/merge-achievements";

export const gamesPlaytime = new Map<
  string,
  { lastTick: number; firstTick: number; lastSyncTick: number }
>();
AchievementWatcherManager.setRunningGamesSource(() => gamesPlaytime.keys());
AchievementWatcherManager.setSaveLocator((game) => locateSaves(game));


export const pendingExitSaves = new Map<string, Promise<void>>();
const missingTicks = new Map<string, number>();
/** A interface já recebeu a lista vazia: sem jogo aberto não há o que avisar a cada 2 s. */
let runningListCleared = false;
const CLOSE_TICKS = 2;

/**
 * Depois que o jogo fecha: envio silencioso. A verificação de conflitos e a restauração ficam
 * só para antes de abrir o jogo; aqui o motor apenas compara o save com a última versão
 * sincronizada e envia se algo mudou (sem janela; notificação só quando envia ou falha).
 */
async function syncAfterClose(game: Game, sessionStart: number) {
  // Medusa: jogo cujos saves ainda não foram achados — procura o que ele gravou durante a partida.
  try {
    const info = await saveInfo(game);
    if (await learnSaveLocation(game, sessionStart, info.files.length > 0)) {
      logger.info("Saves: local aprendido na partida", game.title);
    }
  } catch (error) {
    logger.warn("Saves: procurar depois da partida", game.title, error);
  }
  try {
    const status = await gameSave(game, "after");
    logger.info("Cloud Save ao fechar", game.title, status);
  } catch (error) {
    logger.error("Cloud Save ao fechar", game.title, error);
    notifySaveError(error);
  }
  // Medusa: horas que o próprio jogo gravou no save (piso do tempo de jogo; nunca soma).
  try {
    await recordSavePlaytime(game);
  } catch (error) {
    logger.warn("Tempo de jogo: horas do save ao fechar", game.title, error);
  }
  // Medusa: RPG Maker com conquistas comprováveis pelo save passa a ser lido sozinho.
  await enableAutoSaveAchievements(game, locateSaves).catch(() => false);
  // A página do jogo mostra a situação de agora, mesmo sem conquista nova.
  await notifyRenderer(game);
  // Medusa: jogo com várias versões — guarda o progresso no cofre da versão que estava aberta.
  try {
    await storeVersionSaves(game);
  } catch (error) {
    logger.error("Versões: guardar saves ao fechar", game.title, error);
  }
}
const launchedProcesses = new Map<string, ChildProcess>();

export function trackLaunchedProcess(game: Game, child: ChildProcess) {
  const key = levelKeys.game(game.shop, game.objectId);
  launchedProcesses.set(key, child);
  child.once("exit", () => {
    if (launchedProcesses.get(key) === child) launchedProcesses.delete(key);
  });
  if (!gamesPlaytime.has(key)) onOpenGame(game);
}

interface ExecutableInfo {
  name: string;
  os: string;
  exe: string;
}

interface GameExecutables {
  [key: string]: ExecutableInfo[];
}

interface LinuxProcessInfo {
  name: string;
  cwd: string;
  exe: string;
  steamCompatDataPath: string | null;
}

const TICKS_TO_UPDATE_API = (3 * 60 * 1000) / INTERVALS.processWatcher; // 3 minutes
let currentTick = 1;

const platform = process.platform;

const logPlaytimeTrace = (
  event: string,
  game: Game,
  payload?: Record<string, unknown>
) => {
  networkLogger.info("[playtime-trace]", event, {
    gameKey: levelKeys.game(game.shop, game.objectId),
    shop: game.shop,
    objectId: game.objectId,
    remoteId: game.remoteId,
    localPlayTimeInMilliseconds: Math.trunc(game.playTimeInMilliseconds ?? 0),
    unsyncedDeltaPlayTimeInMilliseconds:
      game.unsyncedDeltaPlayTimeInMilliseconds ?? 0,
    lastTimePlayed:
      game.lastTimePlayed instanceof Date
        ? game.lastTimePlayed.toISOString()
        : game.lastTimePlayed,
    ...payload,
  });
};

const getGameExecutables = async () => {
  const gameExecutables = loadExecutables() as GameExecutables;

  Object.keys(gameExecutables).forEach((key) => {
    gameExecutables[key] = gameExecutables[key]
      .filter((executable) => {
        if (platform === "win32") {
          return executable.os === "win32";
        } else if (platform === "linux") {
          return executable.os === "linux" || executable.os === "win32";
        }

        return false;
      })
      .map((executable) => {
        return {
          name:
            platform === "win32"
              ? executable.name.replace(/\//g, "\\")
              : executable.name,
          os: executable.os,
          exe: executable.name.slice(executable.name.lastIndexOf("/") + 1),
        };
      });
  });

  return gameExecutables;
};

export const gameExecutables = await getGameExecutables();

const findGamePathByProcess = async (
  processMap: Map<string, Set<string>>,
  winePrefixMap: Map<string, string>,
  gameId: string
) => {
  const executables = gameExecutables[gameId];

  for (const executable of executables) {
    const executablewithoutExtension = executable.exe.replace(/\.exe$/i, "");

    const pathSet =
      processMap.get(executable.exe) ??
      processMap.get(executablewithoutExtension);

    if (pathSet) {
      for (const path of pathSet) {
        if (
          path.toLowerCase().endsWith(executable.name) ||
          path.toLowerCase().endsWith(executablewithoutExtension)
        ) {
          const gameKey = levelKeys.game("steam", gameId);
          const game = await gamesSublevel.get(gameKey);

          if (game) {
            const updatedGame: Game = {
              ...game,
              executablePath: path,
            };

            if (process.platform === "linux" && winePrefixMap.has(path)) {
              updatedGame.winePrefixPath = winePrefixMap.get(path)!;
            }

            await gamesSublevel.put(gameKey, updatedGame);
            logger.info("Set game path", gameKey, path);
          }
        }
      }
    }
  }
};

const getSystemProcessMap = async () => {
  const {
    processMap: rawMap,
    winePrefixMap: rawWineMap,
    linuxProcesses,
  } = await NativeAddon.getSystemProcessMap();

  const processMap = new Map<string, Set<string>>(
    Object.entries(rawMap).map(([k, v]) => [k, new Set(v)])
  );

  const winePrefixMap = new Map<string, string>(Object.entries(rawWineMap));

  return { processMap, winePrefixMap, linuxProcesses };
};

const hasLinuxCompatibilityProcessMatch = (
  game: Game,
  executablePath: string,
  linuxProcesses: LinuxProcessInfo[]
) => {
  if (path.extname(executablePath).toLowerCase() !== ".exe") {
    return false;
  }

  const executableName = path.basename(executablePath).toLowerCase();
  const executableNameWithoutExtension = executableName.replace(/\.exe$/i, "");
  const executableDirectory = path.dirname(executablePath).toLowerCase();
  const expectedWinePrefix = Wine.getEffectivePrefixPath(
    game.winePrefixPath,
    game.objectId
  )?.toLowerCase();

  return linuxProcesses.some((process) => {
    if (process.cwd !== executableDirectory) {
      return false;
    }

    if (
      expectedWinePrefix &&
      process.steamCompatDataPath &&
      process.steamCompatDataPath !== expectedWinePrefix
    ) {
      return false;
    }

    if (
      process.name === executableName ||
      process.name === executableNameWithoutExtension
    ) {
      return true;
    }

    const processRunsUnderWine = process.exe.includes("wine");

    return processRunsUnderWine && process.name.length > 0;
  });
};

export const watchProcesses = async () => {
  const games = await gamesSublevel
    .values()
    .all()
    .then((results) => {
      return results.filter((game) => game.isDeleted === false);
    });

  if (!games.length) return;

  const { processMap, winePrefixMap, linuxProcesses } =
    await getSystemProcessMap();

  // An unavailable process snapshot is not evidence that every game closed.
  if (processMap.size === 0 && platform === "win32") return;
  const isSteamOpen = processMap.has("steam.exe") || processMap.has("steam");
  for (const game of games) {
    const gameKey = levelKeys.game(game.shop, game.objectId);
    const executablePath = game.executablePath;
    if (!executablePath) {
      if (gameExecutables[game.objectId]) {
        await findGamePathByProcess(processMap, winePrefixMap, game.objectId);
      }

      continue;
    }

    const executable = executablePath
      .slice(executablePath.lastIndexOf(platform === "win32" ? "\\" : "/") + 1)
      .toLowerCase();

    const candidates = processMap.get(executable);
    let hasProcess = platform === "win32"
      ? launchedProcesses.has(gameKey) || Array.from(candidates ?? []).some(candidate =>
          path.normalize(candidate).toLowerCase() === path.normalize(executablePath).toLowerCase())
      : !!candidates?.has(executablePath);

    if (!hasProcess && platform === "linux") {
      hasProcess = hasLinuxCompatibilityProcessMatch(
        game,
        executablePath,
        linuxProcesses
      );
    }

    if (hasProcess) {
      missingTicks.delete(gameKey);
      if (gamesPlaytime.has(gameKey)) {
        onTickGame(game);
      } else {
        onOpenGame(game);
      }
      watchDependency(game, isSteamOpen, performance.now());
      void awaitGalaxy(game, true).catch((error) => logger.warn("Conquistas: GOG", game.title, error));
    } else if (gamesPlaytime.has(gameKey)) {
      // Um instante sem o processo (troca de janela, snapshot incompleto, launcher que reabre o
      // jogo) não fecha a sessão: só depois de CLOSE_TICKS verificações seguidas sem ele.
      const misses = (missingTicks.get(gameKey) ?? 0) + 1;
      if (misses >= CLOSE_TICKS) {
        missingTicks.delete(gameKey);
        onCloseGame(game);
      } else {
        missingTicks.set(gameKey, misses);
      }
    }
  }

  currentTick++;

  if (!gamesPlaytime.size && runningListCleared) return;

  if (WindowManager.mainWindow) {
    runningListCleared = !gamesPlaytime.size;
    const gamesRunning = Array.from(gamesPlaytime.entries()).map((entry) => {
      return {
        id: entry[0],
        sessionDurationInMillis: performance.now() - entry[1].firstTick,
      } as Pick<GameRunning, "id" | "sessionDurationInMillis">;
    });

    WindowManager.mainWindow.webContents.send("on-games-running", gamesRunning);
  }
};

/* Grava só os campos do tempo de jogo em cima do registro atual. O retrato do monitor é de instantes
   atrás: gravá-lo inteiro desfazia o que o usuário acabou de mudar com o jogo aberto (opções de
   abertura, capa, executável) e trazia de volta um jogo removido. */
const persistPlaytime = async (gameKey: string, updatedGame: Game) => {
  const current = await gamesSublevel.get(gameKey);

  if (!current) {
    await gamesSublevel.put(gameKey, updatedGame);
    return;
  }

  await gamesSublevel.put(gameKey, {
    ...current,
    playTimeInMilliseconds: updatedGame.playTimeInMilliseconds,
    lastTimePlayed: updatedGame.lastTimePlayed,
    unsyncedDeltaPlayTimeInMilliseconds:
      updatedGame.unsyncedDeltaPlayTimeInMilliseconds,
  });
};

function onOpenGame(game: Game) {
  const now = performance.now();
  const gameKey = levelKeys.game(game.shop, game.objectId);

  gamesPlaytime.set(gameKey, {
    lastTick: now,
    firstTick: now,
    lastSyncTick: now,
  });
  // Janela das notificações de conquista aberta durante o jogo (fecha depois que ele termina).
  WindowManager.notificationGameStarted(gameKey);

  logPlaytimeTrace("session-open", game, {
    performanceNow: now,
  });

  // On Linux, keep the launcher visible briefly and let it auto-close itself.
  if (process.platform !== "linux" && WindowManager.launchGameKey === gameKey) {
    WindowManager.closeGameLauncherWindow();
  }

  // Hide Hydra to tray on game startup if enabled
  db.get<string, UserPreferences | null>(levelKeys.userPreferences, {
    valueEncoding: "json",
  })
    .then((userPreferences) => {
      if (userPreferences?.hideToTrayOnGameStart) {
        WindowManager.mainWindow?.hide();
      }
    })
    .catch(() => {});

  // Conquistas: também para jogos personalizados (o AppID vem da instalação).
  AchievementWatcherManager.firstSyncWithRemoteIfNeeded(
    game.shop,
    game.objectId
  );

  if (game.shop === "custom") return;

  if (game.remoteId) {
    const deltaToSync = game.unsyncedDeltaPlayTimeInMilliseconds ?? 0;
    const syncTimestamp = new Date();

    logPlaytimeTrace("open-sync-track-request", game, {
      deltaToSync,
      syncTimestamp: syncTimestamp.toISOString(),
    });

    trackGamePlaytime(game, deltaToSync, syncTimestamp)
      .then(() => {
        logPlaytimeTrace("open-sync-track-success", game, {
          deltaToSync,
        });

        gamesSublevel.put(gameKey, {
          ...game,
          unsyncedDeltaPlayTimeInMilliseconds: 0,
        });
      })
      .catch((error) => {
        logPlaytimeTrace("open-sync-track-failed", game, {
          deltaToSync,
          error: error instanceof Error ? error.message : String(error),
        });
      });

  } else {
    const payload = { ...game, lastTimePlayed: new Date() };

    logPlaytimeTrace("open-sync-create-request", payload, {
      syncTimestamp:
        payload.lastTimePlayed instanceof Date
          ? payload.lastTimePlayed.toISOString()
          : payload.lastTimePlayed,
    });

    createGame(payload)
      .then(() => {
        logPlaytimeTrace("open-sync-create-success", payload);
      })
      .catch((error) => {
        logPlaytimeTrace("open-sync-create-failed", payload, {
          error: error instanceof Error ? error.message : String(error),
        });
      });
  }
}

function onTickGame(game: Game) {
  const now = performance.now();
  const gamePlaytime = gamesPlaytime.get(
    levelKeys.game(game.shop, game.objectId)
  )!;

  const delta = now - gamePlaytime.lastTick;

  const updatedGame: Game = {
    ...game,
    playTimeInMilliseconds: (game.playTimeInMilliseconds ?? 0) + delta,
    lastTimePlayed: new Date(),
  };

  void persistPlaytime(levelKeys.game(game.shop, game.objectId), updatedGame);

  gamesPlaytime.set(levelKeys.game(game.shop, game.objectId), {
    ...gamePlaytime,
    lastTick: now,
  });

  if (currentTick % TICKS_TO_UPDATE_API === 0 && game.shop !== "custom") {
    const deltaToSync =
      now -
      gamePlaytime.lastSyncTick +
      (game.unsyncedDeltaPlayTimeInMilliseconds ?? 0);

    logPlaytimeTrace("periodic-sync-request", game, {
      method: game.remoteId ? "track" : "create",
      deltaToSync,
      performanceNow: now,
      lastSyncTick: gamePlaytime.lastSyncTick,
      lastTick: gamePlaytime.lastTick,
    });

    const gamePromise = game.remoteId
      ? trackGamePlaytime(game, deltaToSync, game.lastTimePlayed!)
      : createGame(game);

    gamePromise
      .then(() => {
        logPlaytimeTrace("periodic-sync-success", game, {
          method: game.remoteId ? "track" : "create",
          deltaToSync,
        });

        void persistPlaytime(levelKeys.game(game.shop, game.objectId), {
          ...updatedGame,
          unsyncedDeltaPlayTimeInMilliseconds: 0,
        });
      })
      .catch((error) => {
        logPlaytimeTrace("periodic-sync-failed", game, {
          method: game.remoteId ? "track" : "create",
          deltaToSync,
          error: error instanceof Error ? error.message : String(error),
        });

        void persistPlaytime(levelKeys.game(game.shop, game.objectId), {
          ...updatedGame,
          unsyncedDeltaPlayTimeInMilliseconds: deltaToSync,
        });
      })
      .finally(() => {
        const active = gamesPlaytime.get(levelKeys.game(game.shop, game.objectId));
        if (!active || active.firstTick !== gamePlaytime.firstTick) return;
        gamesPlaytime.set(levelKeys.game(game.shop, game.objectId), {
          ...active,
          lastSyncTick: now,
        });
      });
  }
}

const onCloseGame = (game: Game) => {
  const gameKey = levelKeys.game(game.shop, game.objectId);
  const now = performance.now();
  const gamePlaytime = gamesPlaytime.get(gameKey)!;
  gamesPlaytime.delete(gameKey);
  void countQuietTime(game, now - gamePlaytime.firstTick).catch((error) => logger.warn("Conquistas: tempo de espera", game.title, error)).finally(() => finishGalaxy(game));
  void settleDependency(game).catch((error) => logger.warn("Conquistas: DLL mod ao fechar", game.title, error));
  PowerSaveBlockerManager.markGameClosed(gameKey);
  WindowManager.notificationGameClosed(gameKey);

  const delta = now - gamePlaytime.lastTick;

  logPlaytimeTrace("session-close", game, {
    performanceNow: now,
    delta,
    firstTick: gamePlaytime.firstTick,
    lastTick: gamePlaytime.lastTick,
    lastSyncTick: gamePlaytime.lastSyncTick,
  });

  const updatedGame: Game = {
    ...game,
    playTimeInMilliseconds: (game.playTimeInMilliseconds ?? 0) + delta,
    lastTimePlayed: new Date(),
  };

  void persistPlaytime(gameKey, updatedGame);
  // A Medusa: lê o registro do jogo ao fechar (compatibilidade: erros conhecidos e ajustes).
  void diagnoseGame(game).catch(() => undefined);
  // Backup da conta (tempo de jogo, conquistas) em até 1 minuto.
  scheduleAccountSync();
  // Medusa: com o Google Drive ativado, todo jogo sincroniza ao fechar.
  // Início da partida no relógio do Windows (os arquivos gravados nela têm data a partir daqui).
  const sessionStart = Date.now() - (now - gamePlaytime.firstTick);
  const sync = syncAfterClose(game, sessionStart);
  pendingExitSaves.set(gameKey, sync);
  void sync.finally(() => {
    if (pendingExitSaves.get(gameKey) === sync) pendingExitSaves.delete(gameKey);
  });
  if (game.automaticCloudSync) {
    void sync.then(() => CloudSync.uploadSaveGame(game.objectId, game.shop, null)).catch(notifySaveError);
  }

  if (game.shop === "custom") return;

  if (game.remoteId) {

    const deltaToSync =
      now -
      gamePlaytime.lastSyncTick +
      (game.unsyncedDeltaPlayTimeInMilliseconds ?? 0);

    logPlaytimeTrace("close-sync-track-request", game, {
      deltaToSync,
      syncTimestamp:
        game.lastTimePlayed instanceof Date
          ? game.lastTimePlayed.toISOString()
          : game.lastTimePlayed,
    });

    return trackGamePlaytime(game, deltaToSync, game.lastTimePlayed!)
      .then(() => {
        logPlaytimeTrace("close-sync-track-success", game, {
          deltaToSync,
        });

        return persistPlaytime(gameKey, {
          ...updatedGame,
          unsyncedDeltaPlayTimeInMilliseconds: 0,
        });
      })
      .catch((error) => {
        logPlaytimeTrace("close-sync-track-failed", game, {
          deltaToSync,
          error: error instanceof Error ? error.message : String(error),
        });

        return persistPlaytime(gameKey, {
          ...updatedGame,
          unsyncedDeltaPlayTimeInMilliseconds: deltaToSync,
        });
      });
  } else {
    logPlaytimeTrace("close-sync-create-request", game, {
      syncTimestamp:
        game.lastTimePlayed instanceof Date
          ? game.lastTimePlayed.toISOString()
          : game.lastTimePlayed,
    });

    return createGame(game)
      .then(() => {
        logPlaytimeTrace("close-sync-create-success", game);
      })
      .catch((error) => {
        logPlaytimeTrace("close-sync-create-failed", game, {
          error: error instanceof Error ? error.message : String(error),
        });
      });
  }
};

export const clearGamesPlaytime = async () => {
  for (const game of gamesPlaytime.keys()) {
    const gameData = await gamesSublevel.get(game);

    if (gameData) {
      await onCloseGame(gameData);
    }
  }

  await Promise.all(pendingExitSaves.values());
  gamesPlaytime.clear();
};
