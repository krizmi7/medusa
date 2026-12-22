import { is } from "@electron-toolkit/utils";
import { safeOpenExternal } from "./privacy";
import { isStaging } from "@main/constants";
import { db, gamesSublevel, levelKeys } from "@main/level";
import icon from "@resources/icon.png?asset";
import trayIcon from "@resources/tray-icon.png?asset";
import { BRAND_ICON_DATA_URL, generateAchievementCustomNotificationTest } from "@shared";
import type {
  GameShop,
  AchievementCustomNotificationPosition,
  AchievementNotificationInfo,
  ScreenState,
  UserPreferences,
} from "@types";
import {
  BrowserWindow,
  Menu,
  MenuItem,
  MenuItemConstructorOptions,
  Tray,
  app,
  ipcMain,
  nativeImage,
  screen,
  shell,
} from "electron";
import { t } from "i18next";
import { orderBy, slice } from "lodash-es";
import path from "node:path";
import { logger } from "./logger";
import { isLiteMode } from "./lite-mode";
import { decimal, l } from "@shared/l";

export class WindowManager {
  public static mainWindow: Electron.BrowserWindow | null = null;
  public static notificationWindow: Electron.BrowserWindow | null = null;
  // A Medusa: a janela das notificações de conquista (uma interface React inteira, ~170 MB) só
  // existe quando precisa — durante os jogos (aberta ao detectar o jogo, então nada muda na hora da
  // conquista) e enquanto mostra notificações. Sem jogo aberto, fecha sozinha 1 min depois.
  private static notificationCreating: Promise<void> | null = null;
  private static notificationReady: Promise<boolean> | null = null;
  private static notificationBusyUntil = 0;
  private static notificationCloseTimer: NodeJS.Timeout | null = null;
  private static readonly notificationGames = new Set<string>();
  /** 5 s na tela + saída (achievement-notification.tsx), com folga. */
  private static readonly NOTIFICATION_ITEM_MS = 5_600;
  private static readonly NOTIFICATION_IDLE_MS = 60_000;
  public static gameLauncherWindow: Electron.BrowserWindow | null = null;
  private static bigPicture: Electron.BrowserWindow | null = null;
  private static deferredMainMaximize = false;

  private static readonly editorWindows: Map<string, BrowserWindow> = new Map();

  private static initialConfigInitializationMainWindow: Electron.BrowserWindowConstructorOptions =
    {
      width: 1200,
      height: 860,
      minWidth: 1024,
      minHeight: 720,
      backgroundColor: "#090c0b",
      titleBarStyle: process.platform === "linux" ? "default" : "hidden",
      icon,
      trafficLightPosition: { x: 16, y: 18 },
      // Medusa: sem barra de título própria; os botões da janela ficam sobre o cabeçalho (52 px).
      titleBarOverlay: {
        symbolColor: "#c9d6d1",
        color: "#00000000",
        height: 52,
      },
      webPreferences: {
        preload: path.join(__dirname, "../preload/index.mjs"),
        sandbox: false,
        // Som de conquista sem precisar de clique (a janela de notificação nunca recebe foco).
        autoplayPolicy: "no-user-gesture-required",
      },
      show: false,
    };

  private static formatVersionNumber(version: string) {
    return version.replaceAll(".", "-");
  }

  /**
   * Janelinhas (conquista, abertura do jogo, escolha de save): página própria, só com o que elas usam
   * (src/renderer/aviso.html). Antes cada uma carregava a interface inteira (7,5 MB de JavaScript), e a
   * das conquistas fica aberta o tempo todo.
   */
  private static async loadSmallWindow(window: BrowserWindow, hash: string) {
    if (is.dev && process.env["ELECTRON_RENDERER_URL"]) {
      await window.loadURL(`${process.env["ELECTRON_RENDERER_URL"]}/aviso.html#/${hash}`);
    } else {
      await window.loadFile(path.join(__dirname, "../renderer/aviso.html"), { hash });
    }
  }

  private static async loadWindowURL(window: BrowserWindow, hash: string = "") {
    // HMR for renderer base on electron-vite cli.
    // Load the remote URL for development or the local html file for production.
    if (is.dev && process.env["ELECTRON_RENDERER_URL"]) {
      window.loadURL(`${process.env["ELECTRON_RENDERER_URL"]}#/${hash}`);
    } else if (import.meta.env.MAIN_VITE_LAUNCHER_SUBDOMAIN) {
      // Try to load from remote URL in production
      try {
        await window.loadURL(
          `https://release-v${this.formatVersionNumber(app.getVersion())}.${import.meta.env.MAIN_VITE_LAUNCHER_SUBDOMAIN}#/${hash}`
        );
      } catch (error) {
        // Fall back to local file if remote URL fails
        logger.error(
          "Failed to load from MAIN_VITE_LAUNCHER_SUBDOMAIN, falling back to local file:",
          error
        );
        window.loadFile(path.join(__dirname, "../renderer/index.html"), {
          hash,
        });
      }
    } else {
      window.loadFile(path.join(__dirname, "../renderer/index.html"), {
        hash,
      });
    }
  }

  private static async loadMainWindowURL(hash: string = "") {
    if (!this.mainWindow) return;
    if (this.mainWindowIsLite) {
      await this.loadLiteWindowURL(this.mainWindow);
      return;
    }
    await this.loadWindowURL(this.mainWindow, hash);
  }

  /** Modo Lite: página própria, sem React (src/renderer/lite.html). */
  private static async loadLiteWindowURL(window: BrowserWindow) {
    if (is.dev && process.env["ELECTRON_RENDERER_URL"]) {
      await window.loadURL(`${process.env["ELECTRON_RENDERER_URL"]}/lite.html`);
    } else {
      await window.loadFile(path.join(__dirname, "../renderer/lite.html"));
    }
  }

  // ---- Modo Lite: janela compacta -------------------------------------------------------------
  private static mainWindowIsLite = false;
  private static readonly LITE_BOUNDS_KEY = "libre.liteWindowBounds";
  private static readonly LITE_DEFAULT = { width: 460, height: 720 };

  private static async loadLiteBounds(): Promise<Partial<Electron.Rectangle>> {
    const saved = await db
      .get<string, Electron.Rectangle | undefined>(this.LITE_BOUNDS_KEY, { valueEncoding: "json" })
      .catch(() => undefined);
    if (!saved?.width || !saved?.height) return { ...this.LITE_DEFAULT };
    // Só reaproveita a posição se ela ainda estiver dentro de alguma tela.
    const visible = screen.getAllDisplays().some(({ workArea: a }) =>
      saved.x !== undefined && saved.y !== undefined &&
      saved.x >= a.x - 40 && saved.y >= a.y - 40 && saved.x < a.x + a.width - 80 && saved.y < a.y + a.height - 80);
    return visible ? saved : { width: saved.width, height: saved.height };
  }

  /**
   * A posição é lida aqui, antes de qualquer espera: quem chama ao fechar tem só este instante, a
   * janela é destruída logo em seguida (por isso o tamanho nunca era guardado ao sair pelo X).
   */
  private static async saveMainWindowBounds(window: BrowserWindow, lite: boolean) {
    if (window.isDestroyed()) return;
    if (lite) {
      await db.put(this.LITE_BOUNDS_KEY, window.getNormalBounds(), { valueEncoding: "json" }).catch(() => null);
      return;
    }
    const isMaximized = window.isMaximized() ?? false;
    const screenConfig = isMaximized
      ? {
          x: undefined,
          y: undefined,
          height: this.initialConfigInitializationMainWindow.height ?? 860,
          width: this.initialConfigInitializationMainWindow.width ?? 1200,
          isMaximized: true,
        }
      : { ...window.getBounds(), isMaximized };
    await this.saveScreenConfig(screenConfig);
  }

  /**
   * Troca entre a interface completa e a do Modo Lite criando uma janela NOVA: o processo de
   * renderização antigo (com a interface completa e seus caches) é encerrado de verdade, em vez de
   * só navegar para outra página dentro dele.
   */
  public static async recreateMainWindow() {
    const previous = this.mainWindow;
    const wasVisible = !!previous && !previous.isDestroyed() && previous.isVisible();
    if (previous && !previous.isDestroyed()) {
      await this.saveMainWindowBounds(previous, this.mainWindowIsLite);
      previous.removeAllListeners("close");
      previous.setProgressBar(-1);
      this.mainWindow = null;
      previous.destroy();
    }
    await this.createMainWindow({ show: wasVisible || !previous });
  }

  private static disableMainWindowWhileBigPictureIsOpen() {
    const main = this.mainWindow;

    if (!main || main.isDestroyed()) return;

    main.setFocusable(false);
    main.setIgnoreMouseEvents(true);
    main.hide();
  }

  private static restoreMainWindowAfterBigPictureCloses() {
    const main = this.mainWindow;

    if (!main || main.isDestroyed()) return;

    main.setIgnoreMouseEvents(false);
    main.setFocusable(true);
    main.setSkipTaskbar(false);
  }

  public static sendToAppWindows(channel: string, ...args: unknown[]) {
    const windows = [this.mainWindow, this.bigPicture];

    for (const window of windows) {
      if (!window || window.isDestroyed()) continue;
      window.webContents.send(channel, ...args);
    }
  }

  public static sendDownloadsUpdated() {
    this.sendToAppWindows("on-downloads-updated");
  }

  private static async saveScreenConfig(configScreenWhenClosed: ScreenState) {
    await db.put(levelKeys.screenState, configScreenWhenClosed, {
      valueEncoding: "json",
    });
  }

  private static async loadScreenConfig() {
    const data = await db.get<string, ScreenState | undefined>(
      levelKeys.screenState,
      {
        valueEncoding: "json",
      }
    );
    return data ?? { isMaximized: false, height: 860, width: 1200 };
  }

  private static updateInitialConfig(
    newConfig: Partial<Electron.BrowserWindowConstructorOptions>
  ) {
    this.initialConfigInitializationMainWindow = {
      ...this.initialConfigInitializationMainWindow,
      ...newConfig,
    };
  }

  /**
   * A Medusa: a janela só é registrada depois de ler os ajustes (assíncrono). Duas chamadas nesse
   * intervalo (atalho clicado duas vezes enquanto abre, bandeja, link) criavam DUAS janelas
   * principais. Agora chamadas simultâneas esperam a mesma criação.
   */
  public static createMainWindow(options: { show?: boolean } = {}): Promise<void> {
    if (this.mainWindow) return Promise.resolve();
    this.mainWindowCreating ??= this.buildMainWindow(options).finally(() => {
      this.mainWindowCreating = null;
    });
    return this.mainWindowCreating;
  }

  private static mainWindowCreating: Promise<void> | null = null;

  private static async buildMainWindow({ show = true }: { show?: boolean } = {}) {
    if (this.mainWindow) return;
    const lite = isLiteMode();
    this.mainWindowIsLite = lite;

    const userPreferences = await db
      .get<string, UserPreferences | null>(levelKeys.userPreferences, {
        valueEncoding: "json",
      })
      .catch(() => null);

    const { isMaximized = false, ...configWithoutMaximized } =
      await this.loadScreenConfig();

    this.updateInitialConfig(configWithoutMaximized);

    this.mainWindow = new BrowserWindow(
      lite
        ? {
            ...this.initialConfigInitializationMainWindow,
            x: undefined,
            y: undefined,
            ...(await this.loadLiteBounds()),
            minWidth: 380,
            minHeight: 520,
            backgroundColor: "#090c0b",
            titleBarOverlay: { symbolColor: "#c9d6d1", color: "#00000000", height: 40 },
            webPreferences: {
              preload: path.join(__dirname, "../preload/index.mjs"),
              sandbox: false,
              spellcheck: false,
              backgroundThrottling: true,
            },
          }
        : this.initialConfigInitializationMainWindow
    );

    this.deferredMainMaximize = false;

    if (lite) {
      // Modo Lite: janela compacta, nunca maximizada nem em Big Picture.
    } else if (userPreferences?.launchInBigPicture) {
      this.mainWindow.setOpacity(0);
      this.mainWindow.setSkipTaskbar(true);
      if (isMaximized) {
        this.deferredMainMaximize = true;
      }
    } else if (isMaximized) {
      this.mainWindow.maximize();
    }

    this.mainWindow.webContents.session.webRequest.onBeforeSendHeaders(
      (details, callback) => {
        if (
          details.webContentsId !== this.mainWindow?.webContents.id ||
          details.url.includes("chatwoot")
        ) {
          return callback(details);
        }

        callback({
          requestHeaders: {
            ...details.requestHeaders,
            // O mesmo Chrome comum dos outros pedidos (privacy.ts). O pacote "user-agents" guardava
            // ~16 MB de navegadores na memória só para sortear este texto.
            "user-agent": app.userAgentFallback,
          },
        });
      }
    );

    this.mainWindow.webContents.session.webRequest.onHeadersReceived(
      (details, callback) => {
        if (
          details.webContentsId !== this.mainWindow?.webContents.id ||
          details.url.includes("featurebase") ||
          details.url.includes("chatwoot")
        ) {
          return callback(details);
        }

        const headers = {
          "access-control-allow-origin": ["*"],
          "access-control-allow-methods": ["GET, POST, PUT, DELETE, OPTIONS"],
          "access-control-expose-headers": ["ETag"],
          "access-control-allow-headers": [
            "Content-Type, Authorization, X-Requested-With, If-None-Match",
          ],
        };

        if (details.method === "OPTIONS") {
          return callback({
            cancel: false,
            responseHeaders: {
              ...details.responseHeaders,
              ...headers,
            },
            statusLine: "HTTP/1.1 200 OK",
          });
        }

        return callback({
          responseHeaders: {
            ...details.responseHeaders,
            ...headers,
          },
        });
      }
    );

    const initialHash = userPreferences?.launchToLibraryPage ? "library" : "";
    const launchBigPicture = !lite && userPreferences?.launchInBigPicture;

    this.loadMainWindowURL(initialHash);
    this.mainWindow.removeMenu();

    this.mainWindow.on("ready-to-show", () => {
      if (!app.isPackaged || isStaging)
        WindowManager.mainWindow?.webContents.openDevTools();
      if (launchBigPicture) {
        void WindowManager.openBigPictureWindow();
      } else if (show) {
        WindowManager.mainWindow?.show();
      }
    });

    this.mainWindow.on("close", async () => {
      const mainWindow = this.mainWindow;
      this.mainWindow = null;

      let savingBounds: Promise<void> | null = null;
      if (mainWindow) {
        mainWindow.setProgressBar(-1);
        savingBounds = this.saveMainWindowBounds(mainWindow, lite).catch((error) =>
          logger.warn("Janela: tamanho e posição não guardados", error)
        );
      }

      const userPreferences = await db.get<string, UserPreferences>(
        levelKeys.userPreferences,
        {
          valueEncoding: "json",
        }
      ).catch(() => null);
      await savingBounds;

      // Padrão: o X fecha o Medusa. Só esconde na bandeja quem desmarcou a opção.
      if (userPreferences?.preferQuitInsteadOfHiding ?? true) {
        app.quit();
      }
    });

    this.mainWindow.webContents.setWindowOpenHandler((handler) => {
      void safeOpenExternal(handler.url);
      return { action: "deny" };
    });
  }

  public static closeBigPictureWindow() {
    if (this.bigPicture && !this.bigPicture.isDestroyed()) this.bigPicture.close();
  }

  public static async openBigPictureWindow() {
    if (isLiteMode()) return;
    if (this.bigPicture) {
      this.bigPicture.focus();
      return;
    }

    const targetDisplay = this.mainWindow?.isDestroyed()
      ? null
      : this.mainWindow
        ? screen.getDisplayMatching(this.mainWindow.getBounds())
        : screen.getPrimaryDisplay();
    const targetBounds =
      targetDisplay?.bounds ?? screen.getPrimaryDisplay().bounds;

    this.bigPicture = new BrowserWindow({
      x: targetBounds.x,
      y: targetBounds.y,
      width: targetBounds.width,
      height: targetBounds.height,
      backgroundColor: "#0a0a0a",
      icon,
      frame: false,
      fullscreen: true,
      show: false,
      webPreferences: {
        preload: path.join(__dirname, "../preload/index.mjs"),
        sandbox: false,
        // Som de conquista sem precisar de clique (a janela de notificação nunca recebe foco).
        autoplayPolicy: "no-user-gesture-required",
      },
    });

    this.bigPicture.removeMenu();

    if (!app.isPackaged || isStaging) {
      this.bigPicture.webContents.openDevTools();
    }

    this.loadWindowURL(this.bigPicture, "big-picture");

    this.bigPicture.once("ready-to-show", () => {
      const main = this.mainWindow;
      if (main && !main.isDestroyed()) {
        main.setOpacity(1);
        this.disableMainWindowWhileBigPictureIsOpen();
      }
      this.bigPicture?.setBounds(targetBounds);
      this.bigPicture?.show();
      this.bigPicture?.focus();
    });

    this.bigPicture.on("closed", () => {
      this.bigPicture = null;
      const main = this.mainWindow;
      if (main && !main.isDestroyed()) {
        this.restoreMainWindowAfterBigPictureCloses();
        if (WindowManager.deferredMainMaximize) {
          main.maximize();
          WindowManager.deferredMainMaximize = false;
        }
        main.show();
        main.focus();
      }
    });
  }

  private static readonly NOTIFICATION_WINDOW_WIDTH = 420;
  private static readonly NOTIFICATION_WINDOW_HEIGHT = 140;

  private static async getNotificationWindowPosition(
    position: AchievementCustomNotificationPosition | undefined
  ) {
    const display = screen.getPrimaryDisplay();
    const {
      x: displayX,
      y: displayY,
      width: displayWidth,
      height: displayHeight,
    } = display.bounds;

    if (position === "bottom-left") {
      return {
        x: displayX,
        y: displayY + displayHeight - this.NOTIFICATION_WINDOW_HEIGHT,
      };
    }

    if (position === "bottom-center") {
      return {
        x: displayX + (displayWidth - this.NOTIFICATION_WINDOW_WIDTH) / 2,
        y: displayY + displayHeight - this.NOTIFICATION_WINDOW_HEIGHT,
      };
    }

    if (position === "bottom-right") {
      return {
        x: displayX + displayWidth - this.NOTIFICATION_WINDOW_WIDTH,
        y: displayY + displayHeight - this.NOTIFICATION_WINDOW_HEIGHT,
      };
    }

    if (position === "top-left") {
      return {
        x: displayX,
        y: displayY,
      };
    }

    if (position === "top-center") {
      return {
        x: displayX + (displayWidth - this.NOTIFICATION_WINDOW_WIDTH) / 2,
        y: displayY,
      };
    }

    if (position === "top-right") {
      return {
        x: displayX + displayWidth - this.NOTIFICATION_WINDOW_WIDTH,
        y: displayY,
      };
    }

    return {
      x: displayX,
      y: displayY,
    };
  }

  public static sendAchievementToFocusedWindow(
    position: AchievementCustomNotificationPosition,
    achievements: AchievementNotificationInfo[]
  ): boolean {
    const candidates = [this.bigPicture, this.mainWindow];

    for (const window of candidates) {
      if (window && !window.isDestroyed() && window.isFocused()) {
        window.webContents.send(
          "on-achievement-unlocked-in-app",
          position,
          achievements
        );
        return true;
      }
    }

    return false;
  }

  /** Abre a janela das notificações (se as notificações próprias estiverem ligadas). */
  public static createNotificationWindow(): Promise<void> {
    if (this.notificationWindow) return Promise.resolve();
    // Duas chamadas ao mesmo tempo (jogo detectado + conquista) abrem uma janela só.
    this.notificationCreating ??= this.openNotificationWindow().finally(() => {
      this.notificationCreating = null;
    });
    return this.notificationCreating;
  }

  /**
   * Envia à janela das notificações, abrindo-a se preciso e esperando ela estar pronta para ouvir.
   * `items`: quantas notificações entram na fila (para saber quando ela pode fechar).
   * Devolve false quando não há janela (notificações próprias desligadas): use a do sistema.
   */
  public static async sendToNotificationWindow(channel: string, items: number, ...args: unknown[]): Promise<boolean> {
    try {
      await this.createNotificationWindow();
      const win = this.notificationWindow;
      const ready = this.notificationReady;
      if (!win || !ready || !(await ready) || win.isDestroyed()) return false;
      win.webContents.send(channel, ...args);
      this.notificationBusyUntil = Math.max(Date.now(), this.notificationBusyUntil) + Math.max(1, items) * this.NOTIFICATION_ITEM_MS;
      this.scheduleNotificationClose();
      return true;
    } catch (error) {
      logger.error("Janela de notificações", error);
      return false;
    }
  }

  /** Jogo detectado: a janela já fica aberta durante o jogo (a conquista aparece na hora). */
  public static notificationGameStarted(gameKey: string) {
    this.notificationGames.add(gameKey);
    void this.createNotificationWindow().catch((error) => logger.error("Janela de notificações", error));
  }

  /** Jogo fechado: sem outro jogo aberto, a janela fecha depois de mostrar o que falta + 1 min. */
  public static notificationGameClosed(gameKey: string) {
    this.notificationGames.delete(gameKey);
    this.scheduleNotificationClose();
  }

  private static scheduleNotificationClose() {
    if (this.notificationCloseTimer) clearTimeout(this.notificationCloseTimer);
    this.notificationCloseTimer = null;
    if (!this.notificationWindow) return;
    // Versão Tauri: a janela fica aberta desde a abertura da Medusa. Criar a janela do WebView2 com
    // um jogo já em tela cheia derrubava o jogo; aberta antes, ela não interfere.
    if (process.env.MEDUSA_TAURI === "1") return;
    const wait = Math.max(this.notificationBusyUntil - Date.now(), 0) + this.NOTIFICATION_IDLE_MS;
    this.notificationCloseTimer = setTimeout(() => {
      this.notificationCloseTimer = null;
      // Jogo aberto: continua aberta (o fechamento do jogo agenda de novo).
      if (this.notificationGames.size > 0) return;
      if (Date.now() < this.notificationBusyUntil) return this.scheduleNotificationClose();
      void this.closeNotificationWindow();
    }, wait);
  }

  private static async openNotificationWindow() {
    // Modo Lite: conquistas viram notificação do sistema (sem uma janela React a mais).
    if (this.notificationWindow || isLiteMode()) return;

    if (process.platform === "darwin" || process.platform === "linux") {
      return;
    }

    const userPreferences = await db.get<string, UserPreferences | undefined>(
      levelKeys.userPreferences,
      {
        valueEncoding: "json",
      }
    );

    if (
      userPreferences?.achievementNotificationsEnabled === false ||
      userPreferences?.achievementCustomNotificationsEnabled === false
    ) {
      return;
    }

    const { x, y } = await this.getNotificationWindowPosition(
      userPreferences?.achievementCustomNotificationPosition
    );

    if (this.notificationWindow) return;
    const win = new BrowserWindow({
      // Aparece só depois de carregada, sem pegar o foco (pode abrir com um jogo em tela cheia).
      show: false,
      transparent: true,
      maximizable: false,
      autoHideMenuBar: true,
      minimizable: false,
      backgroundColor: "#00000000",
      focusable: false,
      skipTaskbar: true,
      frame: false,
      width: this.NOTIFICATION_WINDOW_WIDTH,
      height: this.NOTIFICATION_WINDOW_HEIGHT,
      x,
      y,
      webPreferences: {
        preload: path.join(__dirname, "../preload/index.mjs"),
        sandbox: false,
        // Som de conquista sem precisar de clique (a janela de notificação nunca recebe foco).
        autoplayPolicy: "no-user-gesture-required",
      },
    });
    this.notificationWindow = win;
    win.setIgnoreMouseEvents(true);
    win.setAlwaysOnTop(true, "screen-saver", 1);

    // "Pronta" = a página já ouve as notificações (avisa por IPC). Sem o aviso em 10 s, segue assim mesmo.
    this.notificationReady = new Promise<boolean>((resolve) => {
      let done = false;
      const finish = (ok: boolean) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        ipcMain.removeListener("achievement-notification-ready", onReady);
        resolve(ok);
      };
      const onReady = (event: Electron.IpcMainEvent) => {
        if (!win.isDestroyed() && event.sender === win.webContents) finish(true);
      };
      const timer = setTimeout(() => finish(!win.isDestroyed()), 10_000);
      ipcMain.on("achievement-notification-ready", onReady);
      win.once("closed", () => finish(false));
    });
    void this.notificationReady.then((ok) => {
      if (ok && !win.isDestroyed()) win.showInactive();
    });
    win.on("closed", () => {
      if (this.notificationWindow !== win) return;
      this.notificationWindow = null;
      this.notificationReady = null;
    });

    void this.loadSmallWindow(win, "achievement-notification");

    if (!app.isPackaged || isStaging) {
      win.webContents.openDevTools();
    }
    this.scheduleNotificationClose();
  }

  public static async showAchievementTestNotification() {
    const userPreferences = await db.get<string, UserPreferences>(
      levelKeys.userPreferences,
      {
        valueEncoding: "json",
      }
    );

    const language = userPreferences.language ?? "en";
    const position =
      userPreferences.achievementCustomNotificationPosition ?? "top-left";
    // Medusa: o teste mostra também XP, raridade, platina e subida de nível.
    const testAchievements: AchievementNotificationInfo[] = [
      {
        ...generateAchievementCustomNotificationTest(t, language),
        points: 18,
        xp: 18,
        rarity: { id: "incomum", label: `${l("Incomum")} · ${l("{{percent}}% dos jogadores", { percent: 34 })}` },
      },
      {
        ...generateAchievementCustomNotificationTest(t, language, {
          isRare: true,
          isHidden: true,
        }),
        points: 245,
        xp: 245,
        rarity: { id: "mitica", label: `${l("Mítica")} · ${l("{{percent}}% dos jogadores", { percent: decimal(0.5) })}` },
      },
      {
        ...generateAchievementCustomNotificationTest(t, language, {
          isPlatinum: true,
        }),
        kind: "platinum",
        title: l("Jogo platinado"),
        description: l("Todas as {{count}} conquistas · bônus de {{xp}} XP", { count: 42, xp: 980 }),
        points: 980,
        xp: 980,
      },
      {
        kind: "level",
        title: l("Nível {{level}}", { level: 5 }),
        description: l("Você subiu de nível na Medusa"),
        isHidden: false,
        isRare: true,
        isPlatinum: false,
        iconUrl: BRAND_ICON_DATA_URL,
      },
    ];

    if (process.platform === "linux") {
      this.sendAchievementToFocusedWindow(position, testAchievements);
      return;
    }

    await this.sendToNotificationWindow(
      "on-achievement-unlocked",
      testAchievements.length,
      position,
      testAchievements
    );
  }

  public static async closeNotificationWindow() {
    if (this.notificationCloseTimer) clearTimeout(this.notificationCloseTimer);
    this.notificationCloseTimer = null;
    if (this.notificationWindow) {
      const win = this.notificationWindow;
      this.notificationWindow = null;
      this.notificationReady = null;
      if (!win.isDestroyed()) win.close();
    }
  }

  /** Ajustes das notificações mudaram: a próxima janela já abre com eles (posição, ligado/desligado). */
  public static async refreshNotificationWindow() {
    await this.closeNotificationWindow();
    if (this.notificationGames.size > 0) await this.createNotificationWindow();
  }

  public static openEditorWindow(themeId: string) {
    if (this.mainWindow) {
      const existingWindow = this.editorWindows.get(themeId);
      if (existingWindow) {
        if (existingWindow.isMinimized()) {
          existingWindow.restore();
        }
        existingWindow.focus();
        return;
      }

      const editorWindow = new BrowserWindow({
        width: 720,
        height: 720,
        minWidth: 600,
        minHeight: 540,
        backgroundColor: "#1c1c1c",
        titleBarStyle: process.platform === "linux" ? "default" : "hidden",
        icon,
        trafficLightPosition: { x: 16, y: 16 },
        titleBarOverlay: {
          symbolColor: "#DADBE1",
          color: "#151515",
          height: 34,
        },
        webPreferences: {
          preload: path.join(__dirname, "../preload/index.mjs"),
          sandbox: false,
        },
        show: false,
      });

      this.editorWindows.set(themeId, editorWindow);

      editorWindow.removeMenu();

      this.loadWindowURL(editorWindow, `theme-editor?themeId=${themeId}`);

      editorWindow.once("ready-to-show", () => {
        editorWindow.show();
        this.mainWindow?.webContents.openDevTools();
        if (!app.isPackaged || isStaging) {
          editorWindow.webContents.openDevTools();
        }
      });

      editorWindow.webContents.on("before-input-event", (_event, input) => {
        if (input.key === "F12") {
          this.mainWindow?.webContents.toggleDevTools();
        }
      });

      editorWindow.on("close", () => {
        this.mainWindow?.webContents.closeDevTools();
        this.editorWindows.delete(themeId);
      });
    }
  }

  public static closeEditorWindow(themeId?: string) {
    if (themeId) {
      const editorWindow = this.editorWindows.get(themeId);
      if (editorWindow) {
        editorWindow.close();
      }
    } else {
      this.editorWindows.forEach((editorWindow) => {
        editorWindow.close();
      });
    }
  }

  private static readonly GAME_LAUNCHER_WINDOW_WIDTH = 640;
  private static readonly GAME_LAUNCHER_WINDOW_HEIGHT = 300;

  public static checkingGameSaves = false;
  public static launchGameKey: string | null = null;

  public static async createGameLauncherWindow(shop: GameShop, objectId: string, checkSaves = false) {
    if (this.gameLauncherWindow) {
      this.gameLauncherWindow.close();
      this.gameLauncherWindow = null;
    }

    const display = screen.getPrimaryDisplay();
    const { width: displayWidth, height: displayHeight } = display.bounds;

    const x = Math.round((displayWidth - this.GAME_LAUNCHER_WINDOW_WIDTH) / 2);
    const y = Math.round(
      (displayHeight - this.GAME_LAUNCHER_WINDOW_HEIGHT) / 2
    );

    this.gameLauncherWindow = new BrowserWindow({
      width: this.GAME_LAUNCHER_WINDOW_WIDTH,
      height: this.GAME_LAUNCHER_WINDOW_HEIGHT,
      x,
      y,
      resizable: false,
      maximizable: false,
      minimizable: false,
      fullscreenable: false,
      frame: false,
      // Sem a borda/sombra do Windows em volta da janela (aparecia uma moldura clara).
      hasShadow: false,
      backgroundColor: "#0b0f0e",
      icon,
      skipTaskbar: false,
      webPreferences: {
        preload: path.join(__dirname, "../preload/index.mjs"),
        sandbox: false,
        // Som de conquista sem precisar de clique (a janela de notificação nunca recebe foco).
        autoplayPolicy: "no-user-gesture-required",
      },
      show: false,
    });

    const launcher = this.gameLauncherWindow;
    this.checkingGameSaves = checkSaves;
    this.launchGameKey = levelKeys.game(shop, objectId);
    launcher.removeMenu();

    void this.loadSmallWindow(
      this.gameLauncherWindow,
      `game-launcher?${new URLSearchParams({ shop, objectId, checkSaves: String(checkSaves) })}`
    );

    launcher.on("closed", () => {
      if (this.gameLauncherWindow !== launcher) return;
      this.gameLauncherWindow = null;
      this.launchGameKey = null;
      this.checkingGameSaves = false;
    });

    if (!app.isPackaged || isStaging) {
      this.gameLauncherWindow.webContents.openDevTools();
    }
  }

  /** Janela "Qual save vale?" (conflito entre este PC e o Google Drive). */
  public static createSaveChoiceWindow(token: string) {
    const display = screen.getPrimaryDisplay();
    const width = 760;
    const height = 520;
    const window = new BrowserWindow({
      width,
      height,
      x: Math.round((display.bounds.width - width) / 2),
      y: Math.round((display.bounds.height - height) / 2),
      resizable: false,
      maximizable: false,
      minimizable: false,
      fullscreenable: false,
      frame: false,
      hasShadow: false,
      alwaysOnTop: true,
      backgroundColor: "#0b0f0e",
      icon,
      title: l("Escolher save"),
      webPreferences: {
        preload: path.join(__dirname, "../preload/index.mjs"),
        sandbox: false,
      },
      show: true,
    });
    window.removeMenu();
    void this.loadSmallWindow(window, `save-choice?${new URLSearchParams({ token })}`);
    return window;
  }

  /** Espera a janela de abertura carregar (no máximo 3 s) para não perder as mensagens de progresso. */
  public static async gameLauncherReady() {
    const launcher = this.gameLauncherWindow;
    if (!launcher || launcher.isDestroyed() || !launcher.webContents.isLoading()) return;
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, 3000);
      launcher.webContents.once("did-finish-load", () => { clearTimeout(timer); setTimeout(resolve, 300); });
    });
  }

  public static showGameLauncherWindow() {
    if (this.gameLauncherWindow && !this.gameLauncherWindow.isDestroyed()) {
      this.gameLauncherWindow.show();
    }
  }

  public static closeGameLauncherWindow() {
    if (this.gameLauncherWindow) {
      this.gameLauncherWindow.close();
      this.gameLauncherWindow = null;
    }
  }

  public static openMainWindow() {
    if (this.bigPicture && !this.bigPicture.isDestroyed()) {
      this.bigPicture.focus();
      return;
    }

    if (this.mainWindow) {
      this.mainWindow.show();
      if (this.mainWindow.isMinimized()) {
        this.mainWindow.restore();
      }
      this.mainWindow.focus();
    } else {
      this.createMainWindow();
    }
  }

  public static redirect(hash: string) {
    if (isLiteMode()) {
      this.openMainWindow();
      return;
    }
    void this.openPage(hash).catch((error) => logger.error("Abrir página", hash, error));
  }

  /** Criar a janela é assíncrono: sem esperar por ela, o link abria a Medusa na página inicial. */
  private static async openPage(hash: string) {
    if (!this.mainWindow) await this.createMainWindow();
    void this.loadMainWindowURL(hash);

    if (this.bigPicture && !this.bigPicture.isDestroyed()) {
      return;
    }

    if (this.mainWindow?.isMinimized()) this.mainWindow.restore();
    this.mainWindow?.focus();
  }

  public static async createSystemTray(language: string) {
    let tray: Tray;

    if (process.platform === "darwin") {
      const macIcon = nativeImage
        .createFromPath(trayIcon)
        .resize({ width: 24, height: 24 });
      tray = new Tray(macIcon);
    } else {
      tray = new Tray(trayIcon);
    }

    const updateSystemTray = async () => {
      const games = await gamesSublevel
        .values()
        .all()
        .then((games) => {
          const filteredGames = games.filter(
            (game) =>
              !game.isDeleted && game.executablePath && game.lastTimePlayed
          );

          const sortedGames = orderBy(filteredGames, "lastTimePlayed", "desc");

          return slice(sortedGames, 0, 6);
        });

      const recentlyPlayedGames: Array<MenuItemConstructorOptions | MenuItem> =
        games.map(({ title, executablePath }) => ({
          label: title.length > 18 ? `${title.slice(0, 18)}…` : title,
          type: "normal",
          click: async () => {
            if (!executablePath) return;

            shell.openPath(executablePath);
          },
        }));

      const contextMenu = Menu.buildFromTemplate([
        {
          label: t("open", {
            ns: "system_tray",
            lng: language,
          }),
          type: "normal",
          click: () => {
            if (this.mainWindow) {
              this.mainWindow.show();
            } else {
              this.createMainWindow();
            }
          },
        },
        {
          type: "separator",
        },
        ...recentlyPlayedGames,
        {
          type: "separator",
        },
        {
          label: t("quit", {
            ns: "system_tray",
            lng: language,
          }),
          type: "normal",
          click: () => app.quit(),
        },
      ]);

      if (process.platform === "linux") {
        tray.setContextMenu(contextMenu);
      }

      return contextMenu;
    };

    const showContextMenu = async () => {
      const contextMenu = await updateSystemTray();
      tray.popUpContextMenu(contextMenu);
    };

    tray.setToolTip("Medusa");

    if (process.platform === "win32") {
      await updateSystemTray();

      tray.addListener("double-click", () => {
        if (this.mainWindow) {
          this.mainWindow.show();
        } else {
          this.createMainWindow();
        }
      });

      tray.addListener("right-click", showContextMenu);
    } else if (process.platform === "linux") {
      await updateSystemTray();

      tray.addListener("click", () => {
        if (this.mainWindow) {
          this.mainWindow.show();
        } else {
          this.createMainWindow();
        }
      });

      tray.addListener("right-click", showContextMenu);
    } else {
      tray.addListener("click", showContextMenu);
      tray.addListener("right-click", showContextMenu);
    }
  }
}
