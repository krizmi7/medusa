/**
 * A Medusa — os arquivos da tradução são da mesma versão do jogo instalado?
 *
 * Uma tradução costuma trocar arquivos inteiros por outros tirados de uma versão do jogo. Se essa versão for
 * outra, o jogo dá erro. Aqui, cada par (arquivo do jogo × arquivo da tradução) é comparado pelo que o próprio
 * formato guarda: motor, compilação e quantidade de partes. Nada disso muda quando só o texto é traduzido.
 * Sem lista de jogos, sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import { executableVersions } from "./game-facts";

/** null = o formato não diz nada sobre a versão. */
export type Comparison = "mesma" | "outra" | null;

type Reader = (position: number, length: number) => Buffer;

function withFile<T>(
  file: string,
  work: (read: Reader, size: number) => T
): T | null {
  let handle: number | null = null;
  try {
    handle = fs.openSync(file, "r");
    const { size } = fs.fstatSync(handle);
    const read: Reader = (position, length) => {
      const data = Buffer.alloc(Math.max(0, Math.min(length, size - position)));
      fs.readSync(handle!, data, 0, data.length, position);
      return data;
    };
    return work(read, size);
  } catch {
    return null;
  } finally {
    if (handle !== null) fs.closeSync(handle);
  }
}

// ===== GameMaker (data.win) =====

interface GameMakerData {
  format: number;
  game: number;
  /** Quando o estúdio gerou estes dados, em milissegundos. */
  builtAt: number;
  /** Quantos roteiros, objetos e salas o jogo tem. */
  parts: string;
}

const GAMEMAKER_PARTS = ["SCPT", "OBJT", "ROOM"];

const readGameMaker = (file: string) =>
  withFile(file, (read, size): GameMakerData | null => {
    if (read(0, 4).toString("latin1") !== "FORM") return null;
    let header: Buffer | null = null;
    const parts: string[] = [];
    for (let at = 8; at + 12 <= size; ) {
      const block = read(at, 12);
      const name = block.toString("latin1", 0, 4);
      if (name === "GEN8") header = read(at + 8, 100);
      if (GAMEMAKER_PARTS.includes(name))
        parts.push(`${name}:${block.readUInt32LE(8)}`);
      at += 8 + block.readUInt32LE(4);
    }
    if (!header || header.length < 100) return null;
    return {
      format: header[1],
      game: header.readUInt32LE(20),
      builtAt: Number(header.readBigUInt64LE(92)) * 1000,
      parts: parts.join(),
    };
  });

// ===== Unity =====

/** "2019.4.12f1": todo arquivo de dados do Unity começa com a versão do motor que o gerou. */
const readUnity = (file: string) =>
  withFile(file, (read) => {
    const match = /(?:^|\0)(\d{1,4}\.\d+\.\d+[abfp]\d+)/.exec(
      read(0, 256).toString("latin1")
    );
    return match?.[1] ?? null;
  });

// ===== Programas (.exe e .dll) =====

interface Program {
  machine: number;
  builtAt: number | null;
  /** Quantidade de classes e de métodos, nos programas .NET (Unity guarda o jogo num deles). */
  types: number | null;
  methods: number | null;
}

const EARLIEST = Date.UTC(1996, 0, 1);
const DEBUG_DIRECTORY = 6;
const DOTNET_DIRECTORY = 14;
const REPRODUCIBLE = 16;

const readProgram = (file: string) =>
  withFile(file, (read): Program | null => {
    if (read(0, 2).toString("latin1") !== "MZ") return null;
    const start = read(0x3c, 4).readUInt32LE(0);
    const header = read(start, 24);
    if (header.toString("latin1", 0, 2) !== "PE") return null;

    const optionalSize = header.readUInt16LE(20);
    const optional = read(start + 24, optionalSize);
    const directories = optional.readUInt16LE(0) === 0x20b ? 112 : 96;
    const sectionCount = header.readUInt16LE(6);
    const sections = read(start + 24 + optionalSize, sectionCount * 40);
    const toOffset = (address: number) => {
      for (let i = 0; i < sectionCount; i++) {
        const virtual = sections.readUInt32LE(i * 40 + 12);
        const length = sections.readUInt32LE(i * 40 + 16);
        if (address >= virtual && address < virtual + length) {
          return address - virtual + sections.readUInt32LE(i * 40 + 20);
        }
      }
      return -1;
    };
    const directory = (index: number) => {
      const at = directories + index * 8;
      if (at + 8 > optional.length) return null;
      const offset = toOffset(optional.readUInt32LE(at));
      return offset < 0
        ? null
        : { offset, size: optional.readUInt32LE(at + 4) };
    };

    // Em compilações "reproduzíveis", o campo da data guarda um número qualquer.
    const debug = directory(DEBUG_DIRECTORY);
    const entries = debug
      ? read(debug.offset, Math.min(debug.size, 28 * 16))
      : Buffer.alloc(0);
    let reproducible = false;
    for (let at = 0; at + 28 <= entries.length; at += 28) {
      reproducible ||= entries.readUInt32LE(at + 12) === REPRODUCIBLE;
    }
    const date = header.readUInt32LE(8) * 1000;

    const dotnet = directory(DOTNET_DIRECTORY);
    const counts = dotnet ? readDotnet(read, dotnet.offset, toOffset) : null;
    return {
      machine: header.readUInt16LE(4),
      builtAt:
        !reproducible && !dotnet && date > EARLIEST && date < Date.now()
          ? date
          : null,
      types: counts?.[0] ?? null,
      methods: counts?.[1] ?? null,
    };
  });

const TYPE_TABLE = 2;
const METHOD_TABLE = 6;

/** Quantas classes e métodos a tabela de metadados declara. */
function readDotnet(
  read: Reader,
  at: number,
  toOffset: (address: number) => number
) {
  const metadata = toOffset(read(at + 8, 4).readUInt32LE(0));
  if (metadata < 0) return null;
  const head = read(metadata, 1024);
  let position = 16 + head.readUInt32LE(12);
  const streams = head.readUInt16LE(position + 2);
  position += 4;
  for (let i = 0; i < streams; i++) {
    const offset = head.readUInt32LE(position);
    const end = head.indexOf(0, position + 8);
    const name = head.toString("latin1", position + 8, end);
    position = position + 8 + Math.ceil((end - position - 8 + 1) / 4) * 4;
    if (name !== "#~") continue;

    const tables = read(metadata + offset, 24 + 64 * 4);
    const present = tables.readBigUInt64LE(8);
    const rows = [0, 0];
    let row = 24;
    for (let table = 0; table < 64; table++) {
      if (!((present >> BigInt(table)) & 1n)) continue;
      if (table === TYPE_TABLE) rows[0] = tables.readUInt32LE(row);
      if (table === METHOD_TABLE) rows[1] = tables.readUInt32LE(row);
      row += 4;
    }
    return rows;
  }
  return null;
}

/** Quem traduz às vezes acrescenta uma função ou outra; mais que isso é outra versão. */
const isClose = (a: number, b: number) =>
  Math.abs(a - b) <= Math.max(6, Math.max(a, b) * 0.01);

function comparePrograms(original: string, translated: string): Comparison {
  const [a, b] = [readProgram(original), readProgram(translated)];
  if (!a || !b) return null;
  if (a.machine !== b.machine) return "outra";
  if (
    a.types !== null &&
    a.methods !== null &&
    b.types !== null &&
    b.methods !== null
  ) {
    return isClose(a.types, b.types) && isClose(a.methods, b.methods)
      ? "mesma"
      : "outra";
  }
  const [versionA, versionB] = [
    executableVersions(original)[0],
    executableVersions(translated)[0],
  ];
  if (versionA && versionB && versionA !== versionB) return "outra";
  if (versionA && versionB && /\.exe$/i.test(original)) return "mesma";
  return a.builtAt && a.builtAt === b.builtAt ? "mesma" : null;
}

/** Compara um arquivo do jogo com o que a tradução põe no lugar dele. */
export function compareFiles(original: string, translated: string): Comparison {
  if (/\.(?:exe|dll)$/i.test(original))
    return comparePrograms(original, translated);

  const [gameA, gameB] = [readGameMaker(original), readGameMaker(translated)];
  if (gameA && gameB) {
    if (gameA.format !== gameB.format || gameA.game !== gameB.game)
      return "outra";
    if (gameA.parts === gameB.parts) return "mesma";
    return gameA.builtAt === gameB.builtAt ? null : "outra";
  }
  const [unityA, unityB] = [readUnity(original), readUnity(translated)];
  // O mesmo motor não prova que é a mesma versão do jogo; motor diferente prova que não é.
  if (unityA && unityB && unityA !== unityB) return "outra";
  return null;
}

export interface FilePair {
  name: string;
  original: string;
  translated: string;
}

/** O primeiro arquivo que prova que a tradução é de outra versão do jogo, se houver. */
export const findMismatch = (pairs: FilePair[]) =>
  pairs.find(
    ({ original, translated }) => compareFiles(original, translated) === "outra"
  ) ?? null;

/** Quando a versão instalada foi gerada pelo estúdio, pelo que o próprio jogo declara. */
export function builtAt(executable: string): number | null {
  const data = readGameMaker(
    path.join(path.dirname(executable), "data.win")
  )?.builtAt;
  return data && data > EARLIEST && data < Date.now()
    ? data
    : (readProgram(executable)?.builtAt ?? null);
}
