// Deve vir antes de qualquer outro import (define a pasta de dados; ver o arquivo).
import "./bootstrap-paths";
import { app, BrowserWindow, net, protocol } from "electron";
import i18n from "i18next";
import path from "node:path";
import url from "node:url";
import { electronApp, optimizer } from "@electron-toolkit/utils";
import {
  logger,
  clearGamesPlaytime,
  WindowManager,
  Lock,
  PowerSaveBlockerManager,
} from "@main/services";
import resources from "@locales";
import { supportedLanguage } from "@shared/l-core";
import { PythonRPC } from "./services/python-rpc";
import { db, gamesSublevel, levelKeys } from "./level";
import { GameShop, UserPreferences } from "@types";
import { launchGame } from "./helpers";
import { loadState } from "./main";
import { initLiteModeAtStartup } from "./services/lite-mode";
import { currentGameRef } from "./services/library-duplicates";
import { cancelSaveChoices } from "./services/save-choice";
import { waitForSaveWork } from "./services/save-work";
import {
  applyPrivacyDefaults,
  applyPrivacySessionDefaults,
  releaseHydraProtocol,
} from "./services/privacy";

// Anonimato: sem "medusa/x.y.z" nem "Electron/…" na identificação dos pedidos.
applyPrivacyDefaults();

// Modo Lite salvo: decide antes do app ficar pronto (desligar a GPU só é possível agora).
initLiteModeAtStartup();


const gotTheLock = app.requestSingleInstanceLock();
if (!gotTheLock) app.quit();

if (process.platform !== "linux") {
  app.commandLine.appendSwitch("--no-sandbox");
}

// A Medusa: sem rasterização por GPU. A pintura da página passa a ser feita na CPU (em várias threads)
// e só a composição final usa a GPU; o processo de GPU deixa de acumular centenas de MB de blocos
// de pintura que o Chromium nunca devolve. Medido (catálogo → página de jogo → perfil → ajustes):
// GPU 486→228 MB no catálogo e total 1,61→1,33 GB no fim do roteiro, sem perder fluidez.
// O teto "force-gpu-mem-available-mb" foi testado e não teve efeito. Quem quiser o comportamento
// antigo pode abrir com --enable-gpu-rasterization.
if (
  !app.commandLine.hasSwitch("enable-gpu-rasterization") &&
  !app.commandLine.hasSwitch("disable-gpu-rasterization")
) {
  app.commandLine.appendSwitch("disable-gpu-rasterization");
}

i18n.init({
  resources,
  lng: "en",
  fallbackLng: "en",
  interpolation: {
    escapeValue: false,
  },
});

// "medusa" e o protocolo proprio; o segundo mantem funcionando atalhos criados por versoes de
// teste. A Medusa NAO registra mais "hydralauncher://" (protocolo do Hydra original): os
// links "Instalar" dos sites de fontes apontam para enderecos protegidos que a Medusa nao baixa, e
// assumir o protocolo so disputava os links com o Hydra. Fontes entram pelo arquivo .json.
const PROTOCOLS = ["medusa", "hydralivre"];
releaseHydraProtocol();
const isDeepLink = (arg: string) =>
  PROTOCOLS.some((protocol) => arg.startsWith(`${protocol}://`));
const isRunLink = (arg?: string) =>
  !!arg && PROTOCOLS.some((protocol) => arg.startsWith(`${protocol}://run`));

for (const protocol of PROTOCOLS) {
  if (process.defaultApp) {
    if (process.argv.length >= 2) {
      app.setAsDefaultProtocolClient(protocol, process.execPath, [
        path.resolve(process.argv[1]),
      ]);
    }
  } else {
    app.setAsDefaultProtocolClient(protocol);
  }
}

// This method will be called when Electron has finished
// initialization and is ready to create browser windows.
// Some APIs can only be used after this event occurs.
app.whenReady().then(async () => {
  electronApp.setAppUserModelId("org.medusa.launcher");
  applyPrivacySessionDefaults();

  protocol.handle("local", (request) => {
    const filePath = request.url.slice("local:".length);
    return net.fetch(url.pathToFileURL(decodeURI(filePath)).toString());
  });

  protocol.handle("gradient", (request) => {
    const gradientCss = decodeURIComponent(
      request.url.slice("gradient:".length)
    );

    // Parse gradient CSS safely without regex to prevent ReDoS
    let direction = "45deg";
    let color1 = "#4a90e2";
    let color2 = "#7b68ee";

    // Simple string parsing approach - more secure than regex
    if (
      gradientCss.startsWith("linear-gradient(") &&
      gradientCss.endsWith(")")
    ) {
      const content = gradientCss.slice(16, -1); // Remove "linear-gradient(" and ")"
      const parts = content.split(",").map((part) => part.trim());

      if (parts.length >= 3) {
        direction = parts[0];
        color1 = parts[1];
        color2 = parts[2];
      }
    }

    let x1 = "0%",
      y1 = "0%",
      x2 = "100%",
      y2 = "100%";

    if (direction === "to right") {
      y2 = "0%";
    } else if (direction === "to bottom") {
      x2 = "0%";
    } else if (direction === "45deg") {
      y1 = "100%";
      y2 = "0%";
    } else if (direction === "225deg") {
      x1 = "100%";
      x2 = "0%";
    } else if (direction === "315deg") {
      x1 = "100%";
      y1 = "100%";
      x2 = "0%";
      y2 = "0%";
    }
    // Note: "135deg" case removed as it uses all default values

    const svgContent = `
      <svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">
        <defs>
          <linearGradient id="grad" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}">
            <stop offset="0%" style="stop-color:${color1};stop-opacity:1" />
            <stop offset="100%" style="stop-color:${color2};stop-opacity:1" />
          </linearGradient>
        </defs>
        <rect width="100%" height="100%" fill="url(#grad)" />
      </svg>
    `;

    return new Response(svgContent, {
      headers: { "Content-Type": "image/svg+xml" },
    });
  });

  await loadState();

  const language = await db
    .get<string, string>(levelKeys.language, {
      valueEncoding: "utf8",
    })
    .catch(() => "en");

  i18n.changeLanguage(supportedLanguage(language));

  // Check if starting from a "run" deep link - don't show main window in that case
  const deepLinkArg = process.argv.find(isDeepLink);
  const isRunDeepLink = isRunLink(deepLinkArg);

  if (!process.argv.includes("--hidden") && !isRunDeepLink) {
    WindowManager.createMainWindow();
  }

  // Janela das notificações de conquista: aberta só quando precisa (jogo aberto ou conquista nova).
  WindowManager.createSystemTray(language || "en");
  // Versão Tauri: janela das notificações de conquista aberta já na inicialização (ver window-manager).
  if (process.env.MEDUSA_TAURI === "1") void WindowManager.createNotificationWindow();

  if (deepLinkArg) {
    handleDeepLinkPath(deepLinkArg);
  }
});

app.on("browser-window-created", (_, window) => {
  optimizer.watchWindowShortcuts(window);
});

const handleRunGame = async (shop: GameShop, objectId: string) => {
  const gameKey = levelKeys.game(shop, objectId);
  const game = await gamesSublevel.get(gameKey);

  if (!game?.executablePath) {
    logger.error("Game not found or no executable path", { shop, objectId });
    return;
  }

  const userPreferences = await db.get<string, UserPreferences | null>(
    levelKeys.userPreferences,
    { valueEncoding: "json" }
  );

  // Only open main window if setting is disabled
  if (!userPreferences?.hideToTrayOnGameStart) {
    WindowManager.createMainWindow();
  }

  await launchGame({
    shop,
    objectId,
    executablePath: game.executablePath,
    launchOptions: game.launchOptions,
  });
};

const handleDeepLinkPath = (uri?: string) => {
  if (!uri) return;

  try {
    const url = new URL(uri);

    if (url.host === "run") {
      const shop = url.searchParams.get("shop") as GameShop | null;
      const objectId = url.searchParams.get("objectId");

      if (shop && objectId) {
        void currentGameRef(shop, objectId).then((game) => handleRunGame(game.shop, game.objectId));
      }

      return;
    }

    if (url.host === "install-source") {
      // Medusa: fontes só por arquivo .json (Configurações → Downloads → Importar).
      logger.info("Link de instalação de fonte ignorado: importe o arquivo .json da fonte.");
      return;
    }

    if (url.host === "profile") {
      const userId = url.searchParams.get("userId");

      if (userId) {
        WindowManager.redirect(`profile/${userId}`);
      }

      return;
    }

    if (url.host === "install-theme") {
      const themeName = url.searchParams.get("theme");
      const authorId = url.searchParams.get("authorId");
      const authorName = url.searchParams.get("authorName");

      if (themeName && authorId && authorName) {
        WindowManager.redirect(
          `settings?theme=${themeName}&authorId=${authorId}&authorName=${authorName}`
        );
      }
    }
  } catch (error) {
    logger.error("Error handling deep link", uri, error);
  }
};

app.on("second-instance", (_event, commandLine) => {
  const deepLink = commandLine.find(isDeepLink);

  // Check if this is a "run" deep link - don't show main window in that case
  const isRunDeepLink = isRunLink(deepLink);

  if (!isRunDeepLink) {
    if (WindowManager.mainWindow) {
      if (WindowManager.mainWindow.isMinimized())
        WindowManager.mainWindow.restore();

      WindowManager.mainWindow.focus();
    } else {
      WindowManager.createMainWindow();
    }
  }

  handleDeepLinkPath(deepLink);
});

app.on("open-url", (_event, url) => {
  handleDeepLinkPath(url);
});

// Quit when all windows are closed, except on macOS. There, it's common
// for applications and their menu bar to stay active until the user quits
// explicitly with Cmd + Q.
app.on("window-all-closed", () => {
  WindowManager.mainWindow = null;
});

let canAppBeClosed = false;
let quitting = false;

/** Tempo máximo esperando saves em andamento antes de fechar mesmo assim (igual à troca do Modo Lite). */
const QUIT_TIMEOUT_MS = 60_000;

/**
 * Cada passo é independente: uma falha (ex.: o arquivo de trava já apagado da pasta temporária) não
 * pode impedir o encerramento. Antes, um erro aqui deixava a Medusa na bandeja sem nunca mais fechar.
 */
const beforeClose = async () => {
  const step = async (name: string, task: () => unknown) => {
    try {
      await task();
    } catch (error) {
      logger.error(`Encerramento: ${name}`, error);
    }
  };
  await step("trava", () => Lock.releaseLock());
  await step("energia", () => PowerSaveBlockerManager.reset());
  await step("downloads", () => PythonRPC.shutdown());
  await step("escolha de save", () => cancelSaveChoices());
  await step("tempo de jogo", () => clearGamesPlaytime());
  // Save sendo aplicado ou enviado agora: termina antes, para não ficar pela metade.
  await step("saves", () => waitForSaveWork());
};

app.on("before-quit", async (e) => {
  if (!canAppBeClosed) {
    e.preventDefault();
    if (quitting) return;
    quitting = true;
    const closed = await Promise.race([
      beforeClose().then(() => true),
      new Promise<boolean>((resolve) => setTimeout(() => resolve(false), QUIT_TIMEOUT_MS)),
    ]);
    if (!closed) logger.warn("Encerramento: a espera pelos saves passou do limite, fechando mesmo assim");
    canAppBeClosed = true;
    app.quit();
  }
});

app.on("activate", () => {
  // On OS X it's common to re-create a window in the app when the
  // dock icon is clicked and there are no other windows open.
  if (BrowserWindow.getAllWindows().length === 0) {
    WindowManager.createMainWindow();
  }
});

// In this file you can include the rest of your app's specific main process
// code. You can also put them in separate files and import them here.
