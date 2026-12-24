/**
 * A Medusa — o jogo instalado já está em português? Vale para traduções postas fora da Medusa: por instalador, à
 * mão ou já embutidas no jogo baixado. Só lê. Nenhum jogo é tratado à parte.
 * Testado em scripts/medusa/test-traducoes.mjs.
 */
import fs from "node:fs/promises";
import path from "node:path";
import type { TranslationSign } from "@types";

interface FoundFile {
  /** Caminho a partir da pasta do jogo, com "/". */
  name: string;
  size: number;
  modified: number;
}

const MAX_FILES = 30_000;
/** Cópias de segurança, inclusive as da própria Medusa, e o que não é do jogo. */
const SKIPPED_FOLDERS =
  /^(?:\.medusa-traducao|.*backup.*|_?commonredist|_?redist(?:ributables?)?|directx|node_modules)$/i;

async function filesOf(root: string): Promise<FoundFile[]> {
  const files: FoundFile[] = [];
  const pending = [""];
  while (pending.length && files.length < MAX_FILES) {
    const folder = pending.shift()!;
    const entries = await fs
      .readdir(path.join(root, folder), { withFileTypes: true })
      .catch(() => []);
    const names: string[] = [];
    for (const entry of entries) {
      const name = folder ? `${folder}/${entry.name}` : entry.name;
      if (entry.isFile()) names.push(name);
      else if (entry.isDirectory() && !SKIPPED_FOLDERS.test(entry.name))
        pending.push(name);
    }
    const stats = await Promise.all(
      names.map((name) => fs.stat(path.join(root, name)).catch(() => null))
    );
    stats.forEach((stat, at) => {
      if (stat)
        files.push({
          name: names[at],
          size: stat.size,
          modified: stat.mtimeMs,
        });
    });
  }
  return files;
}

// ===== Rastros de instaladores de tradução =====

const IS_TRANSLATION =
  /tradu[çc](?:[ãa]o|[õo]es)|dublagem|(?<![a-z])pt[-_ ]?br(?![a-z])/i;
/** Registro de desinstalação do Inno Setup: o nome do que foi instalado fica logo no começo. */
const UNINSTALL_LOG = /(?:^|\/)unins\d+\.dat$/i;
const LOG_NAME_AT = 192;
const LOG_NAME_SIZE = 128;
/** Ícone do instalador do Central de Traduções e desinstaladores de tradução. */
const MARKS =
  /(?:^|\/)(?:logo-ct\.ico|desinst[^/]*tradu[^/]*\.exe|central de tradu[^/]*\.url)$/i;

async function installedName(file: string): Promise<string | null> {
  const handle = await fs.open(file, "r");
  try {
    const head = Buffer.alloc(LOG_NAME_AT + LOG_NAME_SIZE);
    await handle.read(head, 0, head.length, 0);
    if (!head.toString("latin1").startsWith("Inno Setup Uninstall Log"))
      return null;
    const field = head.subarray(LOG_NAME_AT);
    const end = field.indexOf(0);
    const bytes = field.subarray(0, end < 0 ? undefined : end);
    const text = bytes.toString("utf8");
    return (text.includes("\uFFFD") ? bytes.toString("latin1") : text)
      .replace(/\p{Cc}/gu, "")
      .trim();
  } finally {
    await handle.close();
  }
}

/** Equipes cujos instaladores guardam o desinstalador em Arquivos de Programas/<equipe>/<jogo>. */
const TEAMS = ["Tribo Gamer", "GameVicio", "Central de Traduções"];
const simplify = (name: string) =>
  name
    .normalize("NFD")
    .replace(/[^\p{L}\p{N}]/gu, "")
    .toLowerCase();

async function teamUninstaller(
  root: string,
  names: string[],
  programFolders: string[]
) {
  const wanted = new Set(names.map(simplify).filter(Boolean));
  const { birthtimeMs: installedAt } = await fs.stat(root);
  for (const base of programFolders)
    for (const team of TEAMS) {
      const home = path.join(base, team);
      const games = await fs.readdir(home).catch(() => []);
      for (const game of games.filter((name) => wanted.has(simplify(name)))) {
        const files = await fs
          .readdir(path.join(home, game))
          .catch(() => [] as string[]);
        const uninstaller = files.find((name) =>
          /^desinst.*\.exe$/i.test(name)
        );
        if (!uninstaller) continue;
        const stat = await fs.stat(path.join(home, game, uninstaller));
        // De uma instalação anterior do jogo: não diz nada sobre esta.
        if (stat.birthtimeMs >= installedAt) return true;
      }
    }
  return false;
}

// ===== Frases em português dentro dos arquivos =====

/**
 * "não" e "você" só existem em português e aparecem em qualquer jogo traduzido. Procurar os bytes delas serve também
 * para formatos que a Medusa não conhece, desde que não estejam compactados.
 */
const ENDINGS = (["latin1", "utf8", "utf16le"] as const).map((encoding) => ({
  width: encoding === "utf16le" ? 2 : 1,
  words: [
    { end: Buffer.from("ão", encoding), start: Buffer.from("n", encoding) },
    { end: Buffer.from("ê", encoding), start: Buffer.from("voc", encoding) },
  ],
}));
const isLetter = (code = 0) =>
  (code >= 65 && code <= 90) || (code >= 97 && code <= 122) || code >= 0xc0;

/** O maior número de "não" e "você" que aparece numa mesma codificação. */
export function countPortuguese(data: Buffer): number {
  const counts = ENDINGS.map(({ width, words }) => {
    let count = 0;
    for (const { end, start } of words) {
      for (
        let at = data.indexOf(end);
        at >= 0;
        at = data.indexOf(end, at + 1)
      ) {
        const first = at - start.length;
        if (first < 0) continue;
        const isWord = start.every(
          (byte, item) =>
            // A primeira letra pode ser maiúscula.
            data[first + item] === byte ||
            (item === 0 && data[first] === byte - 32)
        );
        if (
          isWord &&
          !isLetter(data[first - width]) &&
          !isLetter(data[at + end.length])
        )
          count++;
      }
    }
    return count;
  });
  return Math.max(...counts);
}

const MIN_WORDS = 30;
const PIECE = 4 * 1024 * 1024;
const MAX_READ = 256 * 1024 * 1024;
/** Programas, imagens, sons, avisos de quem distribuiu e licenças em vários idiomas. */
const NOT_TEXT =
  /\.(?:exe|dll|so|pdb|mo|qm|cat|png|jpe?g|bmp|tga|dds|gif|ico|wav|ogg|mp3|wma|fsb|bnk|wem|bik|bk2|usm|wmv|avi|mp4|webm|ogv|ttf|otf|zip|rar|7z|cso|spv)$|(?:^|\/)[^/]*(?:eula|licen[cs]e|licen[cç]a|privacy|unins|leia.?me|read.?me|credit|cr.dito|notas)[^/]*$|(?:^|\/)(?:pt[-_](?:br|pt))\.pak$/i;
/** Onde é mais provável que as frases estejam. */
const LIKELY =
  /lang|locali|text|msg|messag|string|subtit|dialog|script|engl|portug|brazil|(?:^|[/_.-])(?:en|us|pt|br|int)(?:[/_.-]|$)/i;

async function hasPortuguese(root: string, files: FoundFile[]) {
  const candidates = files
    .filter(({ name, size }) => size > 200 && !NOT_TEXT.test(name))
    .map((file) => ({ ...file, isLikely: LIKELY.test(file.name) }))
    .sort((a, b) => +b.isLikely - +a.isLikely || a.size - b.size);
  let left = MAX_READ;
  let found = 0;
  const piece = Buffer.alloc(PIECE);
  for (const { name } of candidates) {
    if (left <= 0) break;
    const handle = await fs.open(path.join(root, name), "r").catch(() => null);
    if (!handle) continue;
    try {
      // Um pedaço por vez, para não travar a Medusa num arquivo grande.
      for (let read = PIECE; read === PIECE && left > 0; ) {
        read = (await handle.read(piece, 0, PIECE)).bytesRead;
        left -= read;
        found += countPortuguese(piece.subarray(0, read));
        if (found >= MIN_WORDS) return true;
      }
    } catch {
      // Arquivo em uso: segue com os outros.
    } finally {
      await handle.close();
    }
  }
  return false;
}

// ===== Conclusão =====

export interface AlreadyQuery {
  root: string;
  /** Nomes do jogo: na biblioteca, na loja e no site. */
  names: string[];
  /** A loja diz que o jogo já vem em português: textos em português não provam uma tradução. */
  hasOfficial: boolean;
  programFolders?: string[];
}

const PROGRAM_FOLDERS = [
  process.env.ProgramFiles,
  process.env["ProgramFiles(x86)"],
].filter((folder): folder is string => !!folder);

async function lookFor(
  { root, names, hasOfficial, programFolders = PROGRAM_FOLDERS }: AlreadyQuery,
  files: FoundFile[]
): Promise<TranslationSign | null> {
  for (const { name } of files.filter((file) =>
    UNINSTALL_LOG.test(file.name)
  )) {
    const installed = await installedName(path.join(root, name)).catch(
      () => null
    );
    if (installed && IS_TRANSLATION.test(installed))
      return { kind: "instalador", name: installed };
  }
  if (
    files.some(({ name }) => MARKS.test(name)) ||
    (await teamUninstaller(root, names, programFolders).catch(() => false))
  )
    return { kind: "instalador", name: null };
  if (hasOfficial) return null;
  if ([path.basename(root), ...names].some((name) => IS_TRANSLATION.test(name)))
    return { kind: "nome", name: null };
  return (await hasPortuguese(root, files))
    ? { kind: "textos", name: null }
    : null;
}

const known = new Map<
  string,
  { stamp: string; sign: TranslationSign | null }
>();

/** null = nenhum sinal de que já esteja em português. Só procura de novo quando algo na pasta muda. */
export async function findTranslationSign(
  query: AlreadyQuery
): Promise<TranslationSign | null> {
  const files = await filesOf(query.root);
  const stamp = JSON.stringify([
    files.length,
    files.reduce((sum, { size }) => sum + size, 0),
    files.reduce((last, { modified }) => Math.max(last, modified), 0),
    query.names,
    query.hasOfficial,
  ]);
  const last = known.get(query.root);
  if (last?.stamp === stamp) return last.sign;
  const sign = await lookFor(query, files);
  known.set(query.root, { stamp, sign });
  return sign;
}
