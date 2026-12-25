"use strict";
/**
 * A Medusa (Tauri) — módulo "electron" para o processo principal.
 *
 * O código do processo principal da Medusa (src/main) foi escrito para o Electron. Na versão Tauri
 * ele roda num Node.js comum (runtime\node.exe), sem Chromium. Este arquivo substitui o pacote
 * "electron" na compilação (alias do esbuild) e implementa só a parte da API que a Medusa usa.
 *
 * Tudo o que mexe em janela, bandeja, diálogos, notificações, área de transferência e energia é
 * pedido ao executável Medusa.exe (Rust/Tauri) por um socket TCP local (127.0.0.1), com uma
 * mensagem JSON por linha. Chamadas síncronas do Electron (isMaximized, getBounds, getPath,
 * screen.getPrimaryDisplay…) leem um espelho do estado que o Medusa.exe mantém atualizado.
 *
 * Protocolo (uma linha JSON por mensagem):
 *   Node → Medusa.exe  {t:"hello",token}  {t:"call",id,m,a}  {t:"send",w,ch,args}  {t:"reply",id,ok,v|e}
 *   Medusa.exe → Node  {t:"ret",id,ok,v|e}  {t:"invoke",id,w,ch,args}  {t:"ipcsend",w,ch,args}  {t:"event",kind,...}
 */

const net = require("node:net");
const path = require("node:path");
const fs = require("node:fs");
const os = require("node:os");
const { EventEmitter } = require("node:events");
const { execFile, execFileSync } = require("node:child_process");

// ---------------------------------------------------------------------------------------------
// Inicialização: dados passados pelo Medusa.exe na variável MEDUSA_BOOT
// ---------------------------------------------------------------------------------------------

let boot = {};
try {
  boot = JSON.parse(process.env.MEDUSA_BOOT || "{}");
} catch {
  boot = {};
}
delete process.env.MEDUSA_BOOT; // não vaza para jogos e programas abertos pela Medusa

const isWin = process.platform === "win32";
const exePath = boot.exe || process.execPath;
const resourcesPath = boot.resources || path.join(path.dirname(exePath), "resources");

// O código da Medusa usa process.execPath para atalhos, protocolo e "iniciar com o Windows":
// precisa apontar para o Medusa.exe, não para o node.exe.
const nodeExecPath = process.execPath;
try {
  Object.defineProperty(process, "execPath", { value: exePath, writable: true, configurable: true });
} catch {
  /* mantém o original */
}
process.resourcesPath = resourcesPath;
process.argv = [exePath, ...(Array.isArray(boot.argv) ? boot.argv : [])];
process.versions.electron = process.versions.electron || "0.0.0-tauri";
process.type = "browser";
// Caminho do node.exe real, para quem precisar abrir outro processo Node.
process.env.MEDUSA_NODE_EXE = nodeExecPath;
// O código da Medusa usa isto para os ajustes próprios da versão Tauri.
process.env.MEDUSA_TAURI = "1";

// ---------------------------------------------------------------------------------------------
// Serialização (Uint8Array/Buffer/ArrayBuffer atravessam o JSON como base64)
// ---------------------------------------------------------------------------------------------

function encode(value, depth = 0) {
  if (depth > 64 || value === null || value === undefined) return value === undefined ? null : value;
  if (typeof value === "bigint") return Number(value);
  if (typeof value !== "object") return value;
  if (Buffer.isBuffer(value) || value instanceof Uint8Array) {
    return { __mds: "u8", b64: Buffer.from(value.buffer, value.byteOffset, value.byteLength).toString("base64") };
  }
  if (value instanceof ArrayBuffer) return { __mds: "u8", b64: Buffer.from(value).toString("base64") };
  if (ArrayBuffer.isView(value)) {
    return { __mds: "u8", b64: Buffer.from(value.buffer, value.byteOffset, value.byteLength).toString("base64") };
  }
  if (value instanceof Date) return value.toISOString();
  if (value instanceof Error) return { message: value.message, name: value.name, stack: value.stack };
  if (value instanceof Map) return encode(Object.fromEntries(value), depth + 1);
  if (value instanceof Set) return encode([...value], depth + 1);
  if (Array.isArray(value)) return value.map((item) => encode(item, depth + 1));
  if (typeof value.toJSON === "function") return encode(value.toJSON(), depth + 1);
  const out = {};
  for (const key of Object.keys(value)) {
    const item = value[key];
    if (item === undefined || typeof item === "function" || typeof item === "symbol") continue;
    out[key] = encode(item, depth + 1);
  }
  return out;
}

function decode(value) {
  if (value === null || typeof value !== "object") return value;
  if (Array.isArray(value)) return value.map(decode);
  if (value.__mds === "u8" && typeof value.b64 === "string") {
    const buffer = Buffer.from(value.b64, "base64");
    return new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength);
  }
  const out = {};
  for (const key of Object.keys(value)) out[key] = decode(value[key]);
  return out;
}

// ---------------------------------------------------------------------------------------------
// Ligação com o Medusa.exe
// ---------------------------------------------------------------------------------------------

class Bridge extends EventEmitter {
  constructor() {
    super();
    this.seq = 0;
    this.pending = new Map();
    this.queue = [];
    this.socket = null;
    this.buffer = "";
    this.connected = false;
    this.closing = false;
  }

  connect() {
    if (!boot.port) {
      // Sem Medusa.exe (testes): responde às chamadas com valores neutros.
      this.offline = true;
      setImmediate(() => this.emit("event", { kind: "ready" }));
      return;
    }
    const socket = net.createConnection({ host: "127.0.0.1", port: boot.port });
    socket.setNoDelay(true);
    socket.setEncoding("utf8");
    socket.on("connect", () => {
      this.socket = socket;
      this.connected = true;
      socket.write(JSON.stringify({ t: "hello", token: boot.token, pid: process.pid }) + "\n");
      for (const line of this.queue) socket.write(line);
      this.queue = [];
    });
    socket.on("data", (chunk) => this.onData(chunk));
    socket.on("close", () => {
      this.connected = false;
      // O Medusa.exe fechou: não há mais interface, encerra o processo principal.
      if (!this.closing) process.exit(0);
    });
    socket.on("error", (error) => {
      console.error("[medusa] ligação com o Medusa.exe falhou:", error && error.message);
      if (!this.connected) process.exit(1);
    });
  }

  write(message) {
    const line = JSON.stringify(message) + "\n";
    if (this.offline) return;
    if (this.socket && this.connected) this.socket.write(line);
    else this.queue.push(line);
  }

  /** Chamada com resposta. */
  call(method, args) {
    if (this.offline) return Promise.resolve(offlineAnswer(method, args));
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.write({ t: "call", id, m: method, a: args || {} });
    });
  }

  /** Chamada sem resposta (ordem garantida em relação às outras mensagens). */
  notify(method, args) {
    this.write({ t: "call", id: 0, m: method, a: args || {} });
  }

  onData(chunk) {
    // Mensagem grande chega em vários pedaços: só o pedaço novo é examinado (antes, tudo de novo).
    if (!chunk.includes("\n")) {
      this.buffer += chunk;
      return;
    }
    const lines = (this.buffer + chunk).split("\n");
    this.buffer = lines.pop();
    for (const line of lines) {
      if (!line.trim()) continue;
      let message;
      try {
        message = JSON.parse(line);
      } catch (error) {
        console.error("[medusa] mensagem inválida do Medusa.exe", error);
        continue;
      }
      try {
        this.handle(message);
      } catch (error) {
        console.error("[medusa] erro ao tratar mensagem", message && message.t, error);
      }
    }
  }

  handle(message) {
    switch (message.t) {
      case "ret": {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.ok) pending.resolve(message.v);
        else pending.reject(new Error(message.e || "Falha no Medusa.exe"));
        return;
      }
      case "invoke":
        void handleInvoke(message);
        return;
      case "ipcsend":
        handleIpcSend(message);
        return;
      case "event":
        this.emit("event", message);
        return;
      default:
        return;
    }
  }
}

function offlineAnswer(method) {
  if (method === "dialog.open") return { canceled: true, filePaths: [] };
  if (method === "dialog.save") return { canceled: true, filePath: undefined };
  if (method === "dialog.message") return { response: 0, checkboxChecked: false };
  if (method === "shell.openPath") return "";
  return null;
}

const bridge = new Bridge();

// ---------------------------------------------------------------------------------------------
// Telas (screen)
// ---------------------------------------------------------------------------------------------

let displays = normalizeDisplays(boot.displays);

function normalizeDisplays(list) {
  const fallback = [{ id: 1, bounds: { x: 0, y: 0, width: 1920, height: 1080 }, workArea: { x: 0, y: 0, width: 1920, height: 1040 }, scaleFactor: 1, primary: true }];
  if (!Array.isArray(list) || list.length === 0) list = fallback;
  return list.map((d, i) => {
    const bounds = d.bounds || { x: 0, y: 0, width: 1920, height: 1080 };
    const workArea = d.workArea || bounds;
    return {
      id: d.id ?? i + 1,
      label: d.label || d.name || `Tela ${i + 1}`,
      bounds: { ...bounds },
      workArea: { ...workArea },
      size: { width: bounds.width, height: bounds.height },
      workAreaSize: { width: workArea.width, height: workArea.height },
      scaleFactor: d.scaleFactor || 1,
      rotation: 0,
      internal: false,
      touchSupport: "unknown",
      monochrome: false,
      accelerometerSupport: "unknown",
      colorSpace: "",
      colorDepth: 24,
      depthPerComponent: 8,
      displayFrequency: 60,
      detected: true,
      primary: !!d.primary,
    };
  });
}

function overlap(a, b) {
  const x = Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x));
  const y = Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));
  return x * y;
}

const screen = Object.assign(new EventEmitter(), {
  getPrimaryDisplay() {
    return displays.find((d) => d.primary) || displays[0];
  },
  getAllDisplays() {
    return displays.slice();
  },
  getDisplayMatching(rect) {
    let best = screen.getPrimaryDisplay();
    let bestArea = -1;
    for (const display of displays) {
      const area = overlap(display.bounds, rect);
      if (area > bestArea) {
        best = display;
        bestArea = area;
      }
    }
    return best;
  },
  getDisplayNearestPoint(point) {
    return screen.getDisplayMatching({ x: point.x, y: point.y, width: 1, height: 1 });
  },
  getCursorScreenPoint() {
    return { x: 0, y: 0 };
  },
  dipToScreenPoint: (p) => p,
  screenToDipPoint: (p) => p,
});

function refreshDisplays() {
  bridge
    .call("screen.get", {})
    .then((list) => {
      if (Array.isArray(list) && list.length) displays = normalizeDisplays(list);
    })
    .catch(() => undefined);
}

// ---------------------------------------------------------------------------------------------
// Caminhos (app.getPath)
// ---------------------------------------------------------------------------------------------

const bootPaths = boot.paths || {};
const home = bootPaths.home || os.homedir();
const appDataDefault =
  bootPaths.appData || process.env.APPDATA || (isWin ? path.join(home, "AppData", "Roaming") : path.join(home, ".config"));
const productName = boot.name || "Medusa";

const paths = {
  home,
  appData: appDataDefault,
  // Pasta de dados já decidida pelo Medusa.exe (mesma regra de bootstrap-paths.ts: portátil,
  // pasta anterior ou "Medusa"). Assim ela vale desde o primeiro módulo carregado.
  userData: bootPaths.userData || path.join(appDataDefault, productName),
  temp: bootPaths.temp || os.tmpdir(),
  downloads: bootPaths.downloads || path.join(home, "Downloads"),
  documents: bootPaths.documents || path.join(home, "Documents"),
  desktop: bootPaths.desktop || path.join(home, "Desktop"),
  music: bootPaths.music || path.join(home, "Music"),
  pictures: bootPaths.pictures || path.join(home, "Pictures"),
  videos: bootPaths.videos || path.join(home, "Videos"),
  exe: exePath,
  module: exePath,
};

function getPath(name) {
  if (name === "sessionData") return paths.sessionData || paths.userData;
  if (name === "logs") return paths.logs || path.join(paths.userData, "logs");
  if (name === "crashDumps") return paths.crashDumps || path.join(paths.userData, "Crashpad");
  if (name === "recent") return path.join(paths.appData, "Microsoft", "Windows", "Recent");
  if (!(name in paths)) throw new Error(`Failed to get '${name}' path`);
  return paths[name];
}

// ---------------------------------------------------------------------------------------------
// ipcMain
// ---------------------------------------------------------------------------------------------

const invokeHandlers = new Map();
const ipcEmitter = new EventEmitter();
ipcEmitter.setMaxListeners(0);

const ipcMain = {
  handle(channel, handler) {
    if (invokeHandlers.has(channel)) {
      throw new Error(`Attempted to register a second handler for '${channel}'`);
    }
    invokeHandlers.set(channel, handler);
  },
  handleOnce(channel, handler) {
    invokeHandlers.set(channel, (...args) => {
      invokeHandlers.delete(channel);
      return handler(...args);
    });
  },
  removeHandler(channel) {
    invokeHandlers.delete(channel);
  },
  on(channel, listener) {
    ipcEmitter.on(channel, listener);
    return ipcMain;
  },
  once(channel, listener) {
    ipcEmitter.once(channel, listener);
    return ipcMain;
  },
  off(channel, listener) {
    ipcEmitter.off(channel, listener);
    return ipcMain;
  },
  removeListener(channel, listener) {
    ipcEmitter.removeListener(channel, listener);
    return ipcMain;
  },
  removeAllListeners(channel) {
    ipcEmitter.removeAllListeners(channel);
    return ipcMain;
  },
};

function senderFor(label) {
  const win = windows.get(label);
  if (win) return win.webContents;
  return orphanWebContents(label);
}

const orphans = new Map();
function orphanWebContents(label) {
  if (!orphans.has(label)) {
    const fake = { id: -1, send() {}, isDestroyed: () => true, getURL: () => "", __label: label };
    orphans.set(label, fake);
  }
  return orphans.get(label);
}

async function handleInvoke(message) {
  const sender = senderFor(message.w);
  const event = { sender, senderFrame: null, frameId: 0, processId: 0, type: "invoke" };
  const handler = invokeHandlers.get(message.ch);
  const reply = (ok, payload) =>
    bridge.write(ok ? { t: "reply", id: message.id, ok: true, v: encode(payload) } : { t: "reply", id: message.id, ok: false, e: payload });
  if (!handler) {
    reply(false, `No handler registered for '${message.ch}'`);
    return;
  }
  try {
    const args = decode(message.args || []);
    const result = await handler(event, ...args);
    reply(true, result === undefined ? null : result);
  } catch (error) {
    const text = error && error.message ? `${error.name || "Error"}: ${error.message}` : String(error);
    reply(false, text);
  }
}

function handleIpcSend(message) {
  const sender = senderFor(message.w);
  const event = {
    sender,
    senderFrame: null,
    frameId: 0,
    processId: 0,
    returnValue: undefined,
    reply: (channel, ...args) => sender.send(channel, ...args),
  };
  ipcEmitter.emit(message.ch, event, ...decode(message.args || []));
}

// ---------------------------------------------------------------------------------------------
// Janelas
// ---------------------------------------------------------------------------------------------

const windows = new Map(); // label -> BrowserWindow
let windowSeq = 0;
let webContentsSeq = 0;

const sessionStub = {
  webRequest: {
    onBeforeSendHeaders() {},
    onHeadersReceived() {},
    onBeforeRequest() {},
    onCompleted() {},
  },
  setUserAgent() {},
  getUserAgent: () => "",
  setSpellCheckerEnabled() {},
  setProxy: async () => undefined,
  clearCache: async () => undefined,
  clearStorageData: async () => undefined,
  setPermissionRequestHandler() {},
  setPermissionCheckHandler() {},
  on() {},
  protocol: { handle() {}, registerFileProtocol() {} },
};

class WebContents extends EventEmitter {
  constructor(win) {
    super();
    this.win = win;
    this.id = ++webContentsSeq;
    this.session = sessionStub;
    this.loading = false;
    this.url = "";
    this.openHandler = null;
  }

  send(channel, ...args) {
    if (this.win.destroyed) return;
    bridge.write({ t: "send", w: this.win.label, ch: channel, args: encode(args) });
  }

  isDestroyed() {
    return this.win.destroyed;
  }
  isLoading() {
    return this.loading;
  }
  isLoadingMainFrame() {
    return this.loading;
  }
  getURL() {
    return this.url;
  }
  getTitle() {
    return "Medusa";
  }
  isCrashed() {
    return false;
  }
  focus() {
    this.win.focus();
  }
  openDevTools() {
    bridge.notify("win.op", { label: this.win.label, op: "devtools", value: true });
  }
  closeDevTools() {
    bridge.notify("win.op", { label: this.win.label, op: "devtools", value: false });
  }
  toggleDevTools() {
    bridge.notify("win.op", { label: this.win.label, op: "devtools", value: null });
  }
  isDevToolsOpened() {
    return false;
  }
  setWindowOpenHandler(handler) {
    this.openHandler = handler;
  }
  setAudioMuted() {}
  setZoomFactor(factor) {
    bridge.notify("win.op", { label: this.win.label, op: "zoom", value: factor });
  }
  getZoomFactor() {
    return 1;
  }
  reload() {
    bridge.notify("win.op", { label: this.win.label, op: "reload" });
  }
  executeJavaScript(code) {
    return bridge.call("win.eval", { label: this.win.label, code });
  }
  setBackgroundThrottling() {}
  getOSProcessId() {
    return 0;
  }
  getProcessId() {
    return 0;
  }
}

function centerOn(display, width, height) {
  const area = display.workArea || display.bounds;
  return {
    x: Math.round(area.x + (area.width - width) / 2),
    y: Math.round(area.y + (area.height - height) / 2),
  };
}

function colorOf(value) {
  if (typeof value !== "string") return null;
  return value;
}

/** Converte as opções do Electron para o que o Medusa.exe entende. */
function windowOptions(label, opts, bounds) {
  const overlay = opts.titleBarOverlay && typeof opts.titleBarOverlay === "object" ? opts.titleBarOverlay : opts.titleBarOverlay ? {} : null;
  const frameless = opts.frame === false || (opts.titleBarStyle && opts.titleBarStyle !== "default") || !!overlay;
  return {
    label,
    x: bounds.x,
    y: bounds.y,
    width: bounds.width,
    height: bounds.height,
    minWidth: opts.minWidth || 0,
    minHeight: opts.minHeight || 0,
    maxWidth: opts.maxWidth || 0,
    maxHeight: opts.maxHeight || 0,
    decorations: !frameless,
    transparent: !!opts.transparent,
    shadow: opts.hasShadow !== false,
    resizable: opts.resizable !== false,
    maximizable: opts.maximizable !== false,
    minimizable: opts.minimizable !== false,
    closable: opts.closable !== false,
    fullscreen: !!opts.fullscreen,
    skipTaskbar: !!opts.skipTaskbar,
    alwaysOnTop: !!opts.alwaysOnTop,
    focusable: opts.focusable !== false,
    visible: opts.show !== false,
    backgroundColor: colorOf(opts.backgroundColor),
    title: opts.title || productName,
    overlay: overlay
      ? {
          height: overlay.height || 32,
          symbolColor: overlay.symbolColor || "#c9d6d1",
          color: overlay.color || "#00000000",
        }
      : null,
  };
}

class BrowserWindow extends EventEmitter {
  constructor(opts = {}) {
    super();
    this.id = ++windowSeq;
    this.label = `w${this.id}`;
    this.opts = { ...opts };
    this.destroyed = false;
    this.readyShown = false;

    const width = Math.round(opts.width || 800);
    const height = Math.round(opts.height || 600);
    let x = opts.x;
    let y = opts.y;
    if (typeof x !== "number" || typeof y !== "number" || Number.isNaN(x) || Number.isNaN(y)) {
      ({ x, y } = centerOn(screen.getPrimaryDisplay(), width, height));
    }
    const bounds = { x: Math.round(x), y: Math.round(y), width, height };
    this.state = {
      ...bounds,
      maximized: false,
      minimized: false,
      visible: opts.show !== false,
      focused: opts.show !== false && opts.focusable !== false,
      fullscreen: !!opts.fullscreen,
    };
    this.normalBounds = { ...bounds };
    this.webContents = new WebContents(this);
    windows.set(this.label, this);
    bridge.notify("win.create", windowOptions(this.label, opts, bounds));
    process.nextTick(() => app.emit("browser-window-created", { preventDefault() {} }, this));
  }

  static getAllWindows() {
    return [...windows.values()].filter((w) => !w.destroyed);
  }
  static getFocusedWindow() {
    return BrowserWindow.getAllWindows().find((w) => w.state.focused) || null;
  }
  static fromWebContents(webContents) {
    if (!webContents) return null;
    if (webContents.win) return webContents.win.destroyed ? null : webContents.win;
    return null;
  }
  static fromId(id) {
    return BrowserWindow.getAllWindows().find((w) => w.id === id) || null;
  }

  op(op, value) {
    if (this.destroyed) return;
    bridge.notify("win.op", { label: this.label, op, value });
  }

  // ---- carregamento ----
  loadURL(url) {
    return this.navigate({ url: String(url) });
  }

  loadFile(filePath, options = {}) {
    const page = path.basename(String(filePath));
    let hash = options.hash ? String(options.hash) : "";
    if (hash && !hash.startsWith("/")) hash = `/${hash}`;
    let query = "";
    if (options.query && typeof options.query === "object") {
      query = new URLSearchParams(options.query).toString();
    } else if (typeof options.search === "string") {
      query = options.search.replace(/^\?/, "");
    }
    return this.navigate({ page, hash, query });
  }

  navigate(target) {
    if (this.destroyed) return Promise.resolve();
    this.webContents.loading = true;
    this.webContents.url = target.url || `${target.page}${target.query ? "?" + target.query : ""}${target.hash ? "#" + target.hash : ""}`;
    bridge.notify("win.load", { label: this.label, ...target });
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, 30000);
      this.webContents.once("did-finish-load", () => {
        clearTimeout(timer);
        resolve();
      });
    });
  }

  // ---- visibilidade e foco ----
  show() {
    this.state.visible = true;
    this.state.minimized = false;
    if (this.opts.focusable !== false) this.state.focused = true;
    this.op("show");
  }
  showInactive() {
    this.state.visible = true;
    this.op("showInactive");
  }
  hide() {
    this.state.visible = false;
    this.state.focused = false;
    this.op("hide");
  }
  focus() {
    if (this.opts.focusable === false) return;
    this.state.focused = true;
    this.op("focus");
  }
  blur() {
    this.state.focused = false;
  }
  isVisible() {
    return !this.destroyed && this.state.visible && !this.state.minimized;
  }
  isFocused() {
    return !this.destroyed && this.state.focused;
  }
  isDestroyed() {
    return this.destroyed;
  }
  minimize() {
    this.state.minimized = true;
    this.state.focused = false;
    this.op("minimize");
  }
  isMinimized() {
    return this.state.minimized;
  }
  maximize() {
    this.state.maximized = true;
    this.op("maximize");
  }
  unmaximize() {
    this.state.maximized = false;
    this.op("unmaximize");
  }
  isMaximized() {
    return this.state.maximized;
  }
  restore() {
    this.state.minimized = false;
    this.state.visible = true;
    this.op("restore");
  }
  setFullScreen(flag) {
    this.state.fullscreen = !!flag;
    this.op("fullscreen", !!flag);
  }
  isFullScreen() {
    return this.state.fullscreen;
  }
  center() {
    const { x, y } = centerOn(screen.getDisplayMatching(this.getBounds()), this.state.width, this.state.height);
    this.setBounds({ x, y });
  }

  // ---- geometria ----
  getBounds() {
    return { x: this.state.x, y: this.state.y, width: this.state.width, height: this.state.height };
  }
  getNormalBounds() {
    return this.state.maximized || this.state.minimized || this.state.fullscreen ? { ...this.normalBounds } : this.getBounds();
  }
  getContentBounds() {
    return this.getBounds();
  }
  getSize() {
    return [this.state.width, this.state.height];
  }
  getPosition() {
    return [this.state.x, this.state.y];
  }
  setBounds(bounds) {
    const next = { ...this.getBounds(), ...bounds };
    Object.assign(this.state, next);
    if (!this.state.maximized && !this.state.fullscreen) this.normalBounds = { ...next };
    this.op("bounds", next);
  }
  setSize(width, height) {
    this.setBounds({ width, height });
  }
  setPosition(x, y) {
    this.setBounds({ x, y });
  }
  setMinimumSize(width, height) {
    this.op("minSize", { width, height });
  }

  // ---- aparência e comportamento ----
  setTitle(title) {
    this.op("title", String(title));
  }
  getTitle() {
    return this.opts.title || productName;
  }
  setOpacity(value) {
    this.opacity = value;
    this.op("opacity", value);
  }
  getOpacity() {
    return this.opacity ?? 1;
  }
  setSkipTaskbar(flag) {
    this.op("skipTaskbar", !!flag);
  }
  setFocusable(flag) {
    this.opts.focusable = !!flag;
    this.op("focusable", !!flag);
  }
  isFocusable() {
    return this.opts.focusable !== false;
  }
  setIgnoreMouseEvents(flag) {
    this.op("ignoreMouse", !!flag);
  }
  setAlwaysOnTop(flag) {
    this.op("alwaysOnTop", !!flag);
  }
  isAlwaysOnTop() {
    return !!this.opts.alwaysOnTop;
  }
  setProgressBar(progress) {
    this.op("progress", typeof progress === "number" ? progress : -1);
  }
  setResizable(flag) {
    this.op("resizable", !!flag);
  }
  setBackgroundColor() {}
  removeMenu() {}
  setMenu() {}
  setMenuBarVisibility() {}
  setAutoHideMenuBar() {}
  setIcon() {}
  flashFrame(flag) {
    this.op("flash", !!flag);
  }
  setVisibleOnAllWorkspaces() {}
  getNativeWindowHandle() {
    return Buffer.alloc(8);
  }

  // ---- fechar ----
  close() {
    if (this.destroyed) return;
    let prevented = false;
    const event = {
      preventDefault() {
        prevented = true;
      },
      get defaultPrevented() {
        return prevented;
      },
    };
    this.emit("close", event);
    if (prevented) return;
    this.finish();
  }

  destroy() {
    if (this.destroyed) return;
    this.finish();
  }

  finish() {
    this.destroyed = true;
    bridge.notify("win.destroy", { label: this.label });
    windows.delete(this.label);
    this.webContents.emit("destroyed");
    this.emit("closed");
    afterWindowClosed();
  }

  // ---- eventos vindos do Medusa.exe ----
  applyState(state) {
    if (!state) return;
    const wasMaximized = this.state.maximized;
    const wasMinimized = this.state.minimized;
    const wasFocused = this.state.focused;
    const moved = state.x !== this.state.x || state.y !== this.state.y;
    const resized = state.width !== this.state.width || state.height !== this.state.height;
    Object.assign(this.state, state);
    if (!this.state.maximized && !this.state.minimized && !this.state.fullscreen && this.state.width > 0) {
      this.normalBounds = this.getBounds();
    }
    if (this.state.maximized !== wasMaximized) this.emit(this.state.maximized ? "maximize" : "unmaximize");
    if (this.state.minimized !== wasMinimized) this.emit(this.state.minimized ? "minimize" : "restore");
    if (this.state.focused !== wasFocused) {
      this.emit(this.state.focused ? "focus" : "blur");
      if (this.state.focused) app.emit("browser-window-focus", {}, this);
    }
    if (moved) this.emit("move");
    if (resized) this.emit("resize");
  }

  onPageLoaded(url) {
    this.webContents.loading = false;
    if (url) this.webContents.url = url;
    this.webContents.emit("dom-ready");
    this.webContents.emit("did-finish-load");
    if (!this.readyShown) {
      this.readyShown = true;
      this.emit("ready-to-show");
    }
  }
}

function afterWindowClosed() {
  if (BrowserWindow.getAllWindows().length > 0) return;
  if (quitState.inProgress) return;
  if (app.listenerCount("window-all-closed") > 0) app.emit("window-all-closed");
  else app.quit();
}

// ---------------------------------------------------------------------------------------------
// Menu e bandeja
// ---------------------------------------------------------------------------------------------

let menuSeq = 0;
const menuClicks = new Map();

class MenuItem {
  constructor(options = {}) {
    Object.assign(this, options);
    this.type = options.type || (options.submenu ? "submenu" : "normal");
    this.enabled = options.enabled !== false;
    this.visible = options.visible !== false;
    this.checked = !!options.checked;
    if (options.submenu && !(options.submenu instanceof Menu)) this.submenu = Menu.buildFromTemplate(options.submenu);
    this.menuId = `m${++menuSeq}`;
  }
}

class Menu extends EventEmitter {
  constructor() {
    super();
    this.items = [];
  }
  static buildFromTemplate(template) {
    const menu = new Menu();
    for (const item of template || []) menu.append(item instanceof MenuItem ? item : new MenuItem(item));
    return menu;
  }
  static setApplicationMenu() {}
  static getApplicationMenu() {
    return null;
  }
  append(item) {
    this.items.push(item);
  }
  insert(position, item) {
    this.items.splice(position, 0, item);
  }
  popup() {}
  closePopup() {}
  serialize() {
    return this.items
      .filter((item) => item.visible !== false)
      .map((item) => {
        if (typeof item.click === "function") menuClicks.set(item.menuId, item);
        return {
          id: item.menuId,
          type: item.type === "separator" ? "separator" : item.type === "checkbox" || item.type === "radio" ? "checkbox" : item.submenu ? "submenu" : "normal",
          label: String(item.label || ""),
          enabled: item.enabled !== false,
          checked: !!item.checked,
          items: item.submenu ? item.submenu.serialize() : undefined,
        };
      });
  }
}

const trays = new Map();
let traySeq = 0;

function imagePath(image) {
  if (!image) return null;
  if (typeof image === "string") return image;
  if (image.__path) return image.__path;
  return null;
}

class Tray extends EventEmitter {
  constructor(image) {
    super();
    this.id = `tray${++traySeq}`;
    this.destroyed = false;
    trays.set(this.id, this);
    bridge.notify("tray.create", { id: this.id, icon: imagePath(image) });
    // O menu do botão direito é montado pelo próprio Windows a partir do último menu enviado.
    // A Medusa monta o menu quando recebe "right-click"; aqui ele é montado uma vez logo de início
    // para que o primeiro clique com o botão direito já mostre o menu.
    this.on("newListener", (name, listener) => {
      if (name === "right-click" && !this.primed) {
        this.primed = true;
        setTimeout(() => {
          try {
            const result = listener({}, this.getBounds());
            if (result && typeof result.catch === "function") result.catch(() => undefined);
          } catch {
            /* nada */
          }
        }, 300);
      }
    });
  }
  setToolTip(text) {
    bridge.notify("tray.tooltip", { id: this.id, text: String(text) });
  }
  setTitle() {}
  setImage(image) {
    bridge.notify("tray.icon", { id: this.id, icon: imagePath(image) });
  }
  setContextMenu(menu) {
    this.menu = menu;
    // O menu é refeito a cada clique com o botão direito. O que está na tela nesse momento ainda é o
    // anterior, então os itens dele continuam valendo; os mais antigos saem.
    const last = this.menuIds || new Set();
    for (const id of menuClicks.keys()) if (!last.has(id)) menuClicks.delete(id);
    const kept = new Set(menuClicks.keys());
    bridge.notify("tray.menu", { id: this.id, items: menu ? menu.serialize() : [] });
    this.menuIds = new Set([...menuClicks.keys()].filter((id) => !kept.has(id)));
  }
  popUpContextMenu(menu) {
    if (menu) this.setContextMenu(menu);
  }
  closeContextMenu() {}
  getBounds() {
    return { x: 0, y: 0, width: 0, height: 0 };
  }
  isDestroyed() {
    return this.destroyed;
  }
  destroy() {
    this.destroyed = true;
    trays.delete(this.id);
    bridge.notify("tray.destroy", { id: this.id });
  }
}

// ---------------------------------------------------------------------------------------------
// nativeImage
// ---------------------------------------------------------------------------------------------

function makeImage(filePath, dataUrl) {
  return {
    __path: filePath || null,
    __dataUrl: dataUrl || null,
    resize() {
      return this;
    },
    isEmpty() {
      return !this.__path && !this.__dataUrl;
    },
    getSize() {
      return { width: 0, height: 0 };
    },
    toPNG() {
      try {
        return this.__path ? fs.readFileSync(this.__path) : Buffer.alloc(0);
      } catch {
        return Buffer.alloc(0);
      }
    },
    toDataURL() {
      if (this.__dataUrl) return this.__dataUrl;
      const png = this.toPNG();
      return png.length ? `data:image/png;base64,${png.toString("base64")}` : "";
    },
    setTemplateImage() {},
  };
}

const nativeImage = {
  createFromPath: (filePath) => makeImage(filePath),
  createFromDataURL: (url) => makeImage(null, url),
  createFromBuffer: (buffer) => makeImage(null, `data:image/png;base64,${Buffer.from(buffer).toString("base64")}`),
  createEmpty: () => makeImage(null),
};

// ---------------------------------------------------------------------------------------------
// dialog, shell, clipboard, Notification, powerSaveBlocker, net
// ---------------------------------------------------------------------------------------------

function splitWindowArg(a, b) {
  if (a instanceof BrowserWindow) return [a, b || {}];
  return [null, a || {}];
}

const dialog = {
  async showOpenDialog(a, b) {
    const [win, options] = splitWindowArg(a, b);
    const result = await bridge.call("dialog.open", {
      parent: win ? win.label : null,
      title: options.title || null,
      defaultPath: options.defaultPath || null,
      buttonLabel: options.buttonLabel || null,
      filters: Array.isArray(options.filters) ? options.filters : [],
      properties: Array.isArray(options.properties) ? options.properties : ["openFile"],
    });
    return result || { canceled: true, filePaths: [] };
  },
  async showSaveDialog(a, b) {
    const [win, options] = splitWindowArg(a, b);
    const result = await bridge.call("dialog.save", {
      parent: win ? win.label : null,
      title: options.title || null,
      defaultPath: options.defaultPath || null,
      filters: Array.isArray(options.filters) ? options.filters : [],
    });
    return result || { canceled: true, filePath: undefined };
  },
  async showMessageBox(a, b) {
    const [win, options] = splitWindowArg(a, b);
    const buttons = Array.isArray(options.buttons) && options.buttons.length ? options.buttons.map(String) : ["OK"];
    const result = await bridge.call("dialog.message", {
      parent: win ? win.label : null,
      type: options.type || "none",
      title: options.title || productName,
      message: String(options.message || ""),
      detail: options.detail ? String(options.detail) : "",
      buttons,
      defaultId: typeof options.defaultId === "number" ? options.defaultId : 0,
      cancelId: typeof options.cancelId === "number" ? options.cancelId : buttons.length - 1,
      checkboxLabel: options.checkboxLabel || "",
      checkboxChecked: !!options.checkboxChecked,
    });
    return result || { response: typeof options.cancelId === "number" ? options.cancelId : 0, checkboxChecked: false };
  },
  showMessageBoxSync(a, b) {
    const [, options] = splitWindowArg(a, b);
    void dialog.showMessageBox(a, b);
    return typeof options.cancelId === "number" ? options.cancelId : 0;
  },
  showErrorBox(title, content) {
    bridge.notify("dialog.error", { title: String(title || productName), message: String(content || "") });
  },
  showOpenDialogSync() {
    return undefined;
  },
  showSaveDialogSync() {
    return undefined;
  },
};

function readShortcutLink(shortcutPath) {
  if (!isWin) throw new Error("readShortcutLink só existe no Windows");
  const script =
    "$ErrorActionPreference='Stop';$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:MDS_LNK);" +
    "[Console]::OutputEncoding=[Text.Encoding]::UTF8;" +
    "@{target=$s.TargetPath;args=$s.Arguments;cwd=$s.WorkingDirectory;description=$s.Description;icon=$s.IconLocation}|ConvertTo-Json -Compress";
  const output = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], {
    env: { ...process.env, MDS_LNK: shortcutPath },
    windowsHide: true,
    encoding: "utf8",
    timeout: 15000,
  });
  const data = JSON.parse(output.trim() || "{}");
  if (!data.target) throw new Error(`Failed to read shortcut link: ${shortcutPath}`);
  const [icon, iconIndex] = String(data.icon || "").split(",");
  return {
    target: data.target,
    args: data.args || "",
    cwd: data.cwd || "",
    description: data.description || "",
    icon: icon || "",
    iconIndex: Number(iconIndex) || 0,
    appUserModelId: "",
  };
}

const shell = {
  openExternal(url) {
    return bridge.call("shell.openExternal", { url: String(url) }).then(() => undefined);
  },
  async openPath(target) {
    const result = await bridge.call("shell.openPath", { path: String(target) });
    return typeof result === "string" ? result : "";
  },
  showItemInFolder(target) {
    bridge.notify("shell.showItemInFolder", { path: String(target) });
  },
  async trashItem(target) {
    await bridge.call("shell.trash", { path: String(target) });
  },
  beep() {},
  readShortcutLink,
  writeShortcutLink() {
    return false;
  },
};

let clipboardText = "";
const clipboard = {
  writeText(text) {
    clipboardText = String(text ?? "");
    bridge.notify("clipboard.write", { text: clipboardText });
  },
  readText() {
    return clipboardText;
  },
  clear() {
    clipboardText = "";
  },
};

let notificationSeq = 0;
const notifications = new Map();

class Notification extends EventEmitter {
  constructor(options = {}) {
    super();
    this.options = options;
    this.id = `n${++notificationSeq}`;
  }
  static isSupported() {
    return true;
  }
  show() {
    const icon = imagePath(this.options.icon);
    notifications.set(this.id, this);
    if (notifications.size > 50) notifications.delete(notifications.keys().next().value);
    bridge.notify("notify", {
      id: this.id,
      title: String(this.options.title || productName),
      body: String(this.options.body || ""),
      icon: icon && fs.existsSync(icon) ? icon : null,
      silent: !!this.options.silent,
    });
    setImmediate(() => this.emit("show"));
  }
  close() {
    notifications.delete(this.id);
    this.emit("close");
  }
}

let powerSeq = 0;
const powerBlockers = new Map();
function syncPower() {
  const types = [...powerBlockers.values()];
  bridge.notify("power.set", {
    display: types.includes("prevent-display-sleep"),
    system: types.length > 0,
  });
}
const powerSaveBlocker = {
  start(type) {
    const id = ++powerSeq;
    powerBlockers.set(id, type);
    syncPower();
    return id;
  },
  stop(id) {
    if (powerBlockers.delete(id)) syncPower();
    return true;
  },
  isStarted(id) {
    return powerBlockers.has(id);
  },
};

const electronNet = {
  fetch(input, init) {
    return globalThis.fetch(input, init);
  },
  isOnline() {
    return true;
  },
  get online() {
    return true;
  },
  request() {
    throw new Error("net.request não está disponível na Medusa (Tauri); use fetch");
  },
};

const protocol = {
  handle() {},
  unhandle() {},
  isProtocolHandled: () => false,
  registerSchemesAsPrivileged() {},
  registerFileProtocol() {
    return true;
  },
  registerBufferProtocol() {
    return true;
  },
  registerStringProtocol() {
    return true;
  },
  registerHttpProtocol() {
    return true;
  },
};

const session = {
  defaultSession: sessionStub,
  fromPartition: () => sessionStub,
};

// ---------------------------------------------------------------------------------------------
// app
// ---------------------------------------------------------------------------------------------

const switches = new Map();
const quitState = { inProgress: false, relaunch: null };
let readyResolve;
const readyPromise = new Promise((resolve) => {
  readyResolve = resolve;
});
let isReady = false;

function registryProtocol(protocolName, add) {
  if (!isWin) return Promise.resolve(false);
  const key = `HKCU\\Software\\Classes\\${protocolName}`;
  const run = (args) =>
    new Promise((resolve) => execFile("reg", args, { windowsHide: true }, (error) => resolve(!error)));
  if (!add) return run(["delete", key, "/f"]);
  const command = `"${exePath}" "%1"`;
  return run(["add", key, "/ve", "/d", `URL:${protocolName}`, "/f"])
    .then(() => run(["add", key, "/v", "URL Protocol", "/d", "", "/f"]))
    .then(() => run(["add", `${key}\\DefaultIcon`, "/ve", "/d", `"${exePath}",0`, "/f"]))
    .then(() => run(["add", `${key}\\shell\\open\\command`, "/ve", "/d", command, "/f"]));
}

// Medusa: memória dos processos medida pelo host (ver tauri/src-tauri/src/memory.rs).
let hostMetrics = [];
let hostMetricsAt = 0;
function refreshHostMetrics() {
  if (Date.now() - hostMetricsAt < 30_000) return;
  hostMetricsAt = Date.now();
  bridge
    .call("proc.metrics", {})
    .then((list) => {
      if (Array.isArray(list)) hostMetrics = list;
    })
    .catch(() => undefined);
}
// Primeira medição antes do primeiro registro de memória (3 min após abrir).
setTimeout(refreshHostMetrics, 150_000).unref?.();

const app = Object.assign(new EventEmitter(), {
  get name() {
    return productName;
  },
  set name(_value) {},
  get isPackaged() {
    return boot.isPackaged !== false;
  },
  userAgentFallback: "",
  commandLine: {
    appendSwitch(name, value) {
      switches.set(String(name).replace(/^--/, ""), value ?? "");
    },
    appendArgument() {},
    hasSwitch(name) {
      const key = String(name).replace(/^--/, "");
      return switches.has(key) || process.argv.some((arg) => arg === `--${key}` || arg.startsWith(`--${key}=`));
    },
    getSwitchValue(name) {
      const key = String(name).replace(/^--/, "");
      if (switches.has(key)) return String(switches.get(key));
      const arg = process.argv.find((item) => item.startsWith(`--${key}=`));
      return arg ? arg.slice(key.length + 3) : "";
    },
    removeSwitch(name) {
      switches.delete(String(name).replace(/^--/, ""));
    },
  },
  getName: () => productName,
  setName() {},
  getVersion: () => boot.version || "0.0.0",
  getAppPath: () => boot.appPath || path.join(resourcesPath, "app"),
  getPath,
  setPath(name, value) {
    paths[name] = value;
  },
  getLocale: () => boot.locale || Intl.DateTimeFormat().resolvedOptions().locale || "en-US",
  getSystemLocale: () => boot.locale || "en-US",
  getPreferredSystemLanguages: () => [boot.locale || "en-US"],
  getLocaleCountryCode: () => String(boot.locale || "en-US").split("-")[1] || "",
  whenReady: () => readyPromise,
  isReady: () => isReady,
  requestSingleInstanceLock: () => true, // o Medusa.exe garante uma única instância
  hasSingleInstanceLock: () => true,
  releaseSingleInstanceLock() {},
  setAsDefaultProtocolClient(protocolName) {
    void registryProtocol(protocolName, true);
    return true;
  },
  removeAsDefaultProtocolClient(protocolName) {
    void registryProtocol(protocolName, false);
    return true;
  },
  isDefaultProtocolClient: () => false,
  setAppUserModelId() {},
  disableHardwareAcceleration() {
    // Lido pelo Medusa.exe antes de abrir as janelas (arquivo libre\modo-leve).
  },
  disableDomainBlockingFor3DAPIs() {},
  setLoginItemSettings() {},
  getLoginItemSettings: () => ({ openAtLogin: false, openAsHidden: false, wasOpenedAtLogin: false }),
  // Medusa: que tipo de janela um programa aberto mostra ("window", "dialog" ou "none").
  windowKind(executable) {
    return bridge.call("proc.windows", { exe: String(executable) });
  },
  getAppMetrics() {
    // Medido pelo Medusa.exe (Toolhelp + GetProcessMemoryInfo): Host, Node, WebView2 e auxiliares.
    // getAppMetrics é síncrono no Electron: devolve a última medição (atualizada em segundo plano).
    refreshHostMetrics();
    if (hostMetrics.length) {
      return hostMetrics.map((item) => ({
        pid: item.pid,
        type: item.type,
        name: item.name,
        creationTime: 0,
        cpu: { percentCPUUsage: 0, idleWakeupsPerSecond: 0 },
        memory: item.memory,
      }));
    }
    const usage = process.memoryUsage();
    return [
      {
        pid: process.pid,
        type: "Node",
        creationTime: Date.now(),
        cpu: { percentCPUUsage: 0, idleWakeupsPerSecond: 0 },
        memory: { workingSetSize: Math.round(usage.rss / 1024), peakWorkingSetSize: Math.round(usage.rss / 1024), privateBytes: Math.round(usage.rss / 1024) },
      },
    ];
  },
  getGPUFeatureStatus: () => ({}),
  focus(options) {
    const win = BrowserWindow.getAllWindows().find((w) => w.state.visible);
    if (win && (!options || options.steal)) win.focus();
  },
  show() {},
  hide() {},
  setBadgeCount: () => true,
  addRecentDocument() {},
  clearRecentDocuments() {},
  setUserTasks: () => true,
  relaunch(options = {}) {
    quitState.relaunch = {
      args: Array.isArray(options.args) ? options.args.map(String) : null,
    };
  },
  quit() {
    if (quitState.inProgress) return;
    let prevented = false;
    const event = {
      preventDefault() {
        prevented = true;
      },
    };
    app.emit("before-quit", event);
    if (prevented) return;
    finishQuit(0);
  },
  exit(code = 0) {
    finishQuit(code, true);
  },
});

function finishQuit(code, force = false) {
  if (quitState.inProgress) return;
  if (!force) {
    let prevented = false;
    app.emit("will-quit", {
      preventDefault() {
        prevented = true;
      },
    });
    if (prevented) return;
  }
  quitState.inProgress = true;
  for (const win of BrowserWindow.getAllWindows()) {
    win.destroyed = true;
    windows.delete(win.label);
    win.emit("closed");
  }
  if (!force) app.emit("quit", {}, code);
  bridge.closing = true;
  bridge.notify("app.exit", { code, relaunch: quitState.relaunch });
  // Dá tempo para a mensagem sair antes de encerrar.
  setTimeout(() => process.exit(code), 400);
}

/**
 * Notificações do Windows: um app que não veio da Microsoft Store só mostra notificações se o
 * identificador dele (AppUserModelID) estiver registrado. O instalador do Electron fazia isso pelo
 * atalho do Menu Iniciar; aqui o registro é feito direto (HKCU, sem pedir administrador).
 */
function registerToastIdentity() {
  if (!isWin) return;
  const key = "HKCU\\Software\\Classes\\AppUserModelId\\org.medusa.launcher";
  const icon = path.join(resourcesPath, "icon.png");
  const run = (args) => new Promise((resolve) => execFile("reg", args, { windowsHide: true }, () => resolve()));
  void run(["add", key, "/v", "DisplayName", "/d", productName, "/f"]).then(() =>
    run(["add", key, "/v", "IconUri", "/d", icon, "/f"])
  );
}

// ---------------------------------------------------------------------------------------------
// Eventos do Medusa.exe
// ---------------------------------------------------------------------------------------------

bridge.on("event", (message) => {
  switch (message.kind) {
    case "ready":
      if (Array.isArray(message.displays)) displays = normalizeDisplays(message.displays);
      if (!isReady) {
        isReady = true;
        registerToastIdentity();
        app.emit("will-finish-launching");
        app.emit("ready", {}, {});
        readyResolve();
        setInterval(refreshDisplays, 15000).unref();
      }
      return;
    case "win-state": {
      const win = windows.get(message.label);
      if (win) win.applyState(message.state);
      return;
    }
    case "win-loaded": {
      const win = windows.get(message.label);
      if (win) win.onPageLoaded(message.url);
      return;
    }
    case "win-close-requested": {
      const win = windows.get(message.label);
      // A janela dos avisos não tem X: este pedido só vem de fora (taskkill, "fechar" de outro programa)
      // e o Windows costuma entregá-lo a ela. Antes só ela fechava e a Medusa continuava aberta.
      if (win && win.opts.focusable === false) app.quit();
      else if (win) win.close();
      else bridge.notify("win.destroy", { label: message.label });
      return;
    }
    case "win-destroyed": {
      // A janela sumiu sem passar por close() (por exemplo, o WebView2 caiu).
      const win = windows.get(message.label);
      if (win && !win.destroyed) {
        win.destroyed = true;
        windows.delete(win.label);
        win.emit("closed");
        afterWindowClosed();
      }
      return;
    }
    case "win-open-url": {
      // window.open / links target=_blank vindos da interface.
      const win = windows.get(message.label);
      const handler = win && win.webContents.openHandler;
      if (handler) {
        try {
          handler({ url: message.url, frameName: "", features: "", disposition: "new-window" });
        } catch (error) {
          console.error("[medusa] setWindowOpenHandler", error);
        }
      } else {
        void shell.openExternal(message.url);
      }
      return;
    }
    case "tray": {
      const tray = trays.get(message.id);
      if (tray) tray.emit(message.name, {}, tray.getBounds());
      return;
    }
    case "menu": {
      const item = menuClicks.get(message.id);
      if (item && typeof item.click === "function") {
        try {
          item.click(item, null, {});
        } catch (error) {
          console.error("[medusa] menu", error);
        }
      }
      return;
    }
    case "notification-click": {
      const notification = notifications.get(message.id);
      if (notification) notification.emit("click");
      return;
    }
    case "second-instance": {
      const argv = Array.isArray(message.argv) ? message.argv : [];
      app.emit("second-instance", { preventDefault() {} }, [exePath, ...argv.slice(1)], message.cwd || "", {});
      return;
    }
    case "displays":
      if (Array.isArray(message.displays)) {
        displays = normalizeDisplays(message.displays);
        screen.emit("display-metrics-changed");
      }
      return;
    case "quit-request":
      app.quit();
      return;
    default:
      return;
  }
});

bridge.connect();

// Erros não tratados não derrubam a Medusa (como no Electron, que só registra).
process.on("uncaughtException", (error) => {
  console.error("[medusa] exceção não tratada:", error);
});
process.on("unhandledRejection", (reason) => {
  console.error("[medusa] promessa rejeitada sem tratamento:", reason);
});

// ---------------------------------------------------------------------------------------------
// Exportação (mesmos nomes do pacote "electron")
// ---------------------------------------------------------------------------------------------

const unsupported = new Proxy(
  {},
  {
    get() {
      return () => undefined;
    },
  }
);

const electron = {
  app,
  BrowserWindow,
  BaseWindow: BrowserWindow,
  Menu,
  MenuItem,
  Tray,
  Notification,
  nativeImage,
  nativeTheme: Object.assign(new EventEmitter(), { shouldUseDarkColors: true, themeSource: "dark", shouldUseHighContrastColors: false }),
  screen,
  shell,
  dialog,
  clipboard,
  powerSaveBlocker,
  powerMonitor: Object.assign(new EventEmitter(), { getSystemIdleTime: () => 0, getSystemIdleState: () => "active", isOnBatteryPower: () => false }),
  net: electronNet,
  protocol,
  session,
  ipcMain,
  globalShortcut: { register: () => true, unregister() {}, unregisterAll() {}, isRegistered: () => false },
  crashReporter: { start() {}, getLastCrashReport: () => null, getUploadedReports: () => [] },
  systemPreferences: Object.assign(new EventEmitter(), { getAccentColor: () => "2fd39aff", isAeroGlassEnabled: () => true, getColor: () => "#000000" }),
  contentTracing: unsupported,
  desktopCapturer: { getSources: async () => [] },
  autoUpdater: Object.assign(new EventEmitter(), { setFeedURL() {}, checkForUpdates() {}, quitAndInstall() {} }),
  webContents: {
    getAllWebContents: () => BrowserWindow.getAllWindows().map((w) => w.webContents),
    getFocusedWebContents: () => {
      const win = BrowserWindow.getFocusedWindow();
      return win ? win.webContents : null;
    },
    fromId: (id) => {
      const win = BrowserWindow.getAllWindows().find((w) => w.webContents.id === id);
      return win ? win.webContents : null;
    },
  },
  // Utilitários internos (usados por testes e pelo empacotamento).
  __medusa: { bridge, boot, encode, decode, windows, nodeExecPath },
};

globalThis.__medusaElectron = electron;
// Exportações uma a uma: o Node só reconhece nomes exportados assim quando o módulo é importado
// com `import { app } from "electron"` a partir do pacote ESM (main.mjs).
exports.app = electron.app;
exports.BrowserWindow = electron.BrowserWindow;
exports.BaseWindow = electron.BaseWindow;
exports.Menu = electron.Menu;
exports.MenuItem = electron.MenuItem;
exports.Tray = electron.Tray;
exports.Notification = electron.Notification;
exports.nativeImage = electron.nativeImage;
exports.nativeTheme = electron.nativeTheme;
exports.screen = electron.screen;
exports.shell = electron.shell;
exports.dialog = electron.dialog;
exports.clipboard = electron.clipboard;
exports.powerSaveBlocker = electron.powerSaveBlocker;
exports.powerMonitor = electron.powerMonitor;
exports.net = electron.net;
exports.protocol = electron.protocol;
exports.session = electron.session;
exports.ipcMain = electron.ipcMain;
exports.globalShortcut = electron.globalShortcut;
exports.crashReporter = electron.crashReporter;
exports.systemPreferences = electron.systemPreferences;
exports.contentTracing = electron.contentTracing;
exports.desktopCapturer = electron.desktopCapturer;
exports.autoUpdater = electron.autoUpdater;
exports.webContents = electron.webContents;
exports.__medusa = electron.__medusa;
exports.default = electron;
