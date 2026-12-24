/**
 * A Medusa — casa as frases de dois arquivos de texto de formato desconhecido pelo que não é traduzido.
 *
 * Num roteiro ou script, cada frase fica entre aspas (ou entre marcas) no meio de comandos e identificadores.
 * Tirando as frases, sobra um esqueleto igual nas duas línguas: alinhando os esqueletos, uma frase nova ou apagada
 * no meio não desloca as outras. Trechos em que há mais de um jeito de casar ficam de fora.
 */
import type { Entry, Phrases } from "./phrases";

interface Line {
  /** A linha sem as frases. */
  frame: string;
  entries: Pick<Entry, "start" | "end">[];
}

/** "frase" ou >frase</marca, sempre na mesma linha. */
const TEXTS = /"((?:[^"\\]|\\.)*)"|(?<=>)([^<>]+)(?=<\/)/g;
const HOLE = "\u0001";
const COMMENT = /^\s*(?:\/\/|--|#|;|<!--)/;

const textsOf = (line: string) =>
  [...line.matchAll(TEXTS)].map(({ 0: all, 1: quoted, index }) => ({
    value: quoted ?? all,
    start: index + (quoted === undefined ? 0 : 1),
  }));

/** Todas as frases entre aspas ou marcas, com a posição delas no arquivo. */
export const quotedTexts = (text: string) =>
  linesOf(text, () => false).flatMap(({ entries }) => entries);

/** O que aparece igual nos dois arquivos é identificador ou nome próprio: faz parte do esqueleto. */
function linesOf(text: string, shared: (value: string) => boolean): Line[] {
  const lines: Line[] = [];
  let offset = 0;
  for (const raw of text.split("\n")) {
    if (raw.trim() && !COMMENT.test(raw)) {
      const entries: Line["entries"] = [];
      let frame = "";
      let position = 0;
      for (const { value, start } of textsOf(raw)) {
        if (!value.trim() || shared(value)) continue;
        const end = start + value.length;
        frame += raw.slice(position, start) + HOLE;
        position = end;
        entries.push({ start: offset + start, end: offset + end });
      }
      frame += raw.slice(position);
      lines.push({ frame: frame.trim().replace(/\s+/g, " "), entries });
    }
    offset += raw.length + 1;
  }
  return lines;
}

const valuesOf = (text: string) =>
  new Set(
    text.split("\n").flatMap((line) => textsOf(line).map(({ value }) => value))
  );

type Range = [ownFrom: number, ownTo: number, from: number, to: number];

/** Linhas que só aparecem uma vez em cada lado, na maior sequência em que a ordem é a mesma. */
function anchorsOf(own: Line[], other: Line[], range: Range) {
  const [ownFrom, ownTo, from, to] = range;
  const places = new Map<string, { own: number[]; other: number[] }>();
  const note = (
    lines: Line[],
    start: number,
    end: number,
    side: "own" | "other"
  ) => {
    for (let at = start; at < end; at++) {
      const place = places.get(lines[at].frame) ?? { own: [], other: [] };
      if (place[side].length < 2) place[side].push(at);
      places.set(lines[at].frame, place);
    }
  };
  note(own, ownFrom, ownTo, "own");
  note(other, from, to, "other");
  const unique = [...places.values()]
    .filter((place) => place.own.length === 1 && place.other.length === 1)
    .map((place) => [place.own[0], place.other[0]] as const)
    .sort((a, b) => a[0] - b[0]);

  // Maior subsequência crescente.
  const tails: number[] = [];
  const previous = new Array<number>(unique.length);
  unique.forEach(([, position], item) => {
    let low = 0;
    let high = tails.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (unique[tails[middle]][1] < position) low = middle + 1;
      else high = middle;
    }
    previous[item] = low ? tails[low - 1] : -1;
    tails[low] = item;
  });
  const chain: (readonly [number, number])[] = [];
  for (let item = tails.at(-1) ?? -1; item >= 0; item = previous[item])
    chain.push(unique[item]);
  return chain.reverse();
}

/** Tantas frases seguidas sem nada único entre elas só têm a ordem como prova. */
const MAX_SURE = 12;

/** Um nome sem algarismos: os que acabam em número são tratados como sequência. */
const letters = (value: number) =>
  String(value).replace(/\d/g, (digit) => "abcdefghij"[Number(digit)]);

/** HireCrewTutorial, menu2: nomes usados pelo código. */
const INTERNAL = /^\w*(?:[a-z][A-Z]|[A-Za-z]\d)\w*$/;

/** O comando em que a frase está, sem os números e os nomes que mudam de uma linha para a outra. */
const placeOf = ({ frame }: Line, item: number) =>
  `${item}:${frame.replace(/"[^"]*"/g, '""').replace(/\d+/g, "0")}`;

/**
 * Comandos que recebem frases de verdade, com mais de uma palavra. Os que só recebem uma palavra (require "menu")
 * usam nomes internos, que não podem ser trocados.
 */
const spokenPlaces = (text: string, lines: Line[]) =>
  new Set(
    lines.flatMap((line) =>
      line.entries.flatMap(({ start, end }, item) =>
        /\p{L}\S*\s+\S*\p{L}/u.test(text.slice(start, end))
          ? [placeOf(line, item)]
          : []
      )
    )
  );

/**
 * Um trecho curto, entre duas linhas certas, com os mesmos comandos nos dois arquivos: cada linha é a sua par, mesmo
 * que o texto original ainda apareça em outro lugar da tradução (numa coluna ao lado, por exemplo).
 */
function pairByShape(
  own: { text: string; lines: Line[] },
  other: { text: string; lines: Line[] },
  shared: (value: string) => boolean
): [Line, Line][] | null {
  const isSame =
    own.lines.length === other.lines.length &&
    own.lines.length <= MAX_SURE &&
    own.lines.every(({ frame }, at) => frame === other.lines[at].frame);
  if (!isSame) return null;
  return own.lines.map((line, at) => {
    const twin = other.lines[at];
    const changed = line.entries.flatMap((entry, item) => {
      const value = own.text.slice(entry.start, entry.end);
      const { start, end } = twin.entries[item];
      const translated = other.text.slice(start, end);
      // Os dois existem nos dois arquivos: são nomes internos em outra ordem, não uma tradução.
      return value === translated || (shared(value) && shared(translated))
        ? []
        : [item];
    });
    const only = ({ frame, entries }: Line) => ({
      frame,
      entries: changed.map((item) => entries[item]),
    });
    return [only(line), only(twin)];
  });
}

/** null = os esqueletos não combinam. */
export function readAligned(
  own: string,
  other: string
): [Phrases, Phrases] | null {
  const [ownValues, otherValues] = [valuesOf(own), valuesOf(other)];
  const shared = (value: string) =>
    ownValues.has(value) && otherValues.has(value);
  const [a, b] = [linesOf(own, shared), linesOf(other, shared)];
  const count = (lines: Line[]) =>
    lines.reduce((sum, { entries }) => sum + entries.length, 0);
  if (Math.max(count(a), count(b)) < 5) return null;
  // As mesmas linhas, sem nenhum texto.
  const [bareA, bareB] = [own, other].map((text) => linesOf(text, () => false));

  const pairs: [Line, Line, isSure: boolean][] = [];
  const ranges: Range[] = [[0, a.length, 0, b.length]];
  while (ranges.length) {
    const range = ranges.pop()!;
    const [ownFrom, ownTo, from, to] = range;
    const shaped = pairByShape(
      { text: own, lines: bareA.slice(ownFrom, ownTo) },
      { text: other, lines: bareB.slice(from, to) },
      shared
    );
    if (shaped) {
      shaped.forEach(([line, twin], at) => {
        a[ownFrom + at] = line;
        b[from + at] = twin;
        pairs.push([line, twin, true]);
      });
      continue;
    }
    const hasText = ({ entries }: Line) => entries.length > 0;
    const left = a.slice(ownFrom, ownTo).filter(hasText);
    const right = b.slice(from, to).filter(hasText);
    if (!left.length || !right.length) continue;
    const isSame =
      left.length === right.length &&
      left.every(({ frame }, at) => frame === right[at].frame);
    // Muitas de uma vez: primeiro tenta achar o que as separa.
    if (isSame && left.length <= MAX_SURE) {
      left.forEach((line, at) => pairs.push([line, right[at], true]));
      continue;
    }
    const anchors = anchorsOf(a, b, range);
    if (!anchors.length) {
      if (isSame)
        left.forEach((line, at) => pairs.push([line, right[at], false]));
      continue;
    }
    let [ownStart, start] = [ownFrom, from];
    for (const [ownAt, at] of anchors) {
      pairs.push([a[ownAt], b[at], true]);
      ranges.push([ownStart, ownAt, start, at]);
      [ownStart, start] = [ownAt + 1, at + 1];
    }
    ranges.push([ownStart, ownTo, start, to]);
  }

  // As certas ganham um nome só delas; as que só têm a ordem dividem o mesmo.
  const known = new Map<Line, string>();
  pairs.forEach(([line, twin, isSure], item) => {
    const key = isSure ? `par:${letters(item)}:` : "";
    known.set(line, key);
    known.set(twin, key);
  });
  const matched = a.reduce(
    (sum, line) => sum + (known.has(line) ? line.entries.length : 0),
    0
  );
  if (!matched || matched < count(a) * 0.5) return null;
  const spoken = spokenPlaces(own, a);
  const entriesOf = (text: string, lines: Line[], side: string) =>
    lines.flatMap((line, at) =>
      line.entries.flatMap((entry, item) => {
        const value = text.slice(entry.start, entry.end);
        if (!spoken.has(placeOf(line, item)) || INTERNAL.test(value)) return [];
        const key = known.get(line) ?? `${side}:${letters(at)}:`;
        return [{ ...entry, key: key && key + "x".repeat(item + 1) }];
      })
    );
  const isWhole = a.length === b.length;
  const format = "esqueleto";
  return [
    { format, isWhole, entries: entriesOf(own, a, "jogo") },
    { format, isWhole, entries: entriesOf(other, b, "traducao") },
  ];
}
