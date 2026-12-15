/**
 * A Medusa (Tauri) — módulo "electron" para o preload (src/preload/index.ts).
 *
 * No Electron o preload roda isolado e expõe window.electron com contextBridge. No Tauri ele roda
 * como script de inicialização de cada janela (antes da interface): contextBridge grava direto em
 * window, e ipcRenderer.invoke vira um comando do Medusa.exe ("ipc_invoke"), que repassa ao
 * processo principal (Node). Mensagens do processo principal chegam por window.__medusaIpc.
 */

const internals = () => window.__TAURI_INTERNALS__;

function bytesToBase64(bytes) {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function base64ToBytes(b64) {
  const binary = atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

export function encode(value, depth = 0) {
  if (value === undefined) return null;
  if (value === null || typeof value !== "object" || depth > 64) return value;
  if (value instanceof ArrayBuffer) return { __mds: "u8", b64: bytesToBase64(new Uint8Array(value)) };
  if (ArrayBuffer.isView(value)) {
    return { __mds: "u8", b64: bytesToBase64(new Uint8Array(value.buffer, value.byteOffset, value.byteLength)) };
  }
  if (value instanceof Date) return value.toISOString();
  if (typeof File !== "undefined" && value instanceof File) return { name: value.name, size: value.size, type: value.type, path: pathForFile(value) };
  if (value instanceof Map) return encode(Object.fromEntries(value), depth + 1);
  if (value instanceof Set) return encode([...value], depth + 1);
  if (Array.isArray(value)) return value.map((item) => encode(item, depth + 1));
  const out = {};
  for (const key of Object.keys(value)) {
    const item = value[key];
    if (item === undefined || typeof item === "function" || typeof item === "symbol") continue;
    out[key] = encode(item, depth + 1);
  }
  return out;
}

export function decode(value) {
  if (value === null || typeof value !== "object") return value;
  if (Array.isArray(value)) return value.map(decode);
  if (value.__mds === "u8" && typeof value.b64 === "string") return base64ToBytes(value.b64);
  const out = {};
  for (const key of Object.keys(value)) out[key] = decode(value[key]);
  return out;
}

// ---- mensagens do processo principal --------------------------------------------------------

const listeners = new Map(); // canal -> Set(função)

function dispatch(channel, args) {
  const set = listeners.get(channel);
  if (!set || set.size === 0) return;
  const event = { sender: ipcRenderer, senderId: 0, ports: [] };
  const decoded = decode(args || []);
  for (const listener of [...set]) {
    try {
      listener(event, ...decoded);
    } catch (error) {
      console.error(`[medusa] erro no ouvinte de "${channel}"`, error);
    }
  }
}

Object.defineProperty(window, "__medusaIpc", {
  value: (message) => {
    if (message && typeof message.ch === "string") dispatch(message.ch, message.args);
  },
  configurable: false,
  writable: false,
});

function addListener(channel, listener) {
  if (!listeners.has(channel)) listeners.set(channel, new Set());
  listeners.get(channel).add(listener);
}

function removeListener(channel, listener) {
  const set = listeners.get(channel);
  if (set) set.delete(listener);
}

// ---- arquivos arrastados -------------------------------------------------------------------

/** O Tauri não expõe o caminho de arquivos soltos na página (ver README-TAURI.md). */
function pathForFile(file) {
  return (file && typeof file.path === "string" && file.path) || "";
}

// ---- API exportada -------------------------------------------------------------------------

export const ipcRenderer = {
  invoke(channel, ...args) {
    const tauri = internals();
    if (!tauri) return Promise.reject(new Error("Medusa: ponte com o Medusa.exe indisponível"));
    return tauri.invoke("ipc_invoke", { channel, args: encode(args) }).then(
      (result) => decode(result),
      (error) => {
        const message = typeof error === "string" ? error : (error && error.message) || String(error);
        throw new Error(`Error invoking remote method '${channel}': ${message}`);
      }
    );
  },
  send(channel, ...args) {
    const tauri = internals();
    if (tauri) void tauri.invoke("ipc_send", { channel, args: encode(args) }).catch(() => undefined);
  },
  sendSync() {
    throw new Error("ipcRenderer.sendSync não existe na Medusa (Tauri)");
  },
  on(channel, listener) {
    addListener(channel, listener);
    return ipcRenderer;
  },
  addListener(channel, listener) {
    addListener(channel, listener);
    return ipcRenderer;
  },
  once(channel, listener) {
    const wrapper = (...args) => {
      removeListener(channel, wrapper);
      listener(...args);
    };
    addListener(channel, wrapper);
    return ipcRenderer;
  },
  off(channel, listener) {
    removeListener(channel, listener);
    return ipcRenderer;
  },
  removeListener(channel, listener) {
    removeListener(channel, listener);
    return ipcRenderer;
  },
  removeAllListeners(channel) {
    if (channel) listeners.delete(channel);
    else listeners.clear();
    return ipcRenderer;
  },
  listenerCount(channel) {
    return listeners.has(channel) ? listeners.get(channel).size : 0;
  },
};

export const contextBridge = {
  exposeInMainWorld(key, api) {
    Object.defineProperty(window, key, { value: api, configurable: true, writable: false, enumerable: true });
  },
  exposeInIsolatedWorld(_worldId, key, api) {
    contextBridge.exposeInMainWorld(key, api);
  },
};

export const webUtils = {
  getPathForFile: pathForFile,
};

export const webFrame = {
  setZoomFactor() {},
  getZoomFactor: () => 1,
  setVisualZoomLevelLimits: () => Promise.resolve(),
};

export default { ipcRenderer, contextBridge, webUtils, webFrame };
