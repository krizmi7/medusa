/**
 * A Medusa — leva as frases de um jogo do GameMaker traduzido para outra versão do mesmo jogo.
 *
 * As frases ficam no meio do código, sem nome. O que diz qual é qual é o lugar: a rotina em que a frase está e o
 * que o código faz em volta dela. As duas versões são alinhadas rotina por rotina, e cada frase do jogo recebe a
 * que ocupa o mesmo lugar na tradução. Do arquivo traduzido só vêm frases e desenhos de letras acentuadas: o
 * código continua sendo o do jogo instalado. Sem lista de jogos. Testado em scripts/medusa/test-traducoes.mjs.
 */
import { isPhrase, sameCodes } from "./phrase-rules";
import {
  GameMakerFile,
  type Drawing,
  type ExtendedFont,
  type Font,
  type Instruction,
} from "./gamemaker-file";

// ===== Frases guardadas por nome =====

/** Um identificador: sem espaço e sem jeito de frase. */
const isName = (text: string) => /^[A-Za-z][\w.-]{2,}$/.test(text);

/** Funções que guardam "nome → frase" (listas de textos por idioma). */
const STORES = /^ds_map_(?:add|set|replace)$/;
const MIN_STORED = 20;

/** nome → posição da frase, na rotina que guarda os textos do idioma original, e todas as rotinas desse tipo. */
function storedTexts(file: GameMakerFile) {
  let best = new Map<string, number>();
  let bestScore = 0;
  const tables = new Set<string>();
  for (const name of file.code.keys()) {
    const texts = new Map<string, number>();
    let recent: number[] = [];
    for (const { text, call, token } of file.instructions(name)) {
      if (text !== null) recent.push(text);
      if (!call) {
        if (token.startsWith("=")) recent = [];
        continue;
      }
      // Os valores são empurrados de trás para a frente: a frase vem antes do nome.
      const [value, key] = recent.slice(-2);
      if (
        STORES.test(call.name) &&
        key !== undefined &&
        isName(file.texts[key])
      )
        texts.set(file.texts[key], value);
      recent = [];
    }
    if (texts.size < MIN_STORED) continue;
    tables.add(name);
    // Com vários idiomas no jogo, o original é o que usa letras simples.
    const score = [...texts.values()].filter((at) =>
      // eslint-disable-next-line no-control-regex
      /^[\x00-\x7f]*[A-Za-z]{2}[\x00-\x7f]*$/.test(file.texts[at])
    ).length;
    if (score > bestScore) [best, bestScore] = [texts, score];
  }
  return { texts: best, tables };
}

// ===== Alinhar as rotinas =====

interface Place {
  /** Posição na lista de frases. */
  index: number;
  text: string;
  /** O que o código faz antes e depois, sem e com os números. */
  near: string;
  around: string[];
  codes: string;
  ending: string;
  size: number;
  words: Set<string>;
  numbers: string;
}

const CONTEXT = 3;
/** Marcas do próprio jogo no fim da frase ("/%%", "#"), que dizem a ele o que fazer em seguida. */
const endingOf = (text: string) =>
  /[^\p{L}\p{N}\s.!?,:;"')\]]*$/u.exec(text)![0];

/** As frases de uma rotina, na ordem, com o que há em volta. */
function placesOf(
  file: GameMakerFile,
  list: Instruction[],
  stored: Map<string, number>
): Place[] {
  // Buscar uma frase pelo nome dá no mesmo que ter a frase ali.
  const steps: { token: string; index: number | null }[] = [];
  for (let at = 0; at < list.length; at++) {
    const { token, text } = list[at];
    // Conversões de tipo mudam conforme de onde a frase vem.
    if (token === "7") continue;
    if (text === null) {
      steps.push({ token, index: null });
      continue;
    }
    const byName = stored.get(file.texts[text]);
    if (byName === undefined) {
      steps.push({ token: "T", index: text });
      continue;
    }
    steps.push({ token: "T", index: byName });
    const next = list[at + 1]?.token === "7" ? at + 2 : at + 1;
    if (list[next]?.call?.count === 1) at = next;
  }

  return steps.flatMap(({ index }, at) => {
    if (index === null) return [];
    const around = [
      ...steps.slice(Math.max(0, at - CONTEXT), at),
      ...steps.slice(at + 1, at + 1 + CONTEXT),
    ].map(({ token }) => token);
    const text = file.texts[index];
    return [
      {
        index,
        text,
        around,
        near: around
          .map((token) => (token.startsWith("n:") ? "n" : token))
          .join("|"),
        codes: text.replace(/[\p{L}\p{N}\s.,!?'"-]+/gu, ""),
        ending: endingOf(text),
        size: Math.log(text.length + 2),
        words: new Set(text.match(/\p{Lu}[\p{L}]{3,}|\d+/gu) ?? []),
        numbers: (text.match(/\d+(?:\.\d+)*/g) ?? []).join(),
      },
    ];
  });
}

/** O quanto duas frases parecem ser a mesma, uma em cada versão. Abaixo de zero, não são. */
function likeness(a: Place, b: Place) {
  // Ao lado de uma frase, o código de sempre pode ter mudado só os números (posição na tela).
  const equal =
    a.around.filter((token, at) => token === b.around[at]).length /
    (a.around.length || 1);
  let score = -1;
  if (equal === 1) score = 2;
  else if (a.near === b.near) score = 1 + equal / 2;
  if (a.text === b.text) return score + (a.text.length > 3 ? 4 : 1);
  // Uma frase não vira um nome interno, nem o contrário.
  if (isPhrase(a.text) !== isPhrase(b.text)) return -4;
  const gap = Math.abs(a.size - b.size);
  if (gap < 0.45 || Math.abs(a.text.length - b.text.length) <= 4) score += 1;
  // Bem mais longa: o jogo pode ter passado a montar a frase em pedaços.
  else score -= gap < 0.8 ? 0.6 : 2.5;
  if (a.numbers !== b.numbers && a.numbers && b.numbers) score -= 2;
  if (a.ending || b.ending) score += a.ending === b.ending ? 1 : -2;
  if (a.codes || b.codes) score += a.codes === b.codes ? 1 : -0.3;
  let shared = 0;
  for (const word of a.words) if (b.words.has(word)) shared++;
  return score + Math.min(shared, 2);
}
const MIN_LIKENESS = 1;
const MAX_CELLS = 60_000_000;

/** O melhor casamento em ordem entre as frases de duas rotinas. */
function align(own: Place[], other: Place[]): [Place, Place][] {
  const [rows, columns] = [own.length, other.length];
  if (!rows || !columns || rows * columns > MAX_CELLS) return [];
  const width = columns + 1;
  const best = new Float32Array(width * 2);
  const steps = new Uint8Array((rows + 1) * width);
  for (let row = 1; row <= rows; row++) {
    const now = (row % 2) * width;
    const before = width - now;
    best[now] = 0;
    for (let column = 1; column <= columns; column++) {
      const score = likeness(own[row - 1], other[column - 1]);
      const match = best[before + column - 1] + score;
      const [up, left] = [best[before + column], best[now + column - 1]];
      const isMatch = score >= MIN_LIKENESS && match >= up && match >= left;
      best[now + column] = isMatch ? match : Math.max(up, left);
      steps[row * width + column] = isMatch ? 1 : up >= left ? 2 : 3;
    }
  }
  const pairs: [Place, Place][] = [];
  for (let row = rows, column = columns; row && column; ) {
    const step = steps[row * width + column];
    if (step === 1) pairs.push([own[--row], other[--column]]);
    else if (step === 2) row--;
    else column--;
  }
  return pairs.reverse();
}

/** Colisões têm no nome o número do outro objeto, que muda quando o jogo ganha objetos. */
const familyOf = (name: string) => /^(.+_Collision_)\d+$/.exec(name)?.[1];

/** As rotinas da tradução que podem ser esta: a de mesmo nome ou as que só mudaram de número. */
function routineFinder(other: GameMakerFile) {
  const families = new Map<string, string[]>();
  for (const name of other.code.keys()) {
    const family = familyOf(name);
    if (family) families.set(family, [...(families.get(family) ?? []), name]);
  }
  return (name: string) => {
    const family = familyOf(name);
    if (family) return families.get(family) ?? [];
    return other.code.has(name) ? [name] : [];
  };
}

// ===== Letras acentuadas =====

const lettersOf = (font: Font) =>
  new Map(font.glyphs.map((glyph) => [glyph.char, glyph.bytes]));

/** O desenho de uma letra dentro do desenho da fonte. null = fica fora dele. */
function letterIn({ picture, area }: Drawing, glyph: Buffer): Drawing | null {
  const [x, y, width, height] = [2, 4, 6, 8].map((at) =>
    glyph.readUInt16LE(at)
  );
  return x + width <= area.width && y + height <= area.height
    ? { picture, area: { x: area.x + x, y: area.y + y, width, height } }
    : null;
}

/** Parte dos pontos iguais, contando só os que alguma das duas letras pinta. `lower`: linhas a mais no topo de b. */
function sameInk(a: Drawing, b: Drawing, lower: number) {
  const [width, height] = [
    Math.max(a.area.width, b.area.width),
    Math.max(a.area.height, b.area.height),
  ];
  const isInk = ({ picture, area }: Drawing, x: number, y: number) =>
    x < area.width &&
    y >= 0 &&
    y < area.height &&
    picture.pixels[((area.y + y) * picture.width + area.x + x) * 4 + 3] > 127;
  let [painted, equal] = [0, 0];
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const [one, two] = [isInk(a, x, y), isInk(b, x, y + lower)];
      if (one || two) painted++;
      if (one && two) equal++;
    }
  return painted ? equal / painted : null;
}

const COMMON = [...Array(94).keys()].map((at) => at + 33);
/** De 0 a 1: o quanto as letras sem acento das duas fontes são o mesmo desenho. */
function sameFont(
  a: Map<number, Buffer>,
  ownDrawing: Drawing,
  b: Map<number, Buffer>,
  otherDrawing: Drawing,
  lower: number
) {
  const scores = COMMON.flatMap((char) => {
    const [one, two] = [a.get(char), b.get(char)];
    if (!one || !two) return [];
    const [own, other] = [
      letterIn(ownDrawing, one),
      letterIn(otherDrawing, two),
    ];
    const score = own && other ? sameInk(own, other, lower) : 0;
    return score === null ? [] : [score];
  });
  return scores.length >= 40
    ? scores.reduce((sum, score) => sum + score, 0) / scores.length
    : 0;
}
const MIN_SAME_FONT = 0.8;
/** Com o mesmo nome, aceita a letra refeita num tamanho um pouco diferente. */
const MIN_SAME_FACE = 0.6;
const OFFSETS = [0, 1, -1, 2, -2, 3, -3];

/** As fontes do jogo que ganham os caracteres que faltam, copiados da mesma fonte na tradução. */
function extendFonts(
  own: GameMakerFile,
  other: GameMakerFile,
  needed: Set<number>
): ExtendedFont[] {
  const candidates = other
    .fonts()
    .filter(({ glyphs }) => glyphs.some(({ char }) => needed.has(char)))
    .flatMap((font) =>
      other.drawings(font).map((drawing) => ({
        drawing,
        letters: lettersOf(font),
        face: font.face,
      }))
    );
  return own.fonts().flatMap((font) => {
    const letters = lettersOf(font);
    const lacking = [...needed].filter((char) => !letters.has(char));
    const [drawing] = own.drawings(font);
    if (!letters.has(65) || !lacking.length || !drawing) return [];
    const [best] = candidates
      .flatMap((item) => OFFSETS.map((lower) => ({ ...item, lower })))
      .map((item) => ({
        ...item,
        score: sameFont(
          letters,
          drawing,
          item.letters,
          item.drawing,
          item.lower
        ),
      }))
      .sort((a, b) => b.score - a.score);
    const enough = best?.face === font.face ? MIN_SAME_FACE : MIN_SAME_FONT;
    if (!best || best.score < enough) return [];
    const extra = lacking.flatMap((char) => {
      const bytes = best.letters.get(char);
      const letter = bytes && letterIn(best.drawing, bytes);
      return letter ? [extraGlyph(char, bytes, letter, best.lower)] : [];
    });
    return extra.length ? [{ font, own: drawing, extra }] : [];
  });
}
/** A letra na altura da fonte do jogo, sem os ajustes entre pares de letras, que são da outra fonte. */
function extraGlyph(
  char: number,
  original: Buffer,
  { picture, area }: Drawing,
  lower: number
) {
  // Só tira linhas do topo; para descer uma letra seria preciso inventar linhas.
  const cut = Math.max(0, Math.min(lower, area.height - 1));
  const bytes = Buffer.from(original.subarray(0, 16));
  bytes.writeUInt16LE(area.height - cut, 8);
  bytes.writeUInt16LE(0, 14);
  return {
    glyph: { char, bytes },
    picture,
    area: { ...area, y: area.y + cut, height: area.height - cut },
  };
}

/** "ação" → "acao": para um jogo cujas fontes não têm acento e não puderam ganhar. */
const plain = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[ªº]/g, (letter) => (letter === "ª" ? "a" : "o"));

// ===== O arquivo inteiro =====

export interface AdaptedGame {
  bytes: Buffer;
  done: number;
  total: number;
  missing: number;
}

const yieldNow = () => new Promise((resolve) => setImmediate(resolve));
const PAUSE_EVERY = 100;

/** null = não é do GameMaker, ou é de uma versão que não sabemos ler. */
export async function adaptGameMaker(
  ownBytes: Buffer,
  otherBytes: Buffer,
  signal?: AbortSignal
): Promise<AdaptedGame | null> {
  const own = GameMakerFile.open(ownBytes);
  const other = GameMakerFile.open(otherBytes);
  if (!own || !other) return null;

  const [ownStored, otherStored] = [storedTexts(own), storedTexts(other)];
  /** Frase do jogo → traduções encontradas para ela e quantas vezes. */
  const votes = new Map<number, Map<string, number>>();
  const vote = (index: number, text: string) => {
    const options = votes.get(index) ?? new Map<string, number>();
    options.set(text, (options.get(text) ?? 0) + 1);
    votes.set(index, options);
  };
  const phrases = new Set<number>();
  for (const [name, index] of ownStored.texts) {
    phrases.add(index);
    const match = otherStored.texts.get(name);
    if (match !== undefined) vote(index, other.texts[match]);
  }

  const routinesFor = routineFinder(other);
  let turn = 0;
  for (const name of own.code.keys()) {
    if (++turn % PAUSE_EVERY === 0) {
      await yieldNow();
      signal?.throwIfAborted();
    }
    if (ownStored.tables.has(name)) continue;
    const places = placesOf(own, own.instructions(name), ownStored.texts);
    places.forEach(({ index }) => phrases.add(index));
    if (!places.length) continue;
    const [best] = routinesFor(name)
      .map((match) =>
        align(
          places,
          placesOf(other, other.instructions(match), otherStored.texts)
        )
      )
      .sort((a, b) => b.length - a.length);
    for (const [a, b] of best ?? []) vote(a.index, b.text);
  }

  const changes = new Map<number, string>();
  let [done, total, missing] = [0, 0, 0];
  for (const index of phrases) {
    const original = own.texts[index];
    if (!isSpoken(original)) continue;
    total++;
    const options = votes.get(index);
    if (!options) {
      missing++;
      continue;
    }
    const [[translated]] = [...options].sort((a, b) => b[1] - a[1]);
    if (translated === original) {
      done++;
      continue;
    }
    if (
      endingOf(original) !== endingOf(translated) ||
      !sameCodes(original, translated)
    )
      continue;
    changes.set(index, translated);
    done++;
  }

  const needed = new Set(
    [...changes.values()]
      .flatMap((text) => [...text])
      .map((letter) => letter.codePointAt(0)!)
      .filter((char) => char > 126)
  );
  const fonts = extendFonts(own, other, needed);
  const hasLetters = own.fonts().every((font) => {
    const letters = lettersOf(font);
    return [...needed].every((char) => letters.has(char));
  });
  if (!fonts.length && !hasLetters)
    for (const [index, text] of changes) changes.set(index, plain(text));

  try {
    const bytes = own.write(changes, fonts);
    // Relê o que gravou: cada frase precisa estar onde o jogo vai procurar.
    const written = GameMakerFile.open(bytes);
    const isRight = own.texts.every(
      (text, index) => written?.texts[index] === (changes.get(index) ?? text)
    );
    return isRight ? { bytes, done, total, missing } : null;
  } catch {
    return null;
  }
}

/** Frase que aparece na tela, e não nome de arquivo, de variável ou de configuração. */
const isSpoken = (text: string) =>
  isPhrase(text) && (/\S\s+\S/.test(text) || /^\W*\p{Lu}/u.test(text));
