/**
 * Medusa — qual jogo da Steam é um jogo adicionado pelo executável. Vale para qualquer jogo: não há
 * lista de jogos, só pistas lidas da instalação (game-clues.ts e game-identity.ts).
 *
 * 1. AppID gravado na pasta (steam_appid.txt, steam_settings, .ini de emulador) → certeza.
 * 2. Nomes candidatos, na ordem de confiança, procurados na loja da Steam.
 * O resultado fica no jogo (libreIdentify), com o motivo quando não acha. Procura de novo quando o
 * nome ou o executável mudam, e uma vez por dia enquanto não achou.
 */
import type { Game } from "@types";
import { exeBuildTime, nameClues, type NameClue } from "./game-clues";

export interface IdentifyResult {
  status: "ok" | "none" | "offline";
  appid: string | null;
  /** De onde veio a resposta ("steam_appid.txt (pasta do jogo)", "Game.ini do RPG Maker"…). */
  source: string | null;
  term: string | null;
  tried: { term: string; source: string }[];
  reason: string;
}

export interface IdentifyState {
  status: IdentifyResult["status"];
  source: string | null;
  term: string | null;
  reason: string;
  at: number;
  /** Nome + executável quando procurou: se mudarem, procura de novo. */
  sig: string;
}

export const identifySignature = (game: Pick<Game, "title" | "executablePath">) =>
  (game.title ?? "").trim().toLowerCase() + "|" + (game.executablePath ?? "").trim().toLowerCase();

const DAY = 24 * 3600 * 1000;

/** Precisa procurar agora? (sem AppID e sem tentativa recente, ou o nome/executável mudou) */
export function needsIdentify(game: Game & { libreIdentify?: IdentifyState }, now = Date.now()) {
  const known = game.libreIdentify;
  const sig = identifySignature(game);
  if (game.libreSteamAppId) return !!known && known.sig !== sig && known.status === "ok" && !/arquivo|steam_|\.ini/i.test(known.source ?? "");
  if (!known || known.sig !== sig) return true;
  return known.status === "offline" || now - known.at > DAY;
}

/** Aviso para a página do jogo (texto simples). */
export function reasonFor(tried: { term: string; source: string }[]) {
  const names = tried.slice(0, 5).map((item) => `“${item.term}” (${item.source})`).join(", ");
  return `A Medusa não achou este jogo na Steam. Procurou por ${names || "nenhum nome legível"}. ` +
    "Ele pode não estar à venda na Steam ou ter outro nome lá. Se você renomear o jogo com o nome da loja, " +
    "a Medusa procura de novo sozinha.";
}

/**
 * search(term, strict) → AppIDs da loja com esse nome, do mais certo ao menos certo; [] = a loja respondeu e
 * não achou; undefined = sem resposta (sem internet ou loja fora do ar).
 * releaseOf(appid) → data de lançamento na Steam (ms) ou null. Para pistas fracas, um .exe gerado mais de
 * 2 anos antes do lançamento não é daquele jogo (um clássico não é o remake de mesmo nome).
 * appIdsInFiles = AppIDs achados nos arquivos da instalação (steam_appid.txt etc.).
 */
const TWO_YEARS = 2 * 365 * 24 * 3600 * 1000;
export async function identify(
  game: Pick<Game, "title" | "executablePath">,
  appIdsInFiles: { id: string; source: string }[],
  search: (term: string, strict: boolean) => Promise<string[] | undefined>,
  releaseOf: (appid: string) => Promise<number | null> = async () => null,
  clues: NameClue[] = nameClues(game),
  buildTime: number | null = exeBuildTime(game.executablePath)
): Promise<IdentifyResult> {
  const fromFile = appIdsInFiles[0];
  if (fromFile) return { status: "ok", appid: fromFile.id, source: fromFile.source, term: null, tried: [], reason: "" };
  const tried: { term: string; source: string }[] = [];
  const discarded: string[] = [];
  let unanswered = false;
  for (const clue of clues) {
    // Nome cortado só vale quando a data do .exe pode conferir o jogo achado.
    if (clue.needsDate && !buildTime) continue;
    const ids = await search(clue.term, clue.strict);
    if (ids === undefined) {
      unanswered = true;
      continue;
    }
    tried.push({ term: clue.term, source: clue.source });
    for (const appid of ids) {
      if (clue.weak && buildTime) {
        const release = await releaseOf(appid).catch(() => null);
        if (release && buildTime < release - TWO_YEARS) {
          discarded.push(`${appid} (lançado em ${new Date(release).getUTCFullYear()}, o .exe é de ${new Date(buildTime).getUTCFullYear()})`);
          continue;
        }
      }
      return { status: "ok", appid, source: clue.source, term: clue.term, tried, reason: "" };
    }
  }
  if (unanswered) {
    return { status: "offline", appid: null, source: null, term: null, tried,
      reason: "A Medusa não conseguiu consultar a loja da Steam agora (sem internet ou loja fora do ar). Ela tenta de novo sozinha." };
  }
  const reason = reasonFor(tried.filter((item) => !/sem a edição|início/.test(item.source))) +
    (discarded.length ? ` Jogos de mesmo nome na Steam foram descartados por serem bem mais novos que o executável: ${discarded.slice(0, 3).join(", ")}.` : "");
  return { status: "none", appid: null, source: null, term: null, tried, reason };
}
