/**
 * Conexão com a internet (modo local automático).
 *
 * - Verifica de tempos em tempos (a cada 60 s conectado, 15 s desconectado) com uma requisição
 *   leve; `net.isOnline()` do Electron só diz se há rede local, não se a internet responde.
 * - Avisa todas as janelas ("on-connectivity-change") e quem se inscrever em `onChange`.
 * - Serviços que dependem da internet (Drive, Steam, fontes) chamam `isOnline()` antes de tentar,
 *   para não esperar timeouts nem mostrar erros só porque o PC está offline.
 * - Para testes: se existir o arquivo `<dados do app>/libre/simular-offline`, o app se comporta
 *   como desconectado (o arquivo é verificado a cada checagem, então dá para ligar/desligar com o
 *   app aberto).
 */
import { app, BrowserWindow, net } from "electron";
import fs from "node:fs";
import path from "node:path";
import { isLiteMode } from "./lite-mode";
import { logger } from "./logger";

const PROBES = [
  "https://api.steampowered.com/ISteamWebAPIUtil/GetServerInfo/v1/",
  "https://www.google.com/generate_204",
  "https://cloudflare.com/cdn-cgi/trace",
];
const ONLINE_INTERVAL = 60_000;
const OFFLINE_INTERVAL = 15_000;
const FRESH_MS = 10_000;

type Listener = (online: boolean) => void;

let online = true;
let lastCheck = 0;
let checking: Promise<boolean> | null = null;
let timer: NodeJS.Timeout | null = null;
const listeners = new Set<Listener>();

const simulationFile = () => path.join(app.getPath("userData"), "libre", "simular-offline");

async function probe(): Promise<boolean> {
  if (fs.existsSync(simulationFile())) return false;
  if (!net.isOnline()) return false;
  for (const url of PROBES) {
    try {
      // Qualquer resposta HTTP serve: o que importa é a internet responder.
      await net.fetch(url, { method: "GET", cache: "no-store", signal: AbortSignal.timeout(5000) });
      return true;
    } catch {
      /* tenta o próximo */
    }
  }
  return false;
}

function setState(next: boolean) {
  if (next === online) return;
  online = next;
  logger.info(next ? "Conexão restabelecida" : "Sem internet: modo local");
  for (const window of BrowserWindow.getAllWindows()) {
    if (!window.isDestroyed()) window.webContents.send("on-connectivity-change", next);
  }
  for (const listener of listeners) {
    try {
      listener(next);
    } catch (error) {
      logger.error("Ouvinte de conexão", error);
    }
  }
}

function schedule() {
  if (timer) clearTimeout(timer);
  // Modo Lite: confere a conexão com menos frequência (3x mais espaçado).
  const factor = isLiteMode() ? 3 : 1;
  timer = setTimeout(() => void check(), (online ? ONLINE_INTERVAL : OFFLINE_INTERVAL) * factor);
}

/** Verifica agora (deduplicado) e devolve se há internet. */
export function check(): Promise<boolean> {
  if (!checking) {
    checking = probe()
      .then((result) => {
        lastCheck = Date.now();
        setState(result);
        return result;
      })
      .finally(() => {
        checking = null;
        schedule();
      });
  }
  return checking;
}

/** Estado atual; refaz a verificação se a última tiver mais de 10 s. */
export async function isOnline(): Promise<boolean> {
  if (Date.now() - lastCheck < FRESH_MS) return online;
  return check();
}

/** Estado conhecido, sem esperar rede. */
export const currentlyOnline = () => online;

/** Uma operação de rede falhou: confere logo se a internet caiu. */
export function reportNetworkFailure() {
  void check();
}

/** Inscreve-se nas mudanças (true = voltou a conexão). Devolve a função para cancelar. */
export function onConnectivityChange(listener: Listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function startConnectivityMonitor() {
  void check();
}
