/**
 * Medusa: onde cada jogo guarda os saves (para todos os jogos, inclusive os adicionados pelo .exe).
 *
 * Ordem de decisão (a mais confiável primeiro):
 *   1. Pasta escolhida pelo usuário (com arquivos). Se ela for a pasta de instalação do jogo, só os
 *      arquivos de save dela entram — nunca o jogo inteiro.
 *   2. Manifesto do Ludusavi (jogos conhecidos), quando ele acha arquivos neste PC.
 *   3. Regra do motor do jogo (RPG Maker, Ren'Py, Unity, Unreal, GameMaker, Godot) com arquivos.
 *   4. O que a Medusa aprendeu na última partida (arquivos gravados enquanto o jogo estava aberto).
 *   5. Pasta "remote" do Goldberg/GSE e busca pelo nome do jogo.
 *   6. Regra do motor sem arquivos ainda (o jogo nunca salvou, mas a pasta é conhecida).
 *
 * O resultado (3 a 6) vira um "jogo personalizado" do Ludusavi com os padrões de arquivo — assim a
 * sincronização com o Drive, a cópia local, a exportação e a restauração usam exatamente os mesmos
 * arquivos. A pasta escolhida pelo usuário nunca é trocada sem ele pedir.
 */
import { app } from "electron";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import type { Game } from "@types";
import { Ludusavi } from "./ludusavi";
import { logger } from "./logger";
import { inspectInstall } from "./achievements/game-identity";

const resources = app.isPackaged ? process.resourcesPath : path.resolve(__dirname, "../..");
const load = createRequire(path.join(resources, "libre", "loader.cjs"));

interface Spec {
  dir: string;
  pattern: string;
}
interface LocatorFile {
  path: string;
  bytes: number;
  mtimeMs: number;
}
interface LocatorResult {
  source: "engine" | "emulator" | "search" | "session" | "user";
  engine: string | null;
  reason: string;
  specs: Spec[];
  files: LocatorFile[];
}
interface Locator {
  detectSaveLocation(game: object, roots?: object): LocatorResult | null;
  learnFromSession(game: object, options: { since: number; until?: number; exclude?: string[] }): LocatorResult | null;
  refineUserFolder(folder: string, game: object): LocatorResult | null;
  listSpec(spec: Spec): LocatorFile[];
  toLudusaviGlobs(specs: Spec[]): string[];
}
let cached: Locator | null = null;
const locator = (): Locator => (cached ??= load("./save-locator.cjs") as Locator);

export type SaveSource = "user" | "manifest" | "engine" | "session" | "emulator" | "search" | "none";
export interface SaveLocation {
  source: SaveSource;
  /** Texto curto para a tela: de onde veio a informação. */
  reason: string;
  engine: string | null;
  specs: Spec[];
  /** Globs gravados no Ludusavi (vazio quando o manifesto cuida do jogo). */
  globs: string[];
  files: { path: string; bytes: number }[];
  /** Pasta que o usuário escolheu, quando houver (mesmo que a Medusa use outra coisa). */
  userFolder: string | null;
  /** Aviso para a tela (ex.: a pasta escolhida está vazia). */
  note: string | null;
}

// ---------------------------------------------------------------------------------------------
// Registro do que a Medusa decidiu (por jogo)
// ---------------------------------------------------------------------------------------------

interface StoredLocation {
  source: SaveSource;
  reason: string;
  engine: string | null;
  specs: Spec[];
  globs: string[];
  userFolder: string | null;
  at: number;
}
const storeFile = () => path.join(app.getPath("userData"), "libre", "save-locations.json");
function readStore(): Record<string, StoredLocation> {
  try {
    return JSON.parse(fs.readFileSync(storeFile(), "utf8"));
  } catch {
    return {};
  }
}
function writeStore(store: Record<string, StoredLocation>) {
  fs.mkdirSync(path.dirname(storeFile()), { recursive: true });
  const tmp = storeFile() + ".tmp";
  fs.writeFileSync(tmp, JSON.stringify(store, null, 1));
  fs.renameSync(tmp, storeFile());
}
const sameList = (a: string[] = [], b: string[] = []) => a.length === b.length && a.every((item, i) => item === b[i]);

type GameRef = Pick<Game, "shop" | "objectId" | "title" | "executablePath">;

function gameInfo(game: GameRef) {
  let appIds: string[] = [];
  try {
    appIds = inspectInstall(game).appIds;
  } catch {
    /* sem executável */
  }
  if (game.shop === "steam" && /^\d+$/.test(game.objectId) && !appIds.includes(game.objectId)) appIds.push(game.objectId);
  return { title: game.title, executablePath: game.executablePath ?? null, appIds };
}

async function ludusaviEntry(objectId: string): Promise<string[] | null> {
  const config = await Ludusavi.getConfig().catch(() => null);
  const entry = config?.customGames?.find((item) => item.name === objectId);
  return entry?.files?.length ? entry.files : null;
}

const toFiles = (files: LocatorFile[]) => files.map((file) => ({ path: path.normalize(file.path), bytes: file.bytes }));

/** Entradas repetidas juntadas: a pasta de saves que o usuário escolheu na que saiu vale para a que ficou. */
export async function adoptUserFolder(from: GameRef, to: GameRef) {
  const store = readStore();
  const chosen = store[from.objectId];
  if (!chosen?.userFolder || store[to.objectId]?.userFolder) return;
  await Ludusavi.setCustomGameFiles(to.objectId, chosen.globs.length ? chosen.globs : [chosen.userFolder]);
  store[to.objectId] = { ...chosen, at: Date.now() };
  writeStore(store);
}

/** Grava (ou atualiza) o jogo personalizado do Ludusavi e o registro da decisão. */
async function persist(game: GameRef, location: SaveLocation) {
  const store = readStore();
  const previous = store[game.objectId];
  const current = await ludusaviEntry(game.objectId);
  if (!sameList(current ?? [], location.globs)) {
    await Ludusavi.setCustomGameFiles(game.objectId, location.globs.length ? location.globs : null);
  }
  if (
    !previous ||
    !sameList(previous.globs, location.globs) ||
    previous.source !== location.source ||
    previous.userFolder !== location.userFolder
  ) {
    store[game.objectId] = {
      source: location.source,
      reason: location.reason,
      engine: location.engine,
      specs: location.specs,
      globs: location.globs,
      userFolder: location.userFolder,
      at: Date.now(),
    };
    writeStore(store);
    logger.info("Saves: local definido", game.title, location.source, location.reason, location.globs.slice(0, 4));
  }
}

function fromLocator(result: LocatorResult, source: SaveSource, userFolder: string | null, note: string | null): SaveLocation {
  return {
    source,
    reason: result.reason,
    engine: result.engine,
    specs: result.specs,
    globs: locator().toLudusaviGlobs(result.specs),
    files: toFiles(result.files),
    userFolder,
    note,
  };
}

// ---------------------------------------------------------------------------------------------
// Decisão
// ---------------------------------------------------------------------------------------------

/**
 * Onde ficam os saves deste jogo neste PC. manifestFiles(title) lista o que o manifesto do Ludusavi
 * acha (null quando o jogo não está no manifesto). Grava no Ludusavi o que decidir.
 */
export async function resolveSaveLocation(
  game: GameRef,
  canonical: string | null,
  manifestFiles: (title: string) => Promise<{ path: string; bytes: number }[]>
): Promise<SaveLocation> {
  const store = readStore();
  const stored = store[game.objectId];
  const entry = await ludusaviEntry(game.objectId);
  const info = gameInfo(game);
  const loc = locator();

  // 1. Escolha do usuário: a entrada do Ludusavi que não foi a Medusa que escreveu.
  const userChoice = entry && !(stored && sameList(stored.globs, entry)) ? entry[0] : stored?.userFolder ?? null;
  if (userChoice) {
    const refined = loc.refineUserFolder(userChoice, info);
    if (refined && refined.specs.length && refined.files.length) {
      const location = fromLocator(refined, "user", userChoice, "Você escolheu a pasta do jogo: entram só os arquivos de save dela.");
      location.reason = refined.engine ? `${refined.reason} (dentro da pasta que você escolheu)` : refined.reason;
      await persist(game, location);
      return location;
    }
    const direct = loc.listSpec({ dir: userChoice, pattern: "**" });
    if (direct.length || !refined) {
      if (direct.length) {
        // Mantém a pasta exatamente como o usuário escolheu (sem trocar a entrada do Ludusavi).
        if (stored?.userFolder !== userChoice || stored?.source !== "user") {
          const globs = entry ?? [userChoice];
          store[game.objectId] = { source: "user", reason: "Pasta escolhida por você", engine: null, specs: [{ dir: userChoice, pattern: "**" }], globs, userFolder: userChoice, at: Date.now() };
          writeStore(store);
        }
        return { source: "user", reason: "Pasta escolhida por você", engine: null, specs: [{ dir: userChoice, pattern: "**" }], globs: entry ?? [userChoice], files: toFiles(direct), userFolder: userChoice, note: null };
      }
    }
    // Pasta escolhida vazia: tenta achar os saves de verdade, sem esquecer a escolha.
    const auto = loc.detectSaveLocation(info);
    if (auto?.files.length) {
      const location = fromLocator(auto, auto.source as SaveSource, userChoice, "A pasta que você escolheu está vazia; a Medusa achou os saves em outro lugar.");
      await persist(game, location);
      return location;
    }
    return { source: "user", reason: "Pasta escolhida por você", engine: null, specs: [{ dir: userChoice, pattern: "**" }], globs: entry ?? [userChoice], files: [], userFolder: userChoice, note: null };
  }

  // 2. Manifesto do Ludusavi.
  if (canonical) {
    const files = await manifestFiles(canonical).catch(() => []);
    if (files.length) {
      if (entry && stored) {
        // Um local que a Medusa tinha deduzido antes não pode ficar por cima do manifesto.
        await Ludusavi.setCustomGameFiles(game.objectId, null);
        delete store[game.objectId];
        writeStore(store);
      }
      return { source: "manifest", reason: `Manifesto do Ludusavi: “${canonical}”`, engine: null, specs: [], globs: [], files, userFolder: null, note: null };
    }
  }

  // 3–6. Detecção automática e o que foi aprendido na última partida.
  const auto = loc.detectSaveLocation(info);
  let result: SaveLocation | null = null;
  if (auto?.files.length && auto.source === "engine") result = fromLocator(auto, "engine", null, null);
  if (!result && stored?.source === "session") {
    const files = stored.specs.flatMap((spec) => loc.listSpec(spec));
    if (files.length) result = fromLocator({ ...stored, source: "session", files } as LocatorResult, "session", null, null);
  }
  if (!result && auto?.files.length) result = fromLocator(auto, auto.source as SaveSource, null, null);
  if (!result && auto) result = fromLocator(auto, "engine", null, null);
  if (result) {
    await persist(game, result);
    return result;
  }
  if (entry && stored) {
    await Ludusavi.setCustomGameFiles(game.objectId, null);
    delete store[game.objectId];
    writeStore(store);
  }
  return {
    source: "none",
    reason: canonical ? `Manifesto do Ludusavi: “${canonical}” (nenhum arquivo neste PC)` : "Ainda não encontrado",
    engine: null,
    specs: [],
    globs: [],
    files: [],
    userFolder: null,
    note: null,
  };
}

/**
 * Depois de uma partida, para jogos sem save encontrado: procura os arquivos que o jogo gravou
 * enquanto estava aberto. Não mexe na escolha do usuário. Devolve true se aprendeu um local novo.
 */
export async function learnSaveLocation(game: GameRef, since: number, hasSaves: boolean): Promise<boolean> {
  if (hasSaves || !Number.isFinite(since)) return false;
  const store = readStore();
  if (store[game.objectId]?.source === "user") return false;
  const exclude = [app.getPath("userData"), path.dirname(process.execPath)];
  const learned = locator().learnFromSession(gameInfo(game), { since, until: Date.now(), exclude });
  if (!learned || !learned.files.length) {
    logger.info("Saves: nada gravado durante a partida", game.title);
    return false;
  }
  const location = fromLocator(learned, "session", null, null);
  location.reason = "Aprendido na última partida: " + learned.specs.map((spec) => spec.dir).join(", ");
  await persist(game, location);
  return true;
}

/** "Procurar de novo": esquece o que a Medusa deduziu (nunca a escolha do usuário). */
export async function forgetDetectedLocation(game: GameRef) {
  const store = readStore();
  const stored = store[game.objectId];
  if (!stored || stored.source === "user") return;
  const entry = await ludusaviEntry(game.objectId);
  if (entry && sameList(entry, stored.globs)) await Ludusavi.setCustomGameFiles(game.objectId, stored.userFolder ? [stored.userFolder] : null);
  delete store[game.objectId];
  writeStore(store);
}

/** "Usar a detecção automática": desfaz a pasta escolhida pelo usuário. */
export async function clearUserFolder(game: GameRef) {
  const store = readStore();
  delete store[game.objectId];
  writeStore(store);
  await Ludusavi.setCustomGameFiles(game.objectId, null);
}

/** Jogo original da Steam (steam_api sem emulador): o Goldberg não age nele. */
export function isOriginalSteamGame(game: GameRef): boolean {
  if (!game.executablePath) return false;
  try {
    const info = inspectInstall(game);
    return info.steamApi && info.emulators.length === 0 && info.goldbergDirs.length === 0;
  } catch {
    return false;
  }
}
