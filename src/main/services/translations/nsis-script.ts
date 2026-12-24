/** A Medusa — lê o roteiro de um instalador NSIS (o que ele faria), sem executá-lo. */
import { inflateRawSync } from "node:zlib";
import fs from "node:fs";
import { inflateBzip2, inflateLzma } from "./nsis-stream";

export interface NsisEntry {
  code: number;
  args: number[];
}
export interface NsisSection {
  name: number;
  flags: number;
  code: number;
  size: number;
}
export interface NsisScript {
  entries: NsisEntry[];
  sections: NsisSection[];
  /** Endereço das funções de chamada automática (-1 = não existe). */
  onInit: number;
  isUnicode: boolean;
  /** Pedaços de um texto: letras e referências a variáveis. */
  text: (offset: number) => TextPart[];
  /** Programas do jogo citados, com o caminho a partir da pasta escolhida: bin\\jogo.exe. */
  programs: string[];
}
export type TextPart =
  | string
  | { variable: number }
  | { folder: [number, number] }
  | { language: number };

const SIGNATURE = Buffer.from("\xEF\xBE\xAD\xDENullsoftInst", "latin1");
const MAX_HEADER = 64 * 1024 * 1024;

function inflateHeader(data: Buffer, size: number): Buffer {
  const isLzma = (at: number) => data[at] === 0x5d && data[at + 1] === 0;
  const total = size + 4;
  if (isLzma(0)) return inflateLzma(data, total).subarray(4);
  if (data[0] < 2 && isLzma(1))
    return inflateLzma(data.subarray(1), total).subarray(4);
  if (data[3] === 0x80) {
    const own = data.subarray(4);
    if (isLzma(4)) return inflateLzma(own, size);
    if (own[0] < 2 && isLzma(5)) return inflateLzma(own.subarray(1), size);
    return own[0] === 0x31 && own[1] < 14
      ? inflateBzip2(own, size)
      : inflateRawSync(own.subarray(0, data.readUInt32LE(0) & 0x7fffffff));
  }
  if (data[0] === 0x31 && data[1] < 14)
    return inflateBzip2(data, total).subarray(4);
  return inflateRawSync(data, { finishFlush: 2 }).subarray(4, total);
}

/** null = não é um NSIS que a Medusa entenda. */
export function readNsis(file: string): NsisScript | null {
  const handle = fs.openSync(file, "r");
  try {
    const { size } = fs.fstatSync(handle);
    const start = Buffer.alloc(Math.min(size, 8 * 1024 * 1024));
    fs.readSync(handle, start, 0, start.length, 0);
    const at = start.indexOf(SIGNATURE);
    if (at < 4) return null;
    const headerSize = start.readUInt32LE(at + 16);
    if (headerSize > MAX_HEADER) return null;
    const data = Buffer.alloc(
      Math.min(size - at - 24, headerSize + 1024 * 1024)
    );
    fs.readSync(handle, data, 0, data.length, at + 24);
    return parse(inflateHeader(data, headerSize));
  } finally {
    fs.closeSync(handle);
  }
}

const ENTRY_SIZE = 28;

export function parse(header: Buffer): NsisScript {
  const block = (item: number) => ({
    offset: header.readUInt32LE(4 + item * 8),
    count: header.readUInt32LE(8 + item * 8),
  });
  const [, sections, entries, strings, languages] = [0, 1, 2, 3, 4].map(block);
  const pool = header.subarray(strings.offset, languages.offset);
  const isUnicode = pool[0] === 0 && pool[1] === 0;
  const text = textReader(pool, isUnicode);
  const sectionSize = (entries.offset - sections.offset) / sections.count;
  return {
    isUnicode,
    onInit: header.readInt32LE(4 + 8 * 8 + 4 * 4 + 4 * 4),
    entries: Array.from({ length: entries.count }, (_, item) => {
      const at = entries.offset + item * ENTRY_SIZE;
      return {
        code: header.readUInt32LE(at),
        args: [1, 2, 3, 4, 5, 6].map((arg) => header.readInt32LE(at + arg * 4)),
      };
    }),
    sections: Array.from({ length: sections.count }, (_, item) => {
      const at = sections.offset + item * sectionSize;
      return {
        name: header.readInt32LE(at),
        flags: header.readInt32LE(at + 8),
        code: header.readInt32LE(at + 12),
        size: header.readInt32LE(at + 16),
      };
    }),
    text,
    programs: programsIn(pool, isUnicode),
  };
}

const INSTALL_FOLDER = 21;

/** Todo texto que começa na pasta escolhida ($INSTDIR) e termina num .exe. */
function programsIn(pool: Buffer, isUnicode: boolean): string[] {
  const text = pool.toString(isUnicode ? "utf16le" : "latin1");
  const variable = isUnicode ? "\x03[^]" : "[\xfd\x03][^][^]";
  const found = text.matchAll(
    new RegExp(`(${variable})\\\\([^\\0-\\x1f"<>|:*?\\xfc-\\xff]+\\.exe)`, "gi")
  );
  const programs = new Set<string>();
  for (const [, code, name] of found) {
    const [low, high] = isUnicode
      ? [code.charCodeAt(1) & 0xff, code.charCodeAt(1) >> 8]
      : [code.charCodeAt(1), code.charCodeAt(2)];
    if (((low & 0x7f) | ((high & 0x7f) << 7)) === INSTALL_FOLDER)
      programs.add(name);
  }
  return [...programs];
}

function textReader(pool: Buffer, isUnicode: boolean) {
  const width = isUnicode ? 2 : 1;
  const read = (at: number) => (isUnicode ? pool.readUInt16LE(at) : pool[at]);
  return (offset: number): TextPart[] => {
    const parts: TextPart[] = [];
    let plain: number[] = [];
    const flush = () => {
      if (plain.length)
        parts.push(
          isUnicode
            ? String.fromCharCode(...plain)
            : new TextDecoder("windows-1252").decode(Uint8Array.from(plain))
        );
      plain = [];
    };
    for (let at = offset * width; at + width <= pool.length; at += width) {
      const code = read(at);
      if (!code) break;
      // NSIS 2 usa 252 a 255; o NSIS 3, 4 a 1.
      const kind =
        !isUnicode && code >= 252 ? 256 - code : code <= 4 ? code : 0;
      if (!kind) {
        plain.push(code);
        continue;
      }
      at += width;
      if (kind === 4) {
        plain.push(read(at));
        continue;
      }
      flush();
      const [low, high] = isUnicode
        ? [pool[at], pool[at + 1]]
        : [pool[at], pool[++at]];
      if (kind === 2) parts.push({ folder: [low, high] });
      else {
        const value = (low & 0x7f) | ((high & 0x7f) << 7);
        parts.push(kind === 3 ? { variable: value } : { language: value });
      }
    }
    flush();
    return parts;
  };
}
