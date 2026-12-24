/**
 * A Medusa — qual tradução serve para qual jogo (sem lista de jogos: vale para qualquer um).
 * Sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import type { TranslationReason, TranslationVerdict } from "@types";
import type { Translation } from "./site";

/** O que se sabe do jogo antes de baixar qualquer coisa. */
export interface GameFacts {
  title: string;
  /** Lançamento do jogo na loja, em milissegundos. */
  releaseDate: number | null;
  store: Store | null;
  /** Versões achadas na instalação (.exe, pasta, título do download). */
  versions: string[];
  /** Quando o estúdio gerou a versão instalada, em milissegundos. */
  builtAt?: number | null;
}

export type Store =
  | "Steam"
  | "GOG"
  | "Epic Games"
  | "Microsoft"
  | "Ubisoft"
  | "EA";

export interface MatchedTranslation {
  translation: Translation;
  verdict: TranslationVerdict;
  /** Por que esse resultado. */
  reasons: TranslationReason[];
}

const ROMAN: Record<string, string> = {
  ii: "2",
  iii: "3",
  iv: "4",
  vi: "6",
  vii: "7",
  viii: "8",
  ix: "9",
  xi: "11",
  xii: "12",
  xiii: "13",
  xiv: "14",
  xv: "15",
};

const words = (title: string) =>
  title
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[™®©]/g, "")
    .toLowerCase()
    .replace(/['’´`]/g, "")
    .replace(/&/g, " and ")
    .replace(/[^\p{L}\p{N}+]+/gu, " ")
    .trim()
    .split(" ")
    .map((word) => ROMAN[word] ?? word);

/** Ano entre parênteses: diz de qual jogo com esse nome se trata, mas não faz parte do nome. */
const YEAR = /\s*\((\d{4})\)\s*$/;

/** Nome comparável: sem acentos, símbolos, artigos de marca e numerais romanos. */
export const gameKey = (title: string) =>
  words(
    title
      .replace(YEAR, "")
      .replace(/\s*\((?:classic|original)\)\s*$/i, "")
      .replace(/^(?:disney|marvel)(?:'s|’s)?\s+/i, "")
  ).join(" ");

/**
 * Edições que são o mesmo jogo com extras. "Remastered", "Remake", "Redux", "HD" e "Enhanced" NÃO entram:
 * são outros arquivos, e a tradução de um não serve no outro.
 */
const EDITIONS =
  /\b(?:(?:game of the year|goty|gold|complete|ultimate|deluxe|premium|special|legendary|extended|definitive|collectors|directors|anniversary)(?: (?:edition|collection|season|cut|bundle))?|complete season|\d+th anniversary edition|and dlc.*)$/;
export const baseKey = (title: string) => {
  const key = gameKey(title);
  const base = key.replace(EDITIONS, "").trim();
  return base.length > 1 ? base : key;
};

const STORES: [Store, RegExp][] = [
  ["Steam", /\bsteam\b/i],
  ["GOG", /\bgog\b/i],
  ["Epic Games", /\bepic\b/i],
  ["Microsoft", /\b(?:game ?pass|microsoft|ms store|windows store)\b/i],
  ["Ubisoft", /\b(?:ubisoft|uplay)\b/i],
  ["EA", /\b(?:origin|ea app|ea play)\b/i],
];

type Version = number[];
const toVersion = (text: string): Version | null => {
  const match = /\d+(?:\.\d+)*/.exec(text);
  return match ? match[0].split(".").map(Number) : null;
};
/** "1.10" e "1.1.0": os números finais zerados não contam. */
const compareVersions = (a: Version, b: Version) => {
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const difference = (a[i] ?? 0) - (b[i] ?? 0);
    if (difference) return difference;
  }
  return 0;
};

export interface Supported {
  any: boolean;
  stores: Store[];
  ranges: { from: Version; to: Version | null }[];
}

/** "1.00 até 1.10 e Steam", "Steam (v1.3) e GOG (v1.4g)", "Todas", "1.10 ou Superior"… */
export function parseSupported(text: string): Supported {
  const number = String.raw`v?\.?\s*(\d+(?:\.\d+)*)[a-z]*`;
  const ranges: Supported["ranges"] = [];
  let rest = text;

  rest = rest.replace(
    new RegExp(`${number}\\s*(?:até|ate|a|-|~)\\s*${number}`, "gi"),
    (_all, from, to) => {
      ranges.push({ from: toVersion(from)!, to: toVersion(to)! });
      return " ";
    }
  );
  rest = rest.replace(
    new RegExp(`${number}\\s*(?:ou superior(?:es)?|ou mais|\\+)`, "gi"),
    (_all, from) => {
      ranges.push({ from: toVersion(from)!, to: null });
      return " ";
    }
  );
  for (const match of rest.matchAll(new RegExp(number, "gi"))) {
    const version = toVersion(match[1])!;
    ranges.push({ from: version, to: version });
  }

  return {
    any: /\btodas?\b/i.test(text),
    stores: STORES.filter(([, pattern]) => pattern.test(text)).map(
      ([store]) => store
    ),
    ranges,
  };
}

/** Versões que o .exe declara e que não dizem nada (padrão dos motores e compiladores). */
const isMeaningful = (version: Version) =>
  version.length > 1 &&
  version.some((part, index) => index > 0 && part > 0) &&
  version[0] < 1000;

const inRange = (version: Version, range: Supported["ranges"][number]) => {
  // "1.02" cobre "1.2" do .exe: as postagens escrevem as subversões com dois dígitos.
  if (range.to === null) return compareVersions(version, range.from) >= 0;
  return (
    compareVersions(version, range.from) >= 0 &&
    compareVersions(version, range.to) <= 0
  );
};

/**
 * Muitos jogos gravam no .exe a versão do motor (Unity 5.6, Unreal 4.27). Só dá para dizer que a versão é
 * outra quando ela começa pelo mesmo número das que a tradução aceita.
 */
const isComparable = ([major]: Version, { ranges }: Supported) =>
  ranges.some(({ from, to }) => major === from[0] || major === to?.[0]);

const DAY = 86_400_000;

/** O site escreve "Resident Evil 2 Remake"; nas lojas, os dois jogos se chamam só "Resident Evil 2". */
const REMAKE = / remake$/;
const REMAKE_ERA = Date.UTC(2015, 0, 1);

export function judge(
  game: GameFacts,
  translation: Translation
): MatchedTranslation | null {
  if (translation.addon) return null;

  const key = gameKey(translation.game);
  const same =
    gameKey(game.title) === key ||
    (REMAKE.test(key) &&
      gameKey(game.title) === key.replace(REMAKE, "") &&
      (game.releaseDate ?? 0) >= REMAKE_ERA);
  if (!same && baseKey(game.title) !== baseKey(translation.game)) return null;

  const reasons: TranslationReason[] = [same ? "nome-igual" : "outra-edicao"];

  // Um jogo mais novo que a tradução tem o mesmo nome de um antigo (remakes: Dead Space, Resident Evil 4).
  const year = YEAR.exec(translation.game)?.[1];
  const released = translation.released
    ? Date.parse(translation.released)
    : null;
  const yearMismatch =
    !!year &&
    !!game.releaseDate &&
    Math.abs(new Date(game.releaseDate).getUTCFullYear() - Number(year)) > 1;
  const older =
    !!released && !!game.releaseDate && game.releaseDate - released > 120 * DAY;
  if (older || yearMismatch) {
    if (!same) return null;
    return {
      translation,
      verdict: "improvavel",
      reasons: [...reasons, "mais-antiga"],
    };
  }

  const supported = parseSupported(translation.supported);
  let against = !same;
  if (!supported.any) {
    if (game.store && supported.stores.length) {
      const fits = supported.stores.includes(game.store);
      reasons.push(fits ? "loja-certa" : "loja-diferente");
      against ||= !fits;
    }
    if (supported.ranges.length) {
      const known = game.versions
        .map(toVersion)
        .filter(
          (version): version is Version => !!version && isMeaningful(version)
        );
      if (!known.length) reasons.push("versao-desconhecida");
      else if (
        known.some((version) =>
          supported.ranges.some((range) => inRange(version, range))
        )
      ) {
        reasons.push("versao-certa");
      } else if (!known.some((version) => isComparable(version, supported))) {
        reasons.push("versao-desconhecida");
      } else {
        reasons.push("versao-diferente");
        against = true;
      }
    }
  }

  // O jogo foi gerado depois da última atualização da tradução: quem traduziu usou uma versão anterior.
  const revised = translation.revised ? Date.parse(translation.revised) : null;
  if (
    !supported.any &&
    game.builtAt &&
    revised &&
    game.builtAt - revised > 30 * DAY &&
    !reasons.includes("versao-certa")
  ) {
    reasons.push("jogo-mais-novo");
    against = true;
  }

  // Outra edição, mas feita exatamente para a versão instalada: são os arquivos deste jogo mesmo.
  const exact = supported.ranges.some(
    ({ from, to }) =>
      to &&
      isMeaningful(from) &&
      !compareVersions(from, to) &&
      game.versions
        .map(toVersion)
        .some((own) => own && !compareVersions(own, from))
  );
  if (!same && exact && !reasons.includes("loja-diferente")) against = false;

  return { translation, verdict: against ? "talvez" : "boa", reasons };
}

/** Um download das fontes serve para esta tradução? Só diz que sim quando a versão do título prova. */
export function fitsDownload(
  { supported: text }: Translation,
  download: { versions: string[]; store: Store | null; sameGame: boolean }
) {
  const supported = parseSupported(text);
  // "Todas" vale para todas as versões do jogo da postagem, não para outra edição dele.
  if (supported.any) return download.sameGame;
  if (
    download.store &&
    supported.stores.length &&
    !supported.stores.includes(download.store)
  ) {
    return false;
  }
  return download.versions
    .map(toVersion)
    .some(
      (version) =>
        version && supported.ranges.some((range) => inRange(version, range))
    );
}

const VERDICT_ORDER: TranslationVerdict[] = ["boa", "talvez", "improvavel"];
const score = (item: MatchedTranslation) =>
  VERDICT_ORDER.indexOf(item.verdict) * 100 +
  (item.reasons.includes("versao-diferente") ? 60 : 0) +
  (item.reasons.includes("jogo-mais-novo") ? 60 : 0) +
  (item.reasons.includes("loja-diferente") ? 60 : 0) -
  (item.reasons.includes("nome-igual") ? 40 : 0) -
  (item.reasons.includes("loja-certa") ? 10 : 0) -
  (item.reasons.includes("versao-certa") ? 10 : 0) +
  (item.translation.kind === "dublagem" ? 20 : 0) +
  (item.translation.language === "pt-PT" ? 30 : 0);

/** Traduções para este jogo, a mais adequada primeiro. */
export function findTranslations(
  game: GameFacts,
  list: Translation[]
): MatchedTranslation[] {
  const key = gameKey(game.title);
  const gameYear = game.releaseDate
    ? new Date(game.releaseDate).getUTCFullYear()
    : null;
  // Dois jogos com este nome no site, e um deles diz de qual se trata (ano ou "Remake").
  const isNamed = ({ game: name }: Translation) => {
    if (REMAKE.test(gameKey(name)))
      return (game.releaseDate ?? 0) >= REMAKE_ERA;
    const year = YEAR.exec(name)?.[1];
    return !!year && !!gameYear && Math.abs(gameYear - Number(year)) <= 1;
  };
  const hasNamed = list.some(
    (item) => gameKey(item.game).replace(REMAKE, "") === key && isNamed(item)
  );

  return list
    .map((translation) => judge(game, translation))
    .filter((item): item is MatchedTranslation => !!item)
    .map(
      (item): MatchedTranslation =>
        hasNamed && item.verdict !== "improvavel" && !isNamed(item.translation)
          ? {
              ...item,
              verdict: "improvavel",
              reasons: [...item.reasons, "mesmo-nome"],
            }
          : item
    )
    .sort(
      (a, b) =>
        score(a) - score(b) ||
        (a.translation.updated < b.translation.updated ? 1 : -1)
    );
}

/** O jogo já vem em português? Lê o campo de idiomas da Steam (em qualquer idioma da interface). */
export function officialPortuguese(
  languages: string | null | undefined
): "br" | "pt" | "nao" | "desconhecido" {
  if (!languages?.trim()) return "desconhecido";
  const text = languages.split(/<br\s*\/?>/i)[0].replace(/<[^>]+>/g, "");
  if (/portugu[eê]se?s?\s*(?:-|\()?\s*(?:do\s+)?bra[sz]il/i.test(text))
    return "br";
  return /portugu/i.test(text) ? "pt" : "nao";
}
