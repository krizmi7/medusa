import { shell } from "electron";
import { spawn } from "node:child_process";
import path from "node:path";
import { GameShop, type UserPreferences } from "@types";
import { db, gamesSublevel, levelKeys } from "@main/level";
import {
  WindowManager,
  logger,
  Umu,
  PowerSaveBlockerManager,
  Wine,
  NativeAddon,
} from "@main/services";
import { CommonRedistManager } from "@main/services/common-redist-manager";
import { needsVersionSwap, prepareVersionSaves } from "@main/services/game-versions";
import { ensureEmulatorAchievements } from "@main/services/achievements/emulator-setup";
import { useStoredDll } from "@main/services/achievements/achievement-tracking";
import { awaitGalaxy } from "@main/services/achievements/galaxy-service";
// Import estático de propósito: se este módulo só fosse carregado por import(), o empacotador criaria
// um pedaço compartilhado com o banco/logger que roda ANTES de bootstrap-paths e a Medusa abriria
// a pasta de dados errada (ver bootstrap-paths.ts).
import { COMPAT_DIR, compatLaunch, launchElevated, scheduleCompatDiagnosis } from "@main/services/compatibility";
import { parseExecutablePath } from "../events/helpers/parse-executable-path";
import { isGamemodeAvailable } from "./is-gamemode-available";
import { isMangohudAvailable } from "./is-mangohud-available";
import { resolveLaunchCommand } from "./resolve-launch-command";
import { l, lmsg } from "@shared/l";

export interface LaunchGameOptions {
  shop: GameShop;
  objectId: string;
  executablePath: string;
  launchOptions?: string | null;
}

const isWindowsExecutable = (executablePath: string) =>
  path.extname(executablePath).toLowerCase() === ".exe";

const launchNatively = async (
  executablePath: string,
  launchOptions?: string | null,
  useMangohud = false,
  useGamemode = false,
  onSpawn?: (child: ReturnType<typeof spawn>) => void,
  extraEnv: Record<string, string> = {}
) => {
  const workingDirectory = path.dirname(executablePath);
  const resolvedLaunchCommand = resolveLaunchCommand({
    baseCommand: executablePath,
    launchOptions,
    wrapperCommands: [
      ...(useGamemode ? ["gamemoderun"] : []),
      ...(useMangohud ? ["mangohud"] : []),
    ],
  });

  if (
    (!onSpawn || !isWindowsExecutable(executablePath)) &&
    resolvedLaunchCommand.command === executablePath &&
    resolvedLaunchCommand.args.length === 0 &&
    Object.keys(resolvedLaunchCommand.env).length === 0 &&
    Object.keys(extraEnv).length === 0
  ) {
    const error = await shell.openPath(executablePath);
    if (error) throw Error(error);
    return;
  }

  const processRef = spawn(
    resolvedLaunchCommand.command,
    resolvedLaunchCommand.args,
    {
      shell: false,
      detached: true,
      stdio: "ignore",
      cwd: workingDirectory,
      env: {
        ...process.env,
        ...extraEnv,
        ...resolvedLaunchCommand.env,
      },
    }
  );

  await new Promise<void>((resolve, reject) => {
    processRef.once("error", reject);
    processRef.once("spawn", () => {
      if (resolvedLaunchCommand.command === executablePath) onSpawn?.(processRef);
      processRef.unref();
      resolve();
    });
  }).catch(async (error: NodeJS.ErrnoException) => {
    if (process.platform !== "win32" || error.code !== "EACCES") throw error;
    // A Medusa: o jogo pede administrador. O processo elevado não herda o ambiente da Medusa (o
    // substituto do WMIC sumia do PATH e o jogo começava em System32 — era a tela preta do DDLC Plus).
    // O auxiliar medusa-run é aberto como administrador e abre o jogo com o PATH e a pasta certos.
    const elevated = await launchElevated(
      executablePath,
      resolvedLaunchCommand.args,
      workingDirectory,
      Object.keys(extraEnv).length ? COMPAT_DIR : null
    );
    if (elevated) return;
    if (launchOptions) throw error;
    const detail = await shell.openPath(executablePath);
    if (detail) throw Error(detail);
  });
};

const launchWithWine = async (
  executablePath: string,
  launchOptions?: string | null,
  useMangohud = false,
  useGamemode = false
): Promise<boolean> => {
  const workingDirectory = path.dirname(executablePath);
  const resolvedLaunchCommand = resolveLaunchCommand({
    baseCommand: "wine",
    baseArgs: [executablePath],
    launchOptions,
    wrapperCommands: [
      ...(useGamemode ? ["gamemoderun"] : []),
      ...(useMangohud ? ["mangohud"] : []),
    ],
  });

  return await new Promise<boolean>((resolve) => {
    const processRef = spawn(
      resolvedLaunchCommand.command,
      resolvedLaunchCommand.args,
      {
        shell: false,
        detached: true,
        stdio: "ignore",
        cwd: workingDirectory,
        env: {
          ...process.env,
          ...resolvedLaunchCommand.env,
        },
      }
    );

    processRef.once("spawn", () => {
      processRef.unref();
      resolve(true);
    });

    processRef.once("error", (error) => {
      logger.error("Failed to launch game with Wine", error);
      resolve(false);
    });
  });
};

const resolveProtonPathForLaunch = async (
  gameProtonPath?: string | null
): Promise<string | null> => {
  if (gameProtonPath && Umu.isValidProtonPath(gameProtonPath)) {
    return gameProtonPath;
  }

  const userPreferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, {
      valueEncoding: "json",
    })
    .catch(() => null);

  const defaultProtonPath = userPreferences?.defaultProtonPath;

  if (defaultProtonPath && Umu.isValidProtonPath(defaultProtonPath)) {
    return defaultProtonPath;
  }

  return null;
};

const cleanupStaleCompatibilityProcesses = async (
  objectId: string,
  winePrefixPath: string | null
) => {
  if (process.platform !== "linux" || !winePrefixPath) return;

  const defaultPrefixPath = Wine.getDefaultPrefixPathForGame(objectId);
  if (defaultPrefixPath !== winePrefixPath) return;

  const processes = await NativeAddon.listProcesses();

  const stalePids = processes
    .filter((runningProcess) => {
      const processPrefix = runningProcess.environ?.STEAM_COMPAT_DATA_PATH;
      if (processPrefix !== winePrefixPath) return false;

      const processExe = runningProcess.exe?.toLowerCase() ?? "";
      const processName = runningProcess.name.toLowerCase();

      return (
        processExe.includes("wine") ||
        processName.endsWith(".exe") ||
        processName === "wineserver"
      );
    })
    .map((runningProcess) => runningProcess.pid);

  if (!stalePids.length) return;

  logger.info("Killing stale compatibility processes before game launch", {
    objectId,
    winePrefixPath,
    stalePids,
  });

  for (const pid of stalePids) {
    try {
      process.kill(pid, "SIGKILL");
    } catch {
      // Ignore races and missing permissions.
    }
  }
};

/**
 * Shows the launcher window and launches the game executable
 * Shared between deep link handler and openGame event
 */
const pendingLaunches = new Map<string, Promise<void>>();
/** Depois de abrir, o processo demora alguns segundos para ser detectado: até lá, novos pedidos são ignorados. */
const LAUNCH_GRACE_MS = 10_000;
export const launchGame = (options: LaunchGameOptions): Promise<void> => {
  const key = levelKeys.game(options.shop, options.objectId);
  const pending = pendingLaunches.get(key);
  if (pending) return pending;
  const launch = performLaunch(options).then(
    (launched) => {
      if (launched) setTimeout(() => { if (pendingLaunches.get(key) === launch) pendingLaunches.delete(key); }, LAUNCH_GRACE_MS);
      else pendingLaunches.delete(key);
    },
    (error) => { pendingLaunches.delete(key); throw error; }
  );
  pendingLaunches.set(key, launch);
  return launch;
};

/** Abre a janela de abertura (uma por execução), verifica os saves e inicia o jogo. Devolve se o jogo foi iniciado. */
const performLaunch = async (options: LaunchGameOptions): Promise<boolean> => {
  const { shop, objectId, executablePath, launchOptions } = options;

  const parsedPath = parseExecutablePath(executablePath);

  const gameKey = levelKeys.game(shop, objectId);
  const game = await gamesSublevel.get(gameKey);
  const { gamesPlaytime, pendingExitSaves, trackLaunchedProcess } = await import("../services/process-watcher");
  // Jogo já em execução: não abre outra janela nem outra instância.
  if (gamesPlaytime.has(gameKey)) return false;
  const { gameSave, preferences, saveResultText } = await import("../services/libre-runtime");
  const driveSaves = !!game && process.platform === "win32" && (await preferences()).drive;
  // Medusa: jogo com várias versões — os saves da versão que vai abrir são colocados antes.
  const versionSwap = game ? await needsVersionSwap(game, parsedPath).catch(() => false) : false;
  const checkSaves = driveSaves || versionSwap;
  // Modo Lite: sem a janela de abertura (é uma página React inteira); o progresso aparece na
  // própria linha do jogo na janela compacta.
  const { isLiteMode } = await import("../services/lite-mode");
  const lite = isLiteMode();
  if (!lite) await WindowManager.createGameLauncherWindow(shop, objectId, checkSaves);
  const splash = lite ? null : WindowManager.gameLauncherWindow;
  const tell = (status: string, detail: string | null) => {
    if (lite) {
      const main = WindowManager.mainWindow;
      if (main && !main.isDestroyed()) main.webContents.send("on-lite-launch-progress", { id: gameKey, status, detail });
      return;
    }
    if (splash && !splash.isDestroyed()) splash.webContents.send("preflight-progress", { status, detail });
  };
  if (game && checkSaves) {
    let proceed = false;
    let result: string | null = null;
    try {
      if (!lite) await WindowManager.gameLauncherReady();
      if (pendingExitSaves.has(gameKey)) tell("saves-step", l("Terminando de enviar o save anterior"));
      await pendingExitSaves.get(gameKey);
      if (versionSwap) {
        const version = await prepareVersionSaves(game, parsedPath, (text) => tell("saves-step", text));
        if (version) result = l("Saves de “{{nome}}” prontos", { nome: lmsg(version.name) });
      }
      if (driveSaves) {
        const status = await gameSave({ ...game, executablePath: parsedPath }, "before", (text) => tell("saves-step", text));
        result = saveResultText[status] ? l(saveResultText[status]) : result;
        if (status === "adiado" || status === "conflito") return false;
        if (status === "sem-manifesto") throw Error("Escolha a pasta dos saves em Backups → Gerenciar arquivos.");
      }
      proceed = true;
    } catch (error) {
      logger.error("Cloud Save antes de jogar", gameKey, error);
      const { dialog } = await import("electron");
      const answer = await dialog.showMessageBox({ type: "warning", title: "Cloud Save",
        message: l("A verificação dos saves não terminou."), detail: lmsg(error instanceof Error ? error.message : String(error)),
        buttons: [l("Cancelar"), l("Jogar com o save local")], defaultId: 0, cancelId: 0 });
      proceed = answer.response === 1;
      if (!proceed) return false;
    } finally {
      if (lite) {
        tell(proceed ? "saves-ready" : "cancelled", result);
      } else if (splash && !splash.isDestroyed() && WindowManager.gameLauncherWindow === splash) {
        WindowManager.checkingGameSaves = false;
        if (proceed) tell("saves-ready", result);
        else WindowManager.closeGameLauncherWindow();
      }
    }
  }

  const userPreferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, {
      valueEncoding: "json",
    })
    .catch(() => null);

  const useMangohud =
    (userPreferences?.autoRunMangohud === true ||
      game?.autoRunMangohud === true) &&
    isMangohudAvailable();

  const useGamemode =
    (userPreferences?.autoRunGamemode === true ||
      game?.autoRunGamemode === true) &&
    isGamemodeAvailable();

  if (game) {
    await gamesSublevel.put(gameKey, {
      ...game,
      executablePath: parsedPath,
      launchOptions,
    });
  }

  // Conquistas: coloca a DLL do Goldberg guardada, se o jogo precisa dela, e completa a configuração antes de abrir
  // (no máximo 8 s cada; nunca impede o jogo de abrir).
  if (game) {
    await useStoredDll({ ...game, executablePath: parsedPath }).catch((error) => logger.warn("Conquistas: DLL mod", error));
    await Promise.race([
      ensureEmulatorAchievements({ ...game, executablePath: parsedPath }).catch((error) =>
        logger.warn("Conquistas: configuração do emulador", error)
      ),
      new Promise((resolve) => setTimeout(resolve, 8000)),
    ]);
    // Jogo da GOG: a Medusa já precisa estar atendendo quando ele procurar o Galaxy.
    await awaitGalaxy({ ...game, executablePath: parsedPath }).catch((error) => logger.warn("Conquistas: GOG", error));
  }


  // Run preflight check for common redistributables (Windows only)
  // Wrapped in try/catch to ensure game launch is never blocked
  if (process.platform === "win32") {
    try {
      logger.log("Starting preflight check for game launch", {
        shop,
        objectId,
      });
      const preflightPassed = await CommonRedistManager.runPreflight();
      logger.log("Preflight check result", { passed: preflightPassed });
    } catch (error) {
      logger.error(
        "Preflight check failed with error, continuing with launch",
        error
      );
    }
  }

  // Deixa a janela (e o resultado da verificação dos saves) visível por um instante antes do jogo abrir.
  if (!lite) await new Promise((resolve) => setTimeout(resolve, checkSaves ? 1000 : 1500));
  tell("launching", null);

  if (process.platform === "linux") {
    const isWindowsBinary = isWindowsExecutable(parsedPath);

    if (isWindowsBinary) {
      const protonPath = await resolveProtonPathForLaunch(game?.protonPath);
      const winePrefixPath = Wine.getEffectivePrefixPath(
        game?.winePrefixPath,
        objectId
      );

      await cleanupStaleCompatibilityProcesses(objectId, winePrefixPath);

      try {
        await Umu.launchExecutable(parsedPath, [], {
          winePrefixPath,
          protonPath,
          gameId: options.objectId,
          launchOptions,
          useGamemode,
          useMangohud,
        });
        PowerSaveBlockerManager.markCompatibilityLaunchStarted(gameKey);
        return true;
      } catch (error) {
        logger.error("Failed to launch game with umu-run, falling back", error);
      }

      const launchedWithWine = await launchWithWine(
        parsedPath,
        launchOptions,
        useMangohud,
        useGamemode
      );

      if (launchedWithWine) {
        PowerSaveBlockerManager.markCompatibilityLaunchStarted(gameKey);
        return true;
      }
    }

    await launchNatively(parsedPath, launchOptions, useMangohud, useGamemode);
    return true;
  }

  // A Medusa: camada de compatibilidade — substitutos no fim do PATH (ex.: wmic, removido do
  // Windows 11) e ajustes de abertura ligados para este jogo. Só para jogos da biblioteca.
  const compat = game ? await compatLaunch({ ...game, executablePath: parsedPath }, parsedPath) : null;
  if (compat?.applied.length) logger.info("Compatibilidade ao abrir", gameKey, compat.applied.join(", "));
  const effectiveLaunchOptions = [launchOptions, ...(compat?.args ?? [])].filter(Boolean).join(" ") || null;

  await launchNatively(parsedPath, effectiveLaunchOptions, useMangohud, useGamemode,
    game ? (child) => trackLaunchedProcess({ ...game, executablePath: parsedPath }, child) : undefined,
    compat?.env ?? {});
  if (game) scheduleCompatDiagnosis({ ...game, executablePath: parsedPath }, parsedPath);
  return true;
};
