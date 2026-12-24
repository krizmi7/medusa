import { app } from "electron";
import YAML from "yaml";
import path from "node:path";
import fs from "node:fs/promises";
import crypto from "node:crypto";
import type { Download, Game } from "@types";
import { shell } from "electron";
import { spawn } from "node:child_process";
import { db, downloadsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { Ludusavi } from "./ludusavi";
import { logger } from "./logger";
import { NativeAddon } from "./native-addon";
import { loadLibre, resolveSaveTitle } from "./libre-runtime";
import { trackSaveWork } from "./save-work";
import { l, lmsg } from "@shared/l";
import { installChange } from "./installed-state";

/**
 * Medusa — várias versões do mesmo jogo numa única entrada da biblioteca.
 *
 * As versões ficam numa chave própria do banco (`medusa.versions:<loja>:<id>`), sem mexer no
 * registro do jogo além do executável/opções da versão escolhida: assim o botão Jogar, a detecção
 * do processo, o tempo de jogo e o resto do launcher continuam funcionando como antes.
 * Enquanto o jogo tem uma versão só (o normal), nada disto roda.
 *
 * Saves: cada versão tem um cofre próprio (libre/game-versions.cjs). `liveId` diz de qual versão
 * são os saves que estão nas pastas reais do jogo; ao abrir outra versão, os saves são trocados.
 */

export interface GameVersion {
  id: string;
  name: string;
  executablePath: string;
  launchOptions?: string | null;
  /** A versão que já existia quando o recurso foi usado pela primeira vez (pasta do Drive original). */
  primary?: boolean;
  addedAt: string;
}

/** Versão nova sendo baixada pelo sistema de downloads do launcher (fontes JSON). */
export interface VersionDownload {
  id: string;
  name: string;
  /** Link que o download usa: liga este registro ao download do jogo. */
  uri: string;
  sourceName: string | null;
  fileSize: string | null;
  /** A versão nova começa com uma cópia dos saves em uso. */
  copySaves: boolean;
  startedAt: string;
  /** Pasta baixada, quando terminou mas ainda falta instalar (instalador/arquivo compactado). */
  folder?: string | null;
}

export interface GameVersionsState {
  versions: GameVersion[];
  activeId: string;
  /** Dona dos saves que estão nas pastas reais ("removida-…" quando a versão foi removida). */
  liveId: string | null;
  /** Downloads de versões novas ainda não instaladas. */
  downloads?: VersionDownload[];
}

type GameRef = Pick<Game, "shop" | "objectId">;

// Caminhos calculados só na hora do uso: este módulo não pode ler a pasta de dados ao ser
// carregado (ela é definida em bootstrap-paths, no início do processo).
const resources = () => (app.isPackaged ? process.resourcesPath : path.resolve(__dirname, "../.."));
const dataDir = () => path.join(app.getPath("userData"), "libre");
const ludusaviExe = () => path.join(resources(), "ludusavi", "ludusavi.exe");
const ludusaviConfig = () => path.join(app.getPath("userData"), "ludusavi");
let engineModule: { newVersionSaves: (options: Record<string, unknown>) => any } | null = null;
const engine = () => (engineModule ??= loadLibre("./game-versions.cjs"));

const stateKey = (game: GameRef) => `medusa.versions:${game.shop}:${game.objectId}`;
const samePath = (a?: string | null, b?: string | null) =>
  !!a && !!b && path.normalize(a).toLowerCase() === path.normalize(b).toLowerCase();
const folderKey = (game: GameRef) =>
  game.shop + "-" + crypto.createHash("sha1").update(game.objectId).digest("hex").slice(0, 16);

/** Fila por jogo: nunca duas operações de versão/saves ao mesmo tempo no mesmo jogo. */
const queues = new Map<string, Promise<unknown>>();
function queued<T>(game: GameRef, job: () => Promise<T>): Promise<T> {
  const key = stateKey(game);
  const previous = queues.get(key) ?? Promise.resolve();
  const next = previous.catch(() => undefined).then(job);
  queues.set(key, next);
  void next.finally(() => { if (queues.get(key) === next) queues.delete(key); }).catch(() => undefined);
  return trackSaveWork(next);
}

async function readState(game: GameRef): Promise<GameVersionsState | null> {
  return db.get<string, GameVersionsState>(stateKey(game), { valueEncoding: "json" }).catch(() => null);
}

async function writeState(game: GameRef, state: GameVersionsState) {
  await db.put(stateKey(game), state, { valueEncoding: "json" });
}

async function loadGame(game: GameRef): Promise<Game> {
  const stored = await gamesSublevel.get(levelKeys.game(game.shop, game.objectId)).catch(() => null);
  if (!stored || stored.isDeleted) throw Error("Adicione o jogo à biblioteca primeiro.");
  return stored;
}

/** Estado atual; sem versões cadastradas, a versão "principal" é o executável do jogo. */
async function currentState(game: Game): Promise<{ state: GameVersionsState; stored: boolean }> {
  const saved = await readState(game);
  if (saved?.versions.length) return { state: saved, stored: true };
  const versions: GameVersion[] = game.executablePath
    ? [{ id: "principal", name: "Versão principal", executablePath: game.executablePath,
        launchOptions: game.launchOptions ?? null, primary: true, addedAt: new Date().toISOString() }]
    : [];
  return { state: { versions, activeId: versions[0]?.id ?? "", liveId: versions[0]?.id ?? null }, stored: false };
}

/** Arquivos do jogo apagados: o registro deixa de apontar para eles (ou passa para outra versão instalada). */
export async function syncInstalled(game: Game): Promise<Game> {
  const change = await installChange(game, async () =>
    ((await readState(game))?.versions ?? []).map((version) => version.executablePath)
  );
  if (!change) return game;
  const { gamesPlaytime } = await import("./process-watcher");
  const key = levelKeys.game(game.shop, game.objectId);
  if (gamesPlaytime.has(key)) return game;
  const latest = await gamesSublevel.get(key).catch(() => null);
  if (!latest || latest.executablePath !== game.executablePath) return latest ?? game;

  const updated = { ...latest, ...change };
  await gamesSublevel.put(key, updated);
  const state = await readState(game);
  const active = state?.versions.find((version) => samePath(version.executablePath, updated.executablePath));
  if (state && active && state.activeId !== active.id) await writeState(game, { ...state, activeId: active.id });
  logger.info("Instalação:", game.title, game.executablePath, "→", updated.executablePath ?? "não está mais no PC");
  return updated;
}

/** Contexto do Ludusavi para o jogo (título no manifesto ou pasta escolhida à mão). */
async function saveContext(game: Game) {
  if (process.platform !== "win32") return null;
  const globalConfig = await Ludusavi.getConfig();
  // Todos os padrões do jogo: com só o primeiro, os outros arquivos de save ficavam de fora da troca e o
  // progresso das versões se misturava.
  const files = globalConfig.customGames?.find((entry) => entry.name === game.objectId)?.files ?? [];
  const customFiles = files.length ? files : null;
  const title = (await resolveSaveTitle(game)) ?? (customFiles ? game.title.trim() : null);
  if (!title) return null;
  return { title, customFiles };
}

async function versionSaves(game: Game, state: GameVersionsState) {
  const context = await saveContext(game);
  if (!context) return null;
  const exes = state.versions.map((version) => path.normalize(version.executablePath).toLowerCase());
  const idle = async () => {
    const { gamesPlaytime } = await import("./process-watcher");
    if (gamesPlaytime.has(levelKeys.game(game.shop, game.objectId))) return false;
    const processes = await NativeAddon.listProcesses();
    if (!processes.length) throw Error("Não foi possível verificar os processos do Windows. Tente novamente.");
    return !processes.some((item) => item.exe && exes.includes(path.normalize(item.exe).toLowerCase()));
  };
  const saves = engine().newVersionSaves({
    ludusavi: ludusaviExe(), config: ludusaviConfig(), storage: path.join(dataDir(), "versoes", folderKey(game)),
    parseYaml: YAML.parse, customFiles: context.customFiles, idle,
  });
  return { saves, title: context.title };
}

const installDirs = (state: GameVersionsState) =>
  state.versions.map((version) => path.dirname(version.executablePath));

/** Resumo para a tela (menu de versões). */
export async function listVersions(ref: GameRef) {
  const game = await loadGame(ref);
  const { state } = await currentState(game);
  const context = await saveContext(game).catch(() => null);
  const download = state.downloads?.length
    ? await downloadsSublevel.get(levelKeys.game(game.shop, game.objectId)).catch(() => null)
    : null;
  return {
    versions: state.versions,
    activeId: state.activeId,
    liveId: state.liveId,
    downloads: (state.downloads ?? []).map((item) => describeDownload(item, download)),
    /** Saves separados por versão automaticamente? (precisa saber onde ficam os saves) */
    savesIsolated: !!context,
    savesNote: context
      ? null
      : process.platform !== "win32"
        ? "A separação automática de saves funciona no Windows."
        : "Pasta de saves desconhecida: escolha-a em Opções → Saves para separar o progresso de cada versão.",
  };
}

async function checkExecutable(executablePath: string) {
  if (typeof executablePath !== "string" || !path.isAbsolute(executablePath)) throw Error("Escolha o executável da versão.");
  const info = await fs.stat(executablePath).catch(() => null);
  if (!info?.isFile()) throw Error("O executável escolhido não existe mais.");
}

/** Procura o executável principal de uma instalação existente (pasta). */
async function findExecutable(folder: string, hint: string | null): Promise<string> {
  const skip = /^(unins|uninstall|setup|install|crash|report|redist|vc_?redist|dxsetup|ue4prereq|launcher[-_]?helper)/i;
  const found: { file: string; size: number }[] = [];
  const walk = async (dir: string, depth: number) => {
    for (const entry of await fs.readdir(dir, { withFileTypes: true }).catch(() => [])) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory() && depth < 2 && !/^(_commonredist|redist|directx|support|__installer)$/i.test(entry.name)) await walk(full, depth + 1);
      else if (entry.isFile() && /\.exe$/i.test(entry.name) && !skip.test(entry.name)) {
        found.push({ file: full, size: (await fs.stat(full)).size });
      }
    }
  };
  await walk(folder, 0);
  if (!found.length) throw Error("Nenhum executável de jogo encontrado nessa pasta.");
  const sameName = hint ? found.filter((item) => path.basename(item.file).toLowerCase() === path.basename(hint).toLowerCase()) : [];
  const pool = sameName.length ? sameName : found;
  return pool.sort((a, b) => b.size - a.size)[0].file;
}

/** Coloca uma versão nova na lista (sem fila: quem chama já está dentro dela). */
async function insertVersion(
  game: Game,
  state: GameVersionsState,
  input: { name?: string; executablePath: string; copySaves?: boolean }
) {
  const executablePath = input.executablePath;
  await checkExecutable(executablePath);
  if (state.versions.some((version) => samePath(version.executablePath, executablePath))) {
    throw Error("Essa instalação já está nas versões deste jogo.");
  }
  const id = crypto.randomBytes(5).toString("hex");
  const name = (input.name ?? "").trim().slice(0, 60) ||
    path.basename(path.dirname(executablePath)) || "Versão " + (state.versions.length + 1);
  const version: GameVersion = { id, name, executablePath, launchOptions: null, addedAt: new Date().toISOString() };

  // Nova versão pode começar com uma cópia do progresso da versão cujos saves estão em uso.
  if (input.copySaves && state.liveId) {
    const handle = await versionSaves(game, state).catch(() => null);
    if (handle) {
      try {
        await handle.saves.store(state.liveId, handle.title);
        await handle.saves.copyVault(state.liveId, id, handle.title);
      } catch (error) {
        logger.warn("Versões: não foi possível copiar os saves para a nova versão", game.title, error);
      }
    }
  }
  state.versions.push(version);
  // Jogo que ainda não tinha executável: a primeira versão passa a ser a do Jogar.
  if (!state.activeId || !state.versions.some((item) => item.id === state.activeId)) {
    version.primary = state.versions.length === 1;
    state.activeId = id;
    state.liveId ??= id;
    await gamesSublevel.put(levelKeys.game(game.shop, game.objectId), { ...game, executablePath });
  }
  logger.info("Versões: adicionada", game.title, name, executablePath);
  return version;
}

/** Adiciona uma versão (executável ou pasta de uma instalação existente). Não cria outra entrada na biblioteca. */
export function addVersion(ref: GameRef, input: { name?: string; executablePath?: string; folder?: string; copySaves?: boolean }) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    const executablePath = input.folder
      ? await findExecutable(input.folder, state.versions.find((v) => v.id === state.activeId)?.executablePath ?? game.executablePath ?? null)
      : input.executablePath!;
    await insertVersion(game, state, { name: input.name, executablePath, copySaves: input.copySaves });
    await writeState(game, state);
    return listVersions(ref);
  });
}

/** Escolhe a versão que o botão Jogar inicia (o registro do jogo passa a apontar para ela). */
export function selectVersion(ref: GameRef, id: string) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    const version = state.versions.find((item) => item.id === id);
    if (!version) throw Error("Versão não encontrada.");
    // Guarda as opções de inicialização da versão que estava ativa antes de trocar.
    const previous = state.versions.find((item) => item.id === state.activeId);
    if (previous && samePath(previous.executablePath, game.executablePath)) previous.launchOptions = game.launchOptions ?? null;
    state.activeId = id;
    await writeState(game, state);
    await gamesSublevel.put(levelKeys.game(game.shop, game.objectId), {
      ...game, executablePath: version.executablePath, launchOptions: version.launchOptions ?? game.launchOptions ?? null,
    });
    return listVersions(ref);
  });
}

export function renameVersion(ref: GameRef, id: string, name: string) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    const version = state.versions.find((item) => item.id === id);
    if (!version) throw Error("Versão não encontrada.");
    const clean = String(name ?? "").trim().slice(0, 60);
    if (!clean) throw Error("Dê um nome à versão.");
    version.name = clean;
    await writeState(game, state);
    return listVersions(ref);
  });
}

/** Remove uma versão da lista (não apaga arquivos do jogo; os saves dela ficam guardados). */
export function removeVersion(ref: GameRef, id: string) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    if (state.versions.length <= 1) throw Error("O jogo precisa ter pelo menos uma versão.");
    const index = state.versions.findIndex((item) => item.id === id);
    if (index < 0) throw Error("Versão não encontrada.");
    const archived = "removida-" + id + "-" + Date.now().toString(36);
    const handle = await versionSaves(game, state).catch(() => null);
    if (handle) await handle.saves.archive(id, archived).catch((error: unknown) => logger.warn("Versões: arquivar cofre", error));
    // Se os saves em uso eram dessa versão, continuam marcados como dela (arquivada): na próxima
    // vez que outra versão abrir, eles vão para o cofre arquivado antes da troca.
    if (state.liveId === id) state.liveId = archived;
    state.versions.splice(index, 1);
    if (state.activeId === id) {
      const fallback = state.versions.find((item) => item.primary) ?? state.versions[0];
      state.activeId = fallback.id;
      await gamesSublevel.put(levelKeys.game(game.shop, game.objectId), {
        ...game, executablePath: fallback.executablePath, launchOptions: fallback.launchOptions ?? game.launchOptions ?? null,
      });
    }
    await writeState(game, state);
    return listVersions(ref);
  });
}

/** Versão correspondente a um executável (o que o botão Jogar mandou abrir). */
function versionFor(state: GameVersionsState, executablePath: string) {
  return state.versions.find((item) => samePath(item.executablePath, executablePath)) ??
    state.versions.find((item) => item.id === state.activeId) ?? null;
}

/** true quando abrir este executável exige trocar os saves de versão. */
export async function needsVersionSwap(ref: GameRef, executablePath: string) {
  const stored = await readState(ref);
  if (!stored || stored.versions.length === 0) return false;
  const version = versionFor(stored, executablePath);
  return !!version && stored.liveId !== version.id;
}

/**
 * Antes de abrir o jogo: se os saves em uso são de outra versão, troca (guarda e restaura).
 * Sem versões cadastradas não faz nada.
 */
export function prepareVersionSaves(ref: GameRef, executablePath: string, onStep?: (text: string) => void) {
  return queued(ref, async () => {
    const stored = await readState(ref);
    if (!stored || stored.versions.length === 0) return null;
    const game = await loadGame(ref);
    const version = versionFor(stored, executablePath);
    if (!version) return null;
    if (stored.liveId === version.id) return version;
    const handle = await versionSaves(game, stored);
    if (!handle) {
      // Sem saber onde ficam os saves não há o que separar: só registra a versão em uso.
      stored.liveId = version.id;
      await writeState(game, stored);
      return version;
    }
    const steps: Record<string, string> = {
      guardar: l("Guardando os saves da outra versão"),
      trocar: l("Colocando os saves de “{{nome}}”", { nome: lmsg(version.name) }),
    };
    const result = await handle.saves.swap({
      title: handle.title, fromId: stored.liveId, toId: version.id, installDirs: installDirs(stored),
      onStep: (name: string) => onStep?.(steps[name] ?? name),
    });
    stored.liveId = version.id;
    await writeState(game, stored);
    logger.info("Versões: saves trocados", game.title, "→", version.name, result);
    return version;
  });
}

/** Depois de fechar o jogo: atualiza o cofre da versão em uso com o progresso novo. */
export function storeVersionSaves(ref: GameRef) {
  return queued(ref, async () => {
    const stored = await readState(ref);
    if (!stored || stored.versions.length < 2 || !stored.liveId) return;
    const game = await loadGame(ref);
    const handle = await versionSaves(game, stored);
    if (!handle) return;
    await handle.saves.store(stored.liveId, handle.title);
    logger.info("Versões: cofre atualizado", game.title, stored.liveId);
  });
}

/**
 * Sufixo da pasta do Cloud Save para a versão cujos saves estão em uso. A versão principal usa a
 * pasta de sempre no Drive (histórico preservado); as outras, pastas próprias.
 */
export async function cloudSaveSuffix(ref: GameRef): Promise<string> {
  const stored = await readState(ref);
  if (!stored || !stored.liveId) return "";
  const live = stored.versions.find((item) => item.id === stored.liveId);
  if (live?.primary) return "";
  const id = live?.id ?? stored.liveId.replace(/^removida-/, "").split("-")[0];
  return /^[a-z0-9]{1,20}$/.test(id) && id !== "principal" ? "-v-" + id : "";
}

// ---------------------------------------------------------------------------------------------
// Baixar uma versão nova pelas fontes do launcher
// ---------------------------------------------------------------------------------------------

type DownloadRecord = Download | null | undefined;

const ACTIVE = new Set(["active", "waiting", "paused", "extracting"]);
/** Instaladores de repack: a pasta baixada ainda não é o jogo. */
const INSTALLER = /^(setup|install(er)?)[^\\/]*\.exe$/i;

function describeDownload(item: VersionDownload, download: DownloadRecord) {
  const base = { id: item.id, name: item.name, sourceName: item.sourceName, fileSize: item.fileSize };
  if (item.folder) return { ...base, status: "instalar" as const, progress: 1, folder: item.folder };
  if (!download || download.uri !== item.uri) return { ...base, status: "interrompido" as const, progress: 0, folder: null };
  if (download.status === "error") return { ...base, status: "erro" as const, progress: download.progress ?? 0, folder: null };
  if (download.extracting) return { ...base, status: "extraindo" as const, progress: 1, folder: null };
  if (ACTIVE.has(download.status ?? "")) {
    return { ...base, status: "baixando" as const, progress: download.progress ?? 0, folder: null, paused: download.status === "paused" };
  }
  return { ...base, status: "baixando" as const, progress: download.progress ?? 0, folder: null };
}

/** Registra uma versão que começou a baixar agora (chamado logo depois do download iniciar). */
export function registerVersionDownload(
  ref: GameRef,
  input: { name?: string; uri: string; sourceName?: string | null; fileSize?: string | null; copySaves?: boolean }
) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    if (typeof input.uri !== "string" || !input.uri) throw Error("Download inválido.");
    const downloads = (state.downloads ?? []).filter((item) => item.uri !== input.uri);
    downloads.push({
      id: crypto.randomBytes(5).toString("hex"),
      name: String(input.name ?? "").trim().slice(0, 60) || "Nova versão",
      uri: input.uri,
      sourceName: input.sourceName ?? null,
      fileSize: input.fileSize ?? null,
      copySaves: input.copySaves !== false,
      startedAt: new Date().toISOString(),
      folder: null,
    });
    state.downloads = downloads;
    await writeState(game, state);
    logger.info("Versões: download de versão registrado", game.title, input.name);
    return listVersions(ref);
  });
}

async function topLevelInstaller(folder: string) {
  const entries = await fs.readdir(folder).catch(() => [] as string[]);
  return entries.some((name) => INSTALLER.test(name));
}

/**
 * Confere os downloads de versões: o que terminou vira versão na lista (executável encontrado na
 * pasta) ou fica "pronto para instalar" (repack com instalador ou arquivo compactado).
 * Chamado ao terminar um download/extração e sempre que o menu de versões abre.
 */
export function syncVersionDownloads(ref: GameRef) {
  return queued(ref, async () => {
    const stored = await readState(ref);
    if (!stored?.downloads?.length) return;
    const game = await loadGame(ref);
    const download = await downloadsSublevel.get(levelKeys.game(game.shop, game.objectId)).catch(() => null);
    let changed = false;
    for (const item of [...stored.downloads]) {
      if (item.folder || !download || download.uri !== item.uri) continue;
      const finished = (download.status === "complete" || download.status === "seeding") && !download.extracting;
      if (!finished || !download.folderName) continue;
      const folder = path.join(download.downloadPath, download.folderName);
      const info = await fs.stat(folder).catch(() => null);
      if (!info) continue;
      let executablePath: string | null = null;
      if (info.isDirectory() && !(await topLevelInstaller(folder))) {
        const hint = stored.versions.find((v) => v.id === stored.activeId)?.executablePath ?? game.executablePath ?? null;
        executablePath = await findExecutable(folder, hint).catch(() => null);
      }
      if (executablePath && !stored.versions.some((v) => samePath(v.executablePath, executablePath))) {
        try {
          await insertVersion(game, stored, { name: item.name, executablePath, copySaves: item.copySaves });
          stored.downloads = stored.downloads!.filter((other) => other.id !== item.id);
          changed = true;
          continue;
        } catch (error) {
          logger.warn("Versões: não foi possível adicionar a versão baixada", game.title, error);
        }
      }
      item.folder = folder;
      changed = true;
      logger.info("Versões: versão baixada aguardando instalação", game.title, item.name, folder);
    }
    if (changed) {
      await writeState(game, stored);
      const { WindowManager } = await import("./window-manager");
      WindowManager.sendToAppWindows("on-library-batch-complete");
    }
  });
}

/** Termina uma versão baixada que precisou de instalação: o usuário aponta o executável instalado. */
export function finishVersionDownload(ref: GameRef, id: string, executablePath: string) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    const item = state.downloads?.find((entry) => entry.id === id);
    if (!item) throw Error("Download de versão não encontrado.");
    await insertVersion(game, state, { name: item.name, executablePath, copySaves: item.copySaves });
    state.downloads = state.downloads!.filter((entry) => entry.id !== id);
    await writeState(game, state);
    return listVersions(ref);
  });
}

/** Tira o aviso da lista (não mexe no download nem nos arquivos baixados). */
export function discardVersionDownload(ref: GameRef, id: string) {
  return queued(ref, async () => {
    const game = await loadGame(ref);
    const { state } = await currentState(game);
    state.downloads = (state.downloads ?? []).filter((entry) => entry.id !== id);
    await writeState(game, state);
    return listVersions(ref);
  });
}

/** Abre o instalador da versão baixada (mesmo critério do "Instalar" da página de downloads). */
export async function openVersionInstaller(ref: GameRef, id: string) {
  const stored = await readState(ref);
  const item = stored?.downloads?.find((entry) => entry.id === id);
  if (!item?.folder) throw Error("Essa versão ainda não terminou de baixar.");
  const info = await fs.stat(item.folder).catch(() => null);
  if (!info) throw Error("A pasta baixada não existe mais.");
  if (info.isFile()) {
    shell.showItemInFolder(item.folder);
    return { opened: "pasta" };
  }
  const entries = await fs.readdir(item.folder);
  const setup = entries.find((name) => /^setup\.exe$/i.test(name)) ??
    (entries.filter((name) => /\.exe$/i.test(name)).length === 1 ? entries.find((name) => /\.exe$/i.test(name)) : undefined);
  if (setup && process.platform === "win32") {
    const child = spawn(path.join(item.folder, setup), [], { detached: true, stdio: "ignore", cwd: item.folder });
    child.on("error", (error) => logger.error("Versões: abrir instalador", error));
    child.unref();
    return { opened: "instalador" };
  }
  await shell.openPath(item.folder);
  return { opened: "pasta" };
}
