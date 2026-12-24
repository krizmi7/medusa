/**
 * A Medusa — backup da conta no Google Drive (além do PERFIL.json e dos saves):
 *  - BIBLIOTECA.json: jogos da biblioteca (tempo de jogo, última sessão, favoritos, coleções,
 *    executável e opções de abertura) e as conquistas desbloqueadas de cada jogo;
 *  - FONTES.json.gz: as fontes de download, com o conteúdo no formato da Hydra Library (assim elas
 *    voltam mesmo num PC que não tem o arquivo .json original).
 *
 * Ao conectar a conta (e ao abrir o app / voltar a internet), o que está no Drive é JUNTADO ao que
 * está no PC — nada local é apagado: jogos e fontes que faltam entram, tempo de jogo fica com o
 * maior valor, conquistas são unidas (vale a data mais antiga) e jogos removidos neste PC continuam
 * removidos. Tempo de jogo: conta por PC (playtime-ledger.ts), sem perder nem duplicar horas. Jogo adicionado pelo .exe tem um número diferente em cada cópia da Medusa: o mesmo jogo é
 * reconhecido (same-game.ts) e atualizado, em vez de entrar em dobro. Depois, se o resultado mudou, ele é enviado de volta. As transferências só acontecem
 * quando o conteúdo mudou (MD5), como no perfil.
 */
import { app } from "electron";
import fs from "node:fs/promises";
import path from "node:path";
import zlib from "node:zlib";
import { promisify } from "node:util";
import { createHash, randomUUID } from "node:crypto";
import { db, downloadSourcesSublevel, gameAchievementsSublevel, gamesShopAssetsSublevel, gamesSublevel, levelKeys } from "@main/level";
import type { DownloadSource, Game, GameAchievement, GameShop, UnlockedAchievement } from "@types";
import { withAchievementLock } from "./achievements/achievement-lock";
import { uniteFromDrive } from "./achievements/unlocked-list";
import { isOnline } from "./connectivity";
import { logger } from "./logger";
import { releaseMemorySoon } from "./memory";
import { activeSources, driveRun, enrichCustomGames, notifyCatalogueUpdated, preferences, processPendingSaves, store, withArt } from "./libre-runtime";
import { WindowManager } from "./window-manager";
import { DRIVE_ROOT } from "./drive-folder";
import { unitedGame } from "./library-duplicates";
import { isSameFromDrive } from "./same-game";
import os from "node:os";
import { installSaveFiles, playtimeFromSaves } from "./save-playtime";
import { fromRemote, mergeLedgers, sameLedger, settle, totalOf, withFloor, type Ledger } from "./playtime-ledger";

const gzip = promisify(zlib.gzip);
const gunzip = promisify(zlib.gunzip);
const FOLDER = DRIVE_ROOT;
const LIBRARY_NAME = "BIBLIOTECA.json";
const SOURCES_NAME = "FONTES.json.gz";
const STATE_KEY = "libre.account";
const COLLECTIONS_KEY = levelKeys.collections;

interface AccountState {
  /** MD5 do arquivo que está no Drive (último enviado ou baixado). */
  libraryFile?: string;
  sourcesFile?: string;
  /** MD5 do conteúdo local na última sincronização (sem a data): detecta mudança local. */
  libraryBody?: string;
  sourcesBody?: string;
  /** Data/tamanho dos arquivos das fontes e sua lista quando sourcesBody foi calculado. */
  sourcesFiles?: string;
  syncedAt?: number;
}

interface LibraryEntry {
  shop: GameShop;
  objectId: string;
  title: string;
  playTimeInMilliseconds: number;
  lastTimePlayed: string | null;
  addedToLibraryAt: string | null;
  favorite?: boolean;
  collectionIds?: string[];
  executablePath?: string | null;
  launchOptions?: string | null;
  iconUrl?: string | null;
  libraryHeroImageUrl?: string | null;
  logoImageUrl?: string | null;
  libreSteamAppId?: string;
  /** Tempo de jogo por PC (playtime-ledger.ts). Versões antigas não têm: vale playTimeInMilliseconds. */
  tempo?: Ledger;
  conquistas: UnlockedAchievement[];
}
interface LibraryFile {
  formato: "medusa-biblioteca";
  versao: 1;
  atualizado_em?: string;
  jogos: LibraryEntry[];
  colecoes: { id: string; name: string; createdAt: string }[];
}
interface SourcesFile {
  formato: "medusa-fontes";
  versao: 1;
  atualizado_em?: string;
  fontes: { url: string; name: string; order?: number; pinned?: boolean; createdAt?: string; conteudo: unknown }[];
}

const md5 = (text: string | Buffer) => createHash("md5").update(text).digest("hex");
const readState = async () => (await db.get<string, AccountState>(STATE_KEY, { valueEncoding: "json" }).catch(() => undefined)) ?? {};
const writeState = async (patch: Partial<AccountState>) =>
  db.put<string, AccountState>(STATE_KEY, { ...(await readState()), ...patch }, { valueEncoding: "json" });
const portableUrl = (url: string | null | undefined) => (url && /^https?:\/\//i.test(url) ? url : null);
const toIso = (value: Date | string | null | undefined) => {
  if (!value) return null;
  const time = new Date(value).getTime();
  return Number.isFinite(time) ? new Date(time).toISOString() : null;
};
const exists = (file: string | null | undefined) => (file ? fs.access(file).then(() => true, () => false) : Promise.resolve(false));

// ---------------------------------------------------------------------------------------------
// Tempo de jogo
// ---------------------------------------------------------------------------------------------
/** Este PC nesta pasta de dados (uma cópia portátil em outra pasta conta como outro PC: nada se perde). */
let device: string | null = null;
export function deviceId() {
  device ??= createHash("sha1").update(os.hostname() + "|" + app.getPath("userData").toLowerCase()).digest("hex").slice(0, 12);
  return device;
}
async function runningGames(): Promise<{ has: (key: string) => boolean }> {
  const { gamesPlaytime } = await import("./process-watcher");
  return gamesPlaytime;
}
/** Passa para a conta deste PC o tempo que o launcher contou desde a última vez (jogos fechados). */
async function settleLibrary() {
  const running = await runningGames();
  for (const [key, game] of (await gamesSublevel.iterator().all()) as [string, Game][]) {
    if (game.isDeleted || running.has(key)) continue;
    const ledger = settle(game, deviceId());
    if (sameLedger(game.libreTempo, ledger) && totalOf(ledger) === game.playTimeInMilliseconds) continue;
    await gamesSublevel.put(key, { ...game, libreTempo: ledger, playTimeInMilliseconds: totalOf(ledger) });
  }
}

/**
 * Horas que o próprio jogo gravou no save (save-playtime.ts) viram piso do tempo de jogo: depois de
 * restaurar um save de outro PC, o tempo acompanha o progresso. Nunca soma, então não duplica.
 */
export async function recordSavePlaytime(game: Pick<Game, "shop" | "objectId" | "executablePath">, extraFiles: string[] = []) {
  const floor = playtimeFromSaves([...new Set([...installSaveFiles(game.executablePath), ...extraFiles])]);
  if (!floor) return 0;
  const key = levelKeys.game(game.shop, game.objectId);
  if ((await runningGames()).has(key)) return floor;
  const current = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
  if (!current || current.isDeleted) return floor;
  const ledger = withFloor(settle(current, deviceId()), floor);
  if (totalOf(ledger) !== current.playTimeInMilliseconds || !sameLedger(current.libreTempo, ledger)) {
    await gamesSublevel.put(key, { ...current, libreTempo: ledger, playTimeInMilliseconds: totalOf(ledger) });
    if (totalOf(ledger) > (current.playTimeInMilliseconds ?? 0)) {
      logger.info("Tempo de jogo: horas do save", current.title, Math.round(floor / 60000), "min");
      WindowManager.sendToAppWindows("on-library-batch-complete");
    }
  }
  return floor;
}

const BACKUP_TIME = "medusa-tempo.json";
/** Backup de saves (Configurações → Backup e Opções → Saves): as horas vão junto, num arquivo ao lado. */
export async function writeBackupPlaytime(shop: GameShop, objectId: string, dir: string) {
  const game = (await gamesSublevel.get(levelKeys.game(shop, objectId)).catch(() => null)) as Game | null;
  if (!game) return;
  const ledger = settle(game, deviceId());
  await fs.writeFile(path.join(dir, BACKUP_TIME), JSON.stringify({
    formato: "medusa-tempo", versao: 1, titulo: game.title, playTimeInMilliseconds: totalOf(ledger), tempo: ledger,
    lastTimePlayed: toIso(game.lastTimePlayed), salvo_em: new Date().toISOString(),
  }, null, 1));
}
/** Ao restaurar um backup de saves: junta as horas dele às deste PC (pelo maior de cada parte: não duplica). */
export async function restoreBackupPlaytime(shop: GameShop, objectId: string, dir: string) {
  const file = JSON.parse(await fs.readFile(path.join(dir, BACKUP_TIME), "utf8").catch(() => "null")) as
    { formato?: string; playTimeInMilliseconds?: number; tempo?: Ledger; lastTimePlayed?: string | null } | null;
  const key = levelKeys.game(shop, objectId);
  const game = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
  if (!game || game.isDeleted) return;
  if (file?.formato === "medusa-tempo" && !(await runningGames()).has(key)) {
    const ledger = mergeLedgers(settle(game, deviceId()), fromRemote(file.tempo, file.playTimeInMilliseconds));
    const last = Math.max(game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0, file.lastTimePlayed ? new Date(file.lastTimePlayed).getTime() || 0 : 0);
    await gamesSublevel.put(key, { ...game, libreTempo: ledger, playTimeInMilliseconds: totalOf(ledger), lastTimePlayed: last ? new Date(last) : null });
    logger.info("Tempo de jogo: backup restaurado", game.title, Math.round(totalOf(ledger) / 60000), "min");
  }
  await recordSavePlaytime(game);
  WindowManager.sendToAppWindows("on-library-batch-complete");
}

/** Ao abrir a Medusa: horas gravadas nos saves de todos os jogos (só leitura de arquivos locais). */
export async function recordAllSavePlaytime() {
  for (const game of (await gamesSublevel.values().all()) as Game[]) {
    if (game.isDeleted || !game.executablePath) continue;
    await recordSavePlaytime(game).catch((error) => logger.warn("Tempo de jogo: horas do save", game.title, error));
  }
}

// ---------------------------------------------------------------------------------------------
// Exportar
// ---------------------------------------------------------------------------------------------
async function exportLibrary(): Promise<LibraryFile> {
  const jogos: LibraryEntry[] = [];
  for (const [key, game] of (await gamesSublevel.iterator().all()) as [string, Game][]) {
    if (game.isDeleted) continue;
    const achievements = (await gameAchievementsSublevel.get(key).catch(() => null)) as GameAchievement | null;
    jogos.push({
      shop: game.shop,
      objectId: game.objectId,
      title: game.title,
      playTimeInMilliseconds: Math.round(game.playTimeInMilliseconds ?? 0),
      lastTimePlayed: toIso(game.lastTimePlayed),
      addedToLibraryAt: toIso(game.addedToLibraryAt),
      favorite: game.favorite || undefined,
      collectionIds: game.collectionIds?.length ? [...game.collectionIds].sort() : undefined,
      executablePath: game.executablePath ?? null,
      launchOptions: game.launchOptions ?? null,
      iconUrl: portableUrl(game.iconUrl),
      libraryHeroImageUrl: portableUrl(game.libraryHeroImageUrl),
      logoImageUrl: portableUrl(game.logoImageUrl),
      libreSteamAppId: game.libreSteamAppId,
      ...(game.libreTempo ? { tempo: game.libreTempo } : {}),
      conquistas: (achievements?.unlockedAchievements ?? [])
        .map((item) => ({ name: item.name, unlockTime: item.unlockTime, ...(item.origin ? { origin: item.origin } : {}) }))
        .sort((a, b) => a.name.localeCompare(b.name)),
    });
  }
  jogos.sort((a, b) => (a.shop + ":" + a.objectId).localeCompare(b.shop + ":" + b.objectId));
  const colecoes = ((await db.get<string, LibraryFile["colecoes"]>(COLLECTIONS_KEY, { valueEncoding: "json" }).catch(() => null)) ?? [])
    .map((item) => ({ id: item.id, name: item.name, createdAt: item.createdAt }))
    .sort((a, b) => a.id.localeCompare(b.id));
  return { formato: "medusa-biblioteca", versao: 1, jogos, colecoes };
}

/** Muda quando uma fonte é regravada, incluída, removida ou reordenada (sem ler o conteúdo delas). */
async function sourcesSignature(): Promise<string> {
  const sources = (await downloadSourcesSublevel.values().all()) as DownloadSource[];
  const list = sources.map((source) => [source.id, source.url, source.name, source.order, source.pinned, source.createdAt]).sort();
  return md5(JSON.stringify(list) + (await store.fileSignature(sources.map((source) => source.id))));
}

async function exportSources(): Promise<SourcesFile> {
  const fontes: SourcesFile["fontes"] = [];
  const sources = (await downloadSourcesSublevel.values().all()) as DownloadSource[];
  for (const source of sources.sort((a, b) => (a.order ?? 0) - (b.order ?? 0) || a.url.localeCompare(b.url))) {
    const conteudo = await store.exportRaw(source.id).catch(() => null);
    if (!conteudo) continue;
    fontes.push({ url: source.url, name: source.name, order: source.order, pinned: source.pinned, createdAt: source.createdAt, conteudo });
  }
  return { formato: "medusa-fontes", versao: 1, fontes };
}

// ---------------------------------------------------------------------------------------------
// Juntar o que veio do Drive
// ---------------------------------------------------------------------------------------------
async function mergeLibrary(remote: LibraryFile) {
  let added = 0, updated = 0, achievements = 0;
  const running = await runningGames();
  const addedGames: { shop: GameShop; objectId: string }[] = [];
  // Coleções: união por id.
  const localCollections = (await db.get<string, LibraryFile["colecoes"]>(COLLECTIONS_KEY, { valueEncoding: "json" }).catch(() => null)) ?? [];
  const known = new Set(localCollections.map((item) => item.id));
  const newCollections = (remote.colecoes ?? []).filter((item) => item?.id && !known.has(item.id));
  if (newCollections.length) await db.put(COLLECTIONS_KEY, [...localCollections, ...newCollections], { valueEncoding: "json" });

  for (const item of remote.jogos ?? []) {
    if (!item?.shop || !item.objectId || !item.title) continue;
    let key = levelKeys.game(item.shop, item.objectId);
    let local = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
    const executable = (await exists(item.executablePath)) ? item.executablePath : null;
    if (local?.isDeleted) {
      // Removido neste PC: continua removido. Juntado a outra entrada: os dados vão para a que ficou.
      local = await unitedGame(local);
      if (!local) continue;
      key = levelKeys.game(local.shop, local.objectId);
    } else if (!local) {
      const same = ((await gamesSublevel.values().all()) as Game[])
        .find((game) => !game.isDeleted && isSameFromDrive(game, item, !!executable));
      if (same) {
        local = same;
        key = levelKeys.game(same.shop, same.objectId);
      }
    }
    if (!local) {
      await gamesSublevel.put(key, {
        title: item.title,
        iconUrl: item.iconUrl ?? null,
        libraryHeroImageUrl: item.libraryHeroImageUrl ?? null,
        logoImageUrl: item.logoImageUrl ?? null,
        objectId: item.objectId,
        shop: item.shop,
        remoteId: null,
        isDeleted: false,
        playTimeInMilliseconds: totalOf(fromRemote(item.tempo, item.playTimeInMilliseconds)),
        libreTempo: fromRemote(item.tempo, item.playTimeInMilliseconds),
        lastTimePlayed: item.lastTimePlayed ? new Date(item.lastTimePlayed) : null,
        addedToLibraryAt: item.addedToLibraryAt ? new Date(item.addedToLibraryAt) : new Date(),
        favorite: item.favorite ?? false,
        collectionIds: item.collectionIds ?? [],
        executablePath: executable,
        launchOptions: executable ? item.launchOptions ?? null : null,
        ...(item.libreSteamAppId ? { libreSteamAppId: item.libreSteamAppId } : {}),
      } as Game);
      added++;
      addedGames.push({ shop: item.shop, objectId: item.objectId });
    } else {
      const remoteLast = item.lastTimePlayed ? new Date(item.lastTimePlayed).getTime() : 0;
      const localLast = local.lastTimePlayed ? new Date(local.lastTimePlayed).getTime() : 0;
      const collectionIds = [...new Set([...(local.collectionIds ?? []), ...(item.collectionIds ?? [])])];
      const patch: Partial<Game> = {};
      // Jogo aberto agora: o tempo fica para a próxima sincronização (o launcher ainda está contando).
      if (!running.has(key)) {
        const ledger = mergeLedgers(settle(local, deviceId()), fromRemote(item.tempo, item.playTimeInMilliseconds));
        if (!sameLedger(local.libreTempo, ledger) || totalOf(ledger) !== local.playTimeInMilliseconds) {
          patch.libreTempo = ledger;
          patch.playTimeInMilliseconds = totalOf(ledger);
        }
      }
      if (remoteLast > localLast) patch.lastTimePlayed = new Date(remoteLast);
      if (item.favorite && !local.favorite) patch.favorite = true;
      if (collectionIds.length !== (local.collectionIds ?? []).length) patch.collectionIds = collectionIds;
      if (!local.executablePath && executable) {
        patch.executablePath = executable;
        patch.launchOptions = local.launchOptions ?? item.launchOptions ?? null;
      }
      if (Object.keys(patch).length) {
        await gamesSublevel.put(key, { ...local, ...patch });
        updated++;
      }
    }
    // Conquistas: união (a data mais antiga de cada uma vale).
    if (item.conquistas?.length) {
      await withAchievementLock(key, async () => {
        const stored = (await gameAchievementsSublevel.get(key).catch(() => null)) as GameAchievement | null;
        const united = uniteFromDrive(stored?.unlockedAchievements ?? [], item.conquistas, stored?.resetAt);
        if (!united) return;
        achievements++;
        await gameAchievementsSublevel.put(key, {
          achievements: stored?.achievements ?? [],
          updatedAt: stored?.updatedAt,
          language: stored?.language,
          ...(stored ?? {}),
          unlockedAchievements: united,
        } as GameAchievement);
      });
    }
  }
  // Imagens dos jogos que vieram do Drive (em segundo plano, um por vez).
  if (addedGames.length) {
    void (async () => {
      // Sem importar os módulos de events/ (isso faria o empacotador criar um pedaço compartilhado que
      // roda antes de bootstrap-paths — a Medusa abriria a pasta de dados errada).
      const catalogue = await store.catalogue(await activeSources());
      for (const game of addedGames) {
        if (game.shop === "custom") continue;
        const item = catalogue.item(game.objectId);
        if (!item) continue;
        const [assets] = await withArt([item]).catch(() => [null]);
        if (assets) {
          await gamesShopAssetsSublevel.put(levelKeys.game(game.shop, game.objectId), { ...assets, updatedAt: Date.now(), artV: 2 });
        }
      }
      WindowManager.sendToAppWindows("on-library-batch-complete");
    })().catch((error) => logger.warn("Conta: imagens dos jogos restaurados", error));
  }
  return { added, updated, achievements };
}

async function mergeSources(remote: SourcesFile) {
  const local = (await downloadSourcesSublevel.values().all()) as DownloadSource[];
  const urls = new Set(local.map((source) => source.url));
  let added = 0;
  for (const item of remote.fontes ?? []) {
    if (!item?.url || urls.has(item.url) || !item.conteudo) continue;
    try {
      const meta = await store.importRaw(item.url, item.conteudo);
      await downloadSourcesSublevel.put(meta.id, {
        ...meta,
        name: meta.name ?? item.name,
        url: item.url,
        order: item.order,
        pinned: item.pinned,
        isRemote: true,
        createdAt: item.createdAt ?? new Date().toISOString(),
      } as DownloadSource);
      urls.add(item.url);
      added++;
    } catch (error) {
      logger.warn("Conta: fonte do backup não restaurada", item.name, error);
    }
  }
  return added;
}

// ---------------------------------------------------------------------------------------------
// Transferências
// ---------------------------------------------------------------------------------------------
async function remoteHashes(): Promise<Map<string, string>> {
  const listing = JSON.parse(await driveRun(["lsjson", FOLDER, "--files-only", "--hash"])) as
    { Name: string; Hashes?: { md5?: string; MD5?: string } }[];
  return new Map(listing.map((item) => [item.Name, String(item.Hashes?.md5 ?? item.Hashes?.MD5 ?? "").toLowerCase()]));
}

async function download(name: string): Promise<Buffer> {
  const temp = path.join(app.getPath("temp"), "medusa-" + randomUUID() + "-" + name);
  try {
    await driveRun(["copyto", FOLDER + "/" + name, temp]);
    return await fs.readFile(temp);
  } finally {
    await fs.rm(temp, { force: true });
  }
}

async function upload(name: string, content: Buffer) {
  const temp = path.join(app.getPath("temp"), "medusa-" + randomUUID() + "-" + name);
  try {
    await fs.writeFile(temp, content);
    await driveRun(["copyto", temp, FOLDER + "/" + name]);
  } finally {
    await fs.rm(temp, { force: true });
  }
}

let running: Promise<AccountSyncResult> | null = null;
export interface AccountSyncResult {
  status: "desligado" | "sem-internet" | "ok";
  addedGames: number;
  updatedGames: number;
  achievements: number;
  addedSources: number;
  uploaded: string[];
}

/**
 * Junta a biblioteca, as conquistas e as fontes do Drive com as deste PC e envia o resultado
 * (só o que mudou). force = baixa mesmo que o MD5 no Drive seja o conhecido (ao conectar a conta).
 */
export function syncAccount({ force = false } = {}): Promise<AccountSyncResult> {
  if (running) return running;
  running = (async (): Promise<AccountSyncResult> => {
    const result: AccountSyncResult = { status: "ok", addedGames: 0, updatedGames: 0, achievements: 0, addedSources: 0, uploaded: [] };
    if (!(await preferences()).drive) return { ...result, status: "desligado" };
    if (!(await isOnline())) return { ...result, status: "sem-internet" };
    const state = await readState();
    const hashes = await remoteHashes();

    // Biblioteca + conquistas
    const remoteLibrary = hashes.get(LIBRARY_NAME);
    if (remoteLibrary && (force || remoteLibrary !== state.libraryFile)) {
      const file = JSON.parse((await download(LIBRARY_NAME)).toString("utf8")) as LibraryFile;
      if (file.formato === "medusa-biblioteca") {
        await settleLibrary();
        const merged = await mergeLibrary(file);
        result.addedGames = merged.added;
        result.updatedGames = merged.updated;
        result.achievements = merged.achievements;
      }
      await writeState({ libraryFile: remoteLibrary });
    }
    // Fontes
    const remoteSources = hashes.get(SOURCES_NAME);
    if (remoteSources && (force || remoteSources !== state.sourcesFile)) {
      const file = JSON.parse((await gunzip(await download(SOURCES_NAME))).toString("utf8")) as SourcesFile;
      if (file.formato === "medusa-fontes") result.addedSources = await mergeSources(file);
      await writeState({ sourcesFile: remoteSources });
    }

    // Envia o que mudou (o resultado da junção ou mudanças feitas neste PC).
    await settleLibrary();
    const library = await exportLibrary();
    const libraryBody = md5(JSON.stringify(library));
    const current = await readState();
    if (libraryBody !== current.libraryBody || !remoteLibrary) {
      const content = Buffer.from(JSON.stringify({ ...library, atualizado_em: new Date().toISOString() }, null, 1));
      await upload(LIBRARY_NAME, content);
      await writeState({ libraryBody, libraryFile: md5(content) });
      result.uploaded.push(LIBRARY_NAME);
    }
    // Esta conferência roda a cada 15 min e relia todas as fontes (dezenas de MB) para comparar o
    // conteúdo. Se nenhum arquivo mudou desde a última vez, não há o que comparar.
    const sourcesFiles = await sourcesSignature();
    if (sourcesFiles !== current.sourcesFiles || !remoteSources) {
      const sources = await exportSources();
      const sourcesBody = md5(JSON.stringify(sources));
      if (sources.fontes.length && (sourcesBody !== current.sourcesBody || !remoteSources)) {
        const content = await gzip(Buffer.from(JSON.stringify({ ...sources, atualizado_em: new Date().toISOString() })));
        await upload(SOURCES_NAME, content);
        await writeState({ sourcesBody, sourcesFile: md5(content) });
        result.uploaded.push(SOURCES_NAME);
      }
      await writeState({ sourcesFiles });
      releaseMemorySoon("fontes conferidas com o Drive");
    }
    await writeState({ syncedAt: Date.now() });
    if (result.addedSources) notifyCatalogueUpdated();
    if (result.addedGames || result.updatedGames || result.achievements || result.addedSources || result.uploaded.length) {
      logger.info("Conta sincronizada", JSON.stringify(result));
    }
    if (result.addedGames || result.updatedGames || result.achievements) WindowManager.sendToAppWindows("on-library-batch-complete");
    // Jogos personalizados que vieram do Drive: imagens procuradas em segundo plano.
    if (result.addedGames) void enrichCustomGames().catch(() => undefined);
    return result;
  })()
    .catch((error) => {
      logger.warn("Conta: sincronização com o Drive falhou", error);
      throw error;
    })
    .finally(() => {
      running = null;
    });
  return running;
}

/** Ao abrir o app / voltar a internet: sincroniza sem bloquear nada (erros só no log). */
export function syncAccountQuietly() {
  void syncAccount().catch(() => undefined);
}

/** Algo mudou (jogo fechado, fonte adicionada/removida…): envia em até 1 minuto, agrupando. */
let pushTimer: NodeJS.Timeout | null = null;
export function scheduleAccountSync(delayMs = 60_000) {
  if (pushTimer) clearTimeout(pushTimer);
  pushTimer = setTimeout(() => {
    pushTimer = null;
    syncAccountQuietly();
  }, delayMs);
}

// Conferência periódica (barata: compara MD5 do conteúdo local antes de enviar).
// Saves que não subiram entram junto, para nenhum ficar esperando a Medusa ser reaberta.
setInterval(() => {
  void syncAccount()
    .then(({ status }) => (status === "ok" ? processPendingSaves() : undefined))
    .catch(() => undefined);
}, 15 * 60 * 1000).unref?.();
