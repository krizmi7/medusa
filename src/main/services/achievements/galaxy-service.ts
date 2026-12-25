/**
 * Medusa — recebe as conquistas dos jogos da GOG direto do jogo, no lugar do programa GOG Galaxy.
 *
 * A DLL da GOG que vem com o jogo procura o Galaxy numa porta do próprio PC (127.0.0.1:9977). Enquanto um jogo desses
 * está aberto, a Medusa atende ali: entrega a lista de conquistas e registra a que o jogo avisar. Nada é trocado na
 * pasta do jogo, não há conta e nada sai do PC. Com o GOG Galaxy aberto a porta é dele, e a Medusa não interfere.
 * Só a conquista que o próprio jogo avisa é marcada. Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { app } from "electron";
import type { Game, GameAchievement, SteamAchievement } from "@types";
import { gameAchievementsSublevel, levelKeys } from "@main/level";
import { achievementsLogger } from "../logger";
import { getAchievementSchema } from "./achievement-schema";
import { inspectInstall, type InstallInfo } from "./game-identity";
import {
  GalaxyReader,
  galaxyTalk,
  ownerOf,
  type GalaxyAchievement,
  type GalaxyGame,
  type GalaxyState,
} from "./galaxy-messages";
import { mergeAchievements } from "./merge-achievements";
import { isInSteamLibrary } from "./runs-alone";
import { hasMovedSaves } from "./save-guard";

const PORT = 9977;
const RETRY_PORT = 10_000;
/** O jogo procura o Galaxy ao abrir: aberto por mais tempo sem procurar, não vai procurar. */
const ENOUGH_TO_CONNECT = 90_000;
/** Mandado abrir e nunca visto aberto. */
const NEVER_OPENED = 5 * 60_000;
const TRIES = 3;

type LocateSaves = (game: Game) => Promise<{ files: string[] }>;

interface Waiting {
  game: Game;
  clientId: string | null;
  /** Quando foi visto aberto pela primeira vez, com a Medusa atendendo. */
  since: number | null;
  isLinked: boolean;
  sockets: Set<net.Socket>;
}

const waiting = new Map<string, Waiting>();
let server: net.Server | null = null;
let isPortTaken = false;
let nextTry = 0;

const keyOf = (game: Pick<Game, "shop" | "objectId">) =>
  levelKeys.game(game.shop, game.objectId);

// ---------------------------------------------------------------------------------------------
// O que já se viu de cada jogo
// ---------------------------------------------------------------------------------------------

interface Seen {
  /** O programa do jogo, para esquecer o que se viu quando ele é atualizado. */
  stamp?: string;
  /** "linked" = o jogo já procurou a Medusa; "silent" = ficou aberto e não procurou. */
  result?: "linked" | "silent";
  /** Quando se ligou pela primeira vez, e quanto se jogou desde então (até saber se os saves continuam no lugar). */
  linkedAt?: number;
  minutes?: number;
  /** "kept" = continuam; "moved" = o jogo trocou de pasta, e a Medusa parou de atender. */
  saves?: "kept" | "moved";
}

const file = () =>
  path.join(app.getPath("userData"), "libre", "conquistas-gog.json");
let known: Record<string, Seen> | null = null;

function records() {
  try {
    known ??= JSON.parse(fs.readFileSync(file(), "utf8")) as Record<
      string,
      Seen
    >;
  } catch {
    known = {};
  }
  return known;
}

function remember(key: string, change: Seen) {
  const before = records()[key];
  const after = { ...before, ...change };
  if (JSON.stringify(before) === JSON.stringify(after)) return;
  known = { ...records(), [key]: after };
  fs.mkdirSync(path.dirname(file()), { recursive: true });
  fs.writeFileSync(`${file()}.novo`, JSON.stringify(known, null, 2));
  fs.renameSync(`${file()}.novo`, file());
}

function stampOf(executable: string | null | undefined) {
  try {
    const { size, mtimeMs } = fs.statSync(executable!);
    return `${size}|${Math.trunc(mtimeMs)}`;
  } catch {
    return undefined;
  }
}

/**
 * O jogo entrega as conquistas ao Galaxy. Só ter a DLL não basta: há jogos da Steam que a trazem para jogar em grupo
 * (Stardew Valley) ou que levam as duas lojas na mesma pasta (Silent Hill 2). A cópia da GOG se declara.
 */
export function usesGalaxy(info: InstallInfo) {
  if (!info.executable || info.galaxyEmulator) return false;
  if (info.gog) return true;
  return (
    info.galaxySdk &&
    !info.steamApi &&
    !info.emulators.length &&
    !isInSteamLibrary(info.executable)
  );
}

/** null = o jogo não usa a DLL da GOG. */
export function galaxyState(
  game: Pick<Game, "shop" | "objectId">,
  info: InstallInfo
): GalaxyState | null {
  if (!usesGalaxy(info)) return null;
  const key = keyOf(game);
  const seen = records()[key];
  if (seen?.saves === "moved") return "protected";
  if (isPortTaken && waiting.has(key)) return "taken";
  const isSame = seen?.stamp === stampOf(info.executable);
  if (seen?.result === "linked" || waiting.get(key)?.isLinked) return "linked";
  // Da GOG, mas sem a DLL à vista: só conta depois de o jogo procurar a Medusa.
  if (!info.galaxySdk) return null;
  return isSame && seen?.result === "silent" ? "silent" : "waiting";
}

/** Jogou mais que isto depois de se ligar: é nesse progresso que a pessoa está, e trocar de novo seria pior. */
const SETTLED_MINUTES = 15;

/** Fim da partida de um jogo que se ligou: os saves de antes continuam sendo os dele? Devolve true se não. */
async function checkSaves(game: Game, minutes: number, locate: LocateSaves) {
  const key = keyOf(game);
  const seen = records()[key];
  if (!seen?.linkedAt || seen.saves) return false;
  const total = (seen.minutes ?? 0) + minutes;
  if (total >= SETTLED_MINUTES) {
    remember(key, { saves: "kept", minutes: undefined });
    return false;
  }
  const { files } = await locate(game);
  const hasMoved = hasMovedSaves(files, seen.linkedAt);
  remember(key, hasMoved ? { saves: "moved" } : { minutes: total });
  if (hasMoved)
    achievementsLogger.warn("GOG: o jogo trocou de pasta de saves", game.title);
  return hasMoved;
}

// ---------------------------------------------------------------------------------------------
// Atendimento
// ---------------------------------------------------------------------------------------------

/** Sem os nomes oficiais não há como saber o que o jogo está liberando. */
async function listFor(game: Game): Promise<GalaxyAchievement[]> {
  const schema = await getAchievementSchema(game.objectId, game.shop).catch(
    (): SteamAchievement[] => []
  );
  const stored = (await gameAchievementsSublevel
    .get(keyOf(game))
    .catch(() => null)) as GameAchievement | null;
  const unlocked = new Map(
    (stored?.unlockedAchievements ?? []).map((item) => [
      item.name.toUpperCase(),
      item.unlockTime,
    ])
  );
  return schema.map(({ name, displayName, description }) => ({
    name,
    displayName: displayName || name,
    description: description ?? "",
    unlockTime: unlocked.get(name.toUpperCase()) ?? null,
  }));
}

async function register(game: Game, name: string, unlockTime: number) {
  const achievement = { name, unlockTime, origin: "medusa-local" as const };
  for (let attempt = 1; attempt <= TRIES; attempt++) {
    try {
      await mergeAchievements(game, [achievement], true);
      return;
    } catch (error) {
      achievementsLogger.error("GOG: conquista não registrada", name, error);
      await new Promise((resolve) => setTimeout(resolve, 2000));
    }
  }
}

function talkWith(socket: net.Socket) {
  const reader = new GalaxyReader();
  const answer = galaxyTalk(async (clientId): Promise<GalaxyGame | null> => {
    const found = ownerOf([...waiting.values()], clientId);
    if (!found) {
      achievementsLogger.warn("GOG: jogo não reconhecido", clientId);
      return null;
    }
    const { game } = found;
    found.isLinked = true;
    found.sockets.add(socket);
    socket.once("close", () => found.sockets.delete(socket));
    remember(keyOf(game), {
      result: "linked",
      linkedAt: records()[keyOf(game)]?.linkedAt ?? Date.now(),
      stamp: stampOf(inspectInstall(game).executable),
    });
    achievementsLogger.log("GOG: o jogo está ligado à Medusa", game.title);
    let queue = Promise.resolve();
    return {
      userName: "Medusa",
      achievements: () => listFor(game),
      unlock: (name, time) => {
        achievementsLogger.log("GOG: o jogo avisou", game.title, name);
        queue = queue.then(() => register(game, name, time || Date.now()));
      },
    };
  });

  let queue = Promise.resolve();
  socket.on("error", () => socket.destroy());
  socket.on("data", (data) => {
    queue = queue
      .then(async () => {
        for (const message of reader.push(data)) {
          const response = await answer(message);
          if (socket.writable) socket.write(response);
        }
      })
      .catch((error) => {
        achievementsLogger.warn("GOG: mensagem não entendida", error);
        socket.destroy();
      });
  });
}

function listen() {
  if (server || Date.now() < nextTry) return Promise.resolve();
  nextTry = Date.now() + RETRY_PORT;
  const next = net.createServer(talkWith);
  server = next;
  return new Promise<void>((resolve) => {
    next.once("error", (error: NodeJS.ErrnoException) => {
      if (server === next) server = null;
      isPortTaken = error.code === "EADDRINUSE";
      achievementsLogger.log("GOG: a porta não está livre", error.code);
      resolve();
    });
    // Só este PC alcança: nenhum outro da rede consegue se ligar aqui.
    next.listen(PORT, "127.0.0.1", () => {
      isPortTaken = false;
      resolve();
    });
  });
}

function stopWhenIdle() {
  if (waiting.size) return;
  server?.close();
  server = null;
  isPortTaken = false;
  nextTry = 0;
}

function forget(key: string) {
  for (const socket of waiting.get(key)?.sockets ?? []) socket.destroy();
  waiting.delete(key);
  stopWhenIdle();
}

/** O jogo vai abrir, ou foi visto aberto: a Medusa passa a atender. Nunca impede o jogo de abrir. */
export async function awaitGalaxy(game: Game, isRunning = false) {
  if (process.platform !== "win32") return;
  const key = keyOf(game);
  let entry = waiting.get(key);
  if (!entry) {
    const info = inspectInstall(game);
    if (!usesGalaxy(info) || records()[key]?.saves === "moved") return;
    entry = {
      game,
      clientId: info.gog?.clientId ?? null,
      since: null,
      isLinked: false,
      sockets: new Set(),
    };
    waiting.set(key, entry);
    // Já deixa a lista pronta: baixada na hora, ela poderia chegar tarde para o jogo.
    void getAchievementSchema(game.objectId, game.shop).catch(() => []);
    if (!isRunning) giveUpLater(key, entry);
  }
  await listen();
  if (isRunning && !isPortTaken) entry.since ??= Date.now();
}

function giveUpLater(key: string, entry: Waiting) {
  setTimeout(() => {
    if (waiting.get(key) !== entry || entry.since) return;
    if (entry.sockets.size) giveUpLater(key, entry);
    else forget(key);
  }, NEVER_OPENED).unref();
}

/** O jogo fechou. Devolve true se a Medusa parou de atendê-lo para proteger o progresso. */
export async function finishGalaxy(game: Game, locate: LocateSaves) {
  const key = keyOf(game);
  const entry = waiting.get(key);
  if (!entry) return false;
  const isLong = !!entry.since && Date.now() - entry.since > ENOUGH_TO_CONNECT;
  if (!entry.isLinked && isLong && !isPortTaken)
    remember(key, {
      result: "silent",
      stamp: stampOf(inspectInstall(game).executable),
    });
  forget(key);
  if (!entry.isLinked) return false;
  const minutes = entry.since ? (Date.now() - entry.since) / 60_000 : 0;
  return checkSaves(game, minutes, locate);
}
