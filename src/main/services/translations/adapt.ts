/**
 * A Medusa — leva os textos de uma tradução para outra versão do jogo.
 *
 * A base é sempre o arquivo do jogo instalado: cada frase dele recebe a tradução da frase de mesmo nome, e o que
 * a tradução não tem continua como está. Nada além de texto muda. Na dúvida (códigos diferentes dentro da frase,
 * frases fora de ordem, formato desconhecido), fica o original; se sobrar pouco traduzido, não se adapta nada.
 * Sem lista de jogos, sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import fs from "node:fs/promises";
import path from "node:path";
import type { FilePair } from "./compat";
import { adaptGameMaker } from "./gamemaker";
import { fits, isPhrase } from "./phrase-rules";
import {
  decodeText,
  encodeText,
  readBoth,
  readScripts,
  type Decoded,
  type Entry,
} from "./phrases";

// ===== As frases são mesmo as mesmas? =====

interface Pair {
  key: string;
  start: number;
  end: number;
  original: string;
  translated: string;
}

const mean = (values: number[]) =>
  values.reduce((sum, value) => sum + value, 0) / values.length;

/**
 * Frase curta vira frase curta, longa vira longa: com as frases trocadas de lugar, isso some.
 * De -1 a 1; null = todas têm quase o mesmo tamanho e não dá para saber.
 */
export function sizeMatch(pairs: Pick<Pair, "original" | "translated">[]) {
  const centered = (texts: string[]) => {
    const sizes = texts.map((text) => Math.log(text.length + 2));
    const middle = mean(sizes);
    return sizes.map((size) => size - middle);
  };
  const a = centered(pairs.map(({ original }) => original));
  const b = centered(pairs.map(({ translated }) => translated));
  const spread = (values: number[]) =>
    Math.sqrt(mean(values.map((value) => value ** 2)));
  if (spread(a) < 0.2 || spread(b) < 0.2) return null;
  return mean(a.map((value, at) => value * b[at])) / (spread(a) * spread(b));
}

const MIN_MATCH = 0.7;
const WINDOW = 24;

/** Nomes que acabam em número (line12): uma frase nova no meio pode ter empurrado as outras. */
const NUMBERED = /\d[^\d/#]{0,2}(?:\/\D*)?$/;
/** Só o número, ou quase (12, s12): com poucas frases, não há como conferir. */
const BARE_NUMBER = /(?:^|[/#:])[^\d/#:]{0,3}\d+[^\d/#]{0,2}(?:\/\D*)?$/;

/** Fica só o que dá para confiar. `byOrder`: a frase não tem nome próprio, só a ordem dela no arquivo. */
function trusted(pairs: Pair[], byOrder: (pair: Pair) => boolean): Pair[] {
  const isFew =
    pairs.filter(({ key }) => NUMBERED.test(key)).length < WINDOW / 2;
  const isWeak = (pair: Pair) =>
    byOrder(pair) || (isFew ? BARE_NUMBER : NUMBERED).test(pair.key);
  const weak = pairs.filter(isWeak);
  const strong = pairs.filter((pair) => !isWeak(pair));
  const isOdd =
    strong.length >= WINDOW / 2 && (sizeMatch(strong) ?? 1) < MIN_MATCH;
  const kept = new Set(isOdd ? [] : strong);
  // Uma frase nova no meio desloca só as seguintes: a conferência é por trechos.
  const parts = Math.floor(weak.length / WINDOW) || 1;
  for (let part = 0; part < parts && weak.length >= WINDOW / 2; part++) {
    const isLast = part === parts - 1;
    const slice = weak.slice(
      part * WINDOW,
      isLast ? undefined : (part + 1) * WINDOW
    );
    if ((sizeMatch(slice) ?? 0) >= MIN_MATCH)
      slice.forEach((pair) => kept.add(pair));
  }
  return pairs.filter((pair) => kept.has(pair));
}

// ===== Um arquivo =====

export interface AdaptedText {
  bytes: Buffer;
  /** Frases do arquivo do jogo que ficaram traduzidas, e quantas ele tem. */
  done: number;
  total: number;
  /** Frases do jogo que a tradução não conhece: sinal de que ela é de outra versão. */
  missing: number;
}

/** Aspas curvas, reticências e travessões do Windows: 128 a 159, que em latin1 são outra coisa. */
const WINDOWS_SIGNS = "€\x81‚ƒ„…†‡ˆ‰Š‹Œ\x8dŽ\x8f\x90‘’“”•–—˜™š›œ\x9džŸ";
const withWindowsSigns = (text: string) =>
  text.replace(
    /[\x80-\x9f]/g,
    (sign) => WINDOWS_SIGNS[sign.charCodeAt(0) - 128]
  );
/** Um ou outro sinal num texto em inglês. Com muitos, é outro alfabeto, e as letras sairiam trocadas. */
const hasFewSigns = (text: string) =>
  (text.match(/[^\0-\x7f]/g)?.length ?? 0) <= text.length * 0.005;

/** Em que codificação gravar para o jogo entender os acentos. null = as duas não combinam. */
function targetEncoding(game: Decoded, translated: Decoded) {
  if (game.encoding.startsWith("utf16")) return game;
  // Quem traduziu trocou para UTF-16, e a marca no começo avisa o jogo.
  if (translated.encoding.startsWith("utf16")) {
    const isReadable = game.encoding === "utf8" || hasFewSigns(game.text);
    return translated.bom && isReadable ? translated : null;
  }
  if (game.ascii) return translated;
  const isSame = translated.encoding === game.encoding;
  return isSame || translated.ascii ? game : null;
}

const groupByKey = (entries: Entry[]) => {
  const groups = new Map<string, Entry[]>();
  for (const entry of entries) {
    const group = groups.get(entry.key);
    if (group) group.push(entry);
    else groups.set(entry.key, [entry]);
  }
  return groups;
};
/** Trocado de propósito por alguns tradutores para o jogo abrir no idioma certo. */
const LANGUAGE_SETTING = /[/_.@](?:language|locale|idioma|lang)$/i;

/**
 * Junta o arquivo do jogo com o da tradução. null = não é texto. Num roteiro (`isScript`), só o que está entre
 * aspas pode ser frase.
 */
export function adaptText(
  gameBytes: Buffer,
  translatedBytes: Buffer,
  isScript = false
): AdaptedText | null {
  const game = decodeText(gameBytes);
  const translated = decodeText(translatedBytes);
  if (!game || !translated) return null;
  const target = targetEncoding(game, translated);
  // As posições não mudam: cada sinal continua sendo uma letra só.
  if (game.encoding === "latin1" && target?.encoding.startsWith("utf16"))
    game.text = withWindowsSigns(game.text);

  const [own, other] = isScript
    ? readScripts(game.text, translated.text)
    : readBoth(game.text, translated.text);
  const valueOf = ({ start, end }: Entry) => game.text.slice(start, end);
  const total = own.entries.filter((entry) => isPhrase(valueOf(entry))).length;
  // Não poder juntar não prova nada sobre a versão.
  const untouched = { bytes: gameBytes, done: 0, total, missing: 0 };
  if (!target) return untouched;

  const ownGroups = groupByKey(own.entries);
  const otherGroups = groupByKey(other.entries);
  const pairs: Pair[] = [];
  const settings: Pair[] = [];
  let missing = 0;
  for (const [key, group] of ownGroups) {
    const matches = otherGroups.get(key);
    // Nome repetido: sem a mesma quantidade nos dois, não há como saber qual é qual.
    const isKnown = matches?.length === group.length;
    group.forEach((entry, at) => {
      const original = valueOf(entry);
      const isText = isPhrase(original);
      if (!isKnown) {
        if (isText && !own.isWhole) missing++;
        return;
      }
      const { start, end } = matches[at];
      const value = translated.text.slice(start, end);
      const pair = { ...entry, original, translated: value };
      if (LANGUAGE_SETTING.test(key)) settings.push(pair);
      else if (isText) pairs.push(pair);
    });
  }
  pairs.sort((a, b) => a.start - b.start);

  const byOrder = ({ key }: Pair) => ownGroups.get(key)!.length > 1;
  const good = trusted(pairs, byOrder).filter((pair) =>
    fits(pair.original, pair.translated)
  );
  const pieces: string[] = [];
  let position = 0;
  for (const pair of [...good, ...settings].sort((a, b) => a.start - b.start)) {
    pieces.push(game.text.slice(position, pair.start), pair.translated);
    position = pair.end;
  }
  const text = pieces.join("") + game.text.slice(position);
  const bytes = encodeText(text, target);
  // Letras que não cabem na codificação do jogo virariam outras.
  if (decodeText(bytes)?.text !== text) return untouched;
  return { bytes, done: good.length, total, missing };
}

// ===== O pacote inteiro =====

/** Programas: os de outra versão quebram o jogo, e sem eles a tradução pode não funcionar. */
const CODE = /\.(?:exe|dll|asi)$/i;
/** Roteiros e código que o jogo lê: vale sempre o dele, só com as frases trocadas. */
const SCRIPT =
  /\.(?:lua|js|py|rb|gsc|script|ltx|psc|as|nut|sc|c|h|hs|cs|uc|fx|hlsl|glsl|shader)$/i;
/** Ferramentas de quem traduziu, que o jogo não usa. */
const TOOL = /\.(?:sh|bat|cmd|ps1|vbs)$/i;
/** Quem fez o jogo: não conta para saber quanto dele ficou traduzido. */
const CREDITS = /credits|creditos|cr\u00e9ditos/i;
const FONT = /\.(?:ttf|otf|ttc)$/i;
/** Vídeos e sons: a adaptação é dos textos, e o jogo já tem os dele. */
const MEDIA =
  /\.(?:bik|bk2|usm|wmv|avi|mp4|webm|ogv|mpg|wav|ogg|mp3|wma|ico|cur)$/i;
const FONT_NAME = /font|fnt|glyph/i;
const MAX_TEXT = 24 * 1024 * 1024;
/** Dados de um jogo inteiro, com imagens e sons. */
const GAME_DATA = /(?:^|\/)(?:data|game)\.(?:win|unx|ios)$/i;
const MAX_GAME_DATA = 512 * 1024 * 1024;
const MIN_PHRASES = 20;
/** Com menos que isto em português, o jogo ficaria misturado demais. */
const MIN_COVERAGE = 0.7;

/** Altura, largura e cores de um JPG, no primeiro bloco SOF. Vazio = não é um JPG que dê para ler. */
function jpegFrame(bytes: Buffer): Buffer {
  for (let at = 2; at + 10 <= bytes.length && bytes[at] === 0xff; ) {
    const marker = bytes[at + 1];
    const isFrame =
      marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker);
    if (isFrame) return bytes.subarray(at + 5, at + 10);
    at += 2 + bytes.readUInt16BE(at + 2);
  }
  return Buffer.alloc(0);
}

/** Tamanho e formato da imagem, que o jogo espera encontrar iguais. */
const pictureHeader = (name: string, bytes: Buffer) => {
  if (/\.png$/i.test(name)) return bytes.subarray(16, 26);
  if (/\.dds$/i.test(name)) return bytes.subarray(0, 128);
  if (/\.tga$/i.test(name)) return bytes.subarray(0, 18);
  if (/\.bmp$/i.test(name)) return bytes.subarray(14, 34);
  if (/\.jpe?g$/i.test(name)) return jpegFrame(bytes);
  return null;
};

export interface AdaptedPackage {
  /** Arquivos prontos para ir para o jogo. */
  files: { from: string; name: string }[];
  done: number;
  total: number;
  missing: number;
}

const readAll = async (files: string[], limit = MAX_TEXT) => {
  const stats = await Promise.all(files.map((file) => fs.stat(file)));
  if (stats.some(({ size }) => size > limit)) return null;
  return Promise.all(files.map((file) => fs.readFile(file)));
};

/**
 * Prepara em `destination` os arquivos da tradução adaptados ao jogo instalado. `pairs` são os que existem no
 * jogo e `added` os que a tradução cria. null = há algo que não dá para adaptar com segurança.
 */
export async function adaptPackage(
  pairs: FilePair[],
  added: { name: string; file: string }[],
  destination: string,
  signal?: AbortSignal
): Promise<AdaptedPackage | null> {
  const result: AdaptedPackage = { files: [], done: 0, total: 0, missing: 0 };

  for (const { name, original, translated } of pairs) {
    signal?.throwIfAborted();
    if (MEDIA.test(name) || TOOL.test(name)) continue;
    const contents = await readAll(
      [original, translated],
      GAME_DATA.test(name) ? MAX_GAME_DATA : MAX_TEXT
    );
    if (!contents) return null;
    const [own, other] = contents;
    if (own.equals(other)) continue;
    if (CODE.test(name)) return null;
    if (FONT.test(name)) {
      result.files.push({ from: translated, name });
      continue;
    }
    const picture = pictureHeader(name, own);
    if (picture) {
      if (picture.length && picture.equals(pictureHeader(name, other)!))
        result.files.push({ from: translated, name });
      // Sem a fonte da tradução, os acentos podem sumir.
      else if (FONT_NAME.test(name)) return null;
      continue;
    }

    const adapted = GAME_DATA.test(name)
      ? await adaptGameMaker(own, other, signal)
      : adaptText(own, other, SCRIPT.test(name));
    if (!adapted) return null;
    if (!CREDITS.test(path.basename(name))) {
      result.done += adapted.done;
      result.total += adapted.total;
    }
    result.missing += adapted.missing;
    if (adapted.bytes.equals(own)) continue;
    const from = path.join(destination, name);
    await fs.mkdir(path.dirname(from), { recursive: true });
    await fs.writeFile(from, adapted.bytes);
    result.files.push({ from, name });
  }
  if (result.total < MIN_PHRASES || result.done < result.total * MIN_COVERAGE) {
    return null;
  }

  for (const { name, file } of added) {
    if (MEDIA.test(name) || TOOL.test(name)) continue;
    const [bytes] = (await readAll([file])) ?? [];
    if (!bytes || CODE.test(name) || SCRIPT.test(name)) return null;
    if (!FONT.test(name) && !pictureHeader(name, bytes) && !decodeText(bytes))
      return null;
    result.files.push({ from: file, name });
  }
  return result;
}
