/**
 * Medusa — jogos que rodam sem a Steam, visto na prática, em qualquer loja: o jogo abriu a janela dele, carregou a DLL
 * da Steam e seguiu aberto por 15 segundos sem que a Steam estivesse atendendo a ele. Um jogo que depende dela fecha,
 * abre a Steam ou fica parado numa caixa de mensagem. Tudo por dentro: nada disso aparece para a pessoa.
 * Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import { app } from "electron";

const FIRST_LOOK = 15_000;
/** Ainda carregando (sem janela ou sem a DLL): olha de novo logo. */
const RETRY = 5_000;
const NEXT_LOOK = 15_000;
const ENOUGH_LOOKS = 3;
/** Até aqui, a Steam que aparece foi aberta pelo jogo. */
const STEAM_OPENED_BY_GAME = 60_000;

export type Outcome = "alone" | "needs-steam" | "unknown";

/** O que se vê do jogo aberto. */
export interface Look {
  hasWindow: boolean;
  isDllLoaded: boolean;
  /** A Steam está atendendo a este jogo; null = não dá para saber. */
  isServedBySteam: boolean | null;
}

export function judge(look: Look, isSteamOpen: boolean): Outcome {
  if (isSteamOpen && look.isServedBySteam) return "needs-steam";
  if (isSteamOpen && look.isServedBySteam === null) return "unknown";
  return look.hasWindow && look.isDllLoaded ? "alone" : "unknown";
}

interface Session {
  since: number;
  startedWithSteam: boolean;
  nextLook: number;
  isLooking: boolean;
  passes: number;
  isOver: boolean;
  needsSteam: boolean;
}

const sessions = new Map<string, Session>();

/** A cada conferência dos programas abertos, com o jogo rodando. `look`: null = este jogo não precisa ser olhado. */
export function watchAlone(
  game: string,
  isSteamOpen: boolean,
  now: number,
  look: () => Promise<Look | null>,
  /** Acabou de ficar provado, com o jogo ainda aberto. Uma vez por partida. */
  onProven?: () => void
) {
  let session = sessions.get(game);
  if (!session) {
    session = {
      since: now,
      startedWithSteam: isSteamOpen,
      nextLook: now + FIRST_LOOK,
      isLooking: false,
      passes: 0,
      isOver: false,
      needsSteam: false,
    };
    sessions.set(game, session);
  }
  if (session.isOver) return;
  const isOpenedNow = isSteamOpen && !session.startedWithSteam;
  if (isOpenedNow && now - session.since < STEAM_OPENED_BY_GAME) {
    session.needsSteam = true;
    session.isOver = true;
    return;
  }
  if (session.isLooking || now < session.nextLook) return;
  const current = session;
  current.isLooking = true;
  void look()
    .then((seen) => {
      const outcome = seen && judge(seen, isSteamOpen);
      if (outcome === "alone" && ++current.passes === 1) onProven?.();
      if (outcome === "needs-steam") current.needsSteam = true;
      current.isOver =
        !seen || current.needsSteam || current.passes >= ENOUGH_LOOKS;
      current.nextLook = now + (outcome === "alone" ? NEXT_LOOK : RETRY);
    })
    .catch(() => {
      current.nextLook = now + RETRY;
    })
    .finally(() => {
      current.isLooking = false;
    });
}

export const isWatching = (game: string) => sessions.has(game);

/** O jogo fechou: só agora a prova é anotada, porque a partida inteira conta. */
export function finishWatching(
  game: string,
  executable: string | null | undefined
): Outcome {
  const session = sessions.get(game);
  sessions.delete(game);
  if (!session) return "unknown";
  const outcome = session.needsSteam
    ? "needs-steam"
    : session.passes
      ? "alone"
      : "unknown";
  if (outcome !== "unknown") remember(game, executable, outcome);
  return outcome;
}

const file = () =>
  path.join(app.getPath("userData"), "libre", "dll-mod", "sem-steam.json");
let known: Record<string, string> | null = null;

function read() {
  try {
    known ??= JSON.parse(fs.readFileSync(file(), "utf8")) as Record<
      string,
      string
    >;
  } catch {
    known = {};
  }
  return known;
}

/** Atualizado, o jogo pode ter mudado: o que foi visto vale para aquele programa. */
function stampOf(executable: string | null | undefined, outcome: Outcome) {
  try {
    const { size, mtimeMs } = fs.statSync(executable!);
    const stamp = `${size}|${Math.trunc(mtimeMs)}`;
    return outcome === "alone" ? stamp : `${stamp}|steam`;
  } catch {
    return null;
  }
}

function remember(
  game: string,
  executable: string | null | undefined,
  outcome: Outcome
) {
  const stamp = stampOf(executable, outcome);
  if (!stamp || read()[game] === stamp) return;
  known = { ...read(), [game]: stamp };
  fs.mkdirSync(path.dirname(file()), { recursive: true });
  fs.writeFileSync(file(), JSON.stringify(known, null, 2));
}

const wasSeen = (
  game: string,
  executable: string | null | undefined,
  outcome: Outcome
) => {
  const stamp = stampOf(executable, outcome);
  return !!stamp && read()[game] === stamp;
};

export const hasRunAlone = (
  game: string,
  executable: string | null | undefined
) => wasSeen(game, executable, "alone");

export const needsSteam = (
  game: string,
  executable: string | null | undefined
) => wasSeen(game, executable, "needs-steam");

/** O Windows não deixa abrir para gravação uma DLL que um programa carregou. */
export function isInUse(target: string) {
  try {
    fs.closeSync(fs.openSync(target, "r+"));
    return false;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code !== "ENOENT";
  }
}

/** Instalado pela Steam: as conquistas vão para a conta da pessoa, e nada é trocado. */
export const isInSteamLibrary = (executable: string) =>
  /[\\/]steamapps[\\/]/i.test(executable);
