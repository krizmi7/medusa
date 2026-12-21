/**
 * Medusa — horas de jogo gravadas pelo próprio jogo no save, para não depender só do relógio do launcher.
 * Lê sem alterar nada; motores sem um formato conhecido devolvem null (sem inventar horas).
 *
 *  - RPG Maker XP (.rxdata) e VX (.rvdata): contador de quadros logo depois dos personagens (XP: 40/s; VX: 60/s).
 *  - RPG Maker VX Ace (.rvdata2): $game_system.frames_on_save (60/s).
 *  - RPG Maker MV (.rpgsave, LZString em base64) e MZ (.rmmzsave, zlib): system._framesOnSave (60/s);
 *    também o arquivo global (global.rpgsave / global.rmmzsave), separado dos saves, com "hh:mm:ss" por slot.
 * Testado em scripts/medusa/test-tempo.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { readMarshalSequence, symbolKey, type RubyObject } from "./achievements/ruby-marshal";

const KEYS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";

/** LZString.decompressFromBase64 (o formato dos saves do RPG Maker MV). */
export function lzDecompressBase64(input: string): string | null {
  const text = input.replace(/\s+/g, "");
  if (!text) return "";
  const value = (i: number) => KEYS.indexOf(text.charAt(i));
  const length = text.length;
  const reset = 32;
  const dictionary: string[] = [];
  let enlargeIn = 4, dictSize = 4, numBits = 3, entry = "", w: string, c: string | number;
  const result: string[] = [];
  const data = { val: value(0), position: reset, index: 1 };
  const bits = (count: number) => {
    let out = 0, power = 1;
    const max = Math.pow(2, count);
    while (power !== max) {
      const resb = data.val & data.position;
      data.position >>= 1;
      if (data.position === 0) {
        data.position = reset;
        data.val = value(data.index++);
      }
      out |= (resb > 0 ? 1 : 0) * power;
      power <<= 1;
    }
    return out;
  };
  for (let i = 0; i < 3; i++) dictionary[i] = String(i);
  switch (bits(2)) {
    case 0: c = String.fromCharCode(bits(8)); break;
    case 1: c = String.fromCharCode(bits(16)); break;
    case 2: return "";
    default: return null;
  }
  dictionary[3] = c;
  w = c;
  result.push(c);
  for (;;) {
    if (data.index > length) return null;
    c = bits(numBits);
    switch (c) {
      case 0:
        dictionary[dictSize++] = String.fromCharCode(bits(8));
        c = dictSize - 1;
        enlargeIn--;
        break;
      case 1:
        dictionary[dictSize++] = String.fromCharCode(bits(16));
        c = dictSize - 1;
        enlargeIn--;
        break;
      case 2:
        return result.join("");
    }
    if (enlargeIn === 0) {
      enlargeIn = Math.pow(2, numBits);
      numBits++;
    }
    if (dictionary[c as number]) entry = dictionary[c as number];
    else if (c === dictSize) entry = w + w.charAt(0);
    else return null;
    result.push(entry);
    dictionary[dictSize++] = w + entry.charAt(0);
    enlargeIn--;
    w = entry;
    if (enlargeIn === 0) {
      enlargeIn = Math.pow(2, numBits);
      numBits++;
    }
  }
}

const hms = (text: unknown) => {
  const match = typeof text === "string" ? /^(\d+):(\d{1,2}):(\d{1,2})$/.exec(text.trim()) : null;
  return match ? (Number(match[1]) * 3600 + Number(match[2]) * 60 + Number(match[3])) * 1000 : 0;
};
const frames = (count: unknown, perSecond: number) =>
  typeof count === "number" && Number.isFinite(count) && count > 0 ? Math.round((count / perSecond) * 1000) : 0;

/** Horas (ms) gravadas num arquivo de save, ou null quando o formato não é conhecido. */
export function playtimeInSave(name: string, data: Buffer): number | null {
  const lower = name.toLowerCase();
  try {
    if (lower.endsWith(".rvdata2")) {
      const [, contents] = readMarshalSequence(data, 2);
      const system = symbolKey(contents, "system") as RubyObject | undefined;
      return frames(system?.frames_on_save, 60);
    }
    if (lower.endsWith(".rvdata") || lower.endsWith(".rxdata")) {
      const [, count] = readMarshalSequence(data, 2);
      return frames(count, lower.endsWith(".rxdata") ? 40 : 60);
    }
    if (lower.endsWith(".rpgsave") || lower.endsWith(".rmmzsave")) {
      const json = lower.endsWith(".rmmzsave") ? zlib.inflateSync(data).toString("utf8") : lzDecompressBase64(data.toString("latin1"));
      if (!json) return null;
      const parsed = JSON.parse(json);
      // Arquivo global: lista de slots com "playtime" em hh:mm:ss.
      if (Array.isArray(parsed)) return Math.max(0, ...parsed.map((slot) => hms(slot?.playtime)));
      return frames(parsed?.system?._framesOnSave, 60);
    }
  } catch {
    return null;
  }
  return null;
}

const SAVE_FILE = /\.(rvdata2|rvdata|rxdata|rpgsave|rmmzsave)$/i;
const list = (dir: string) => {
  try {
    return fs.readdirSync(dir);
  } catch {
    return [];
  }
};

/** Saves conhecidos na instalação: pasta do .exe e as pastas de save do RPG Maker. */
export function installSaveFiles(executablePath: string | null | undefined): string[] {
  if (!executablePath || !path.isAbsolute(executablePath)) return [];
  const dir = path.dirname(executablePath);
  const files: string[] = [];
  for (const folder of [dir, path.join(dir, "save"), path.join(dir, "Save"), path.join(dir, "www", "save")]) {
    for (const entry of list(folder)) if (SAVE_FILE.test(entry)) files.push(path.join(folder, entry));
  }
  return [...new Set(files.map((file) => path.normalize(file)))];
}

/** Maior tempo de jogo entre os saves (cada slot é uma partida: o piso é o maior, não a soma). */
export function playtimeFromSaves(files: string[]): number {
  let best = 0;
  for (const file of files) {
    if (!SAVE_FILE.test(file)) continue;
    try {
      const stat = fs.statSync(file);
      if (!stat.isFile() || stat.size > 64 * 1024 * 1024) continue;
      best = Math.max(best, playtimeInSave(file, fs.readFileSync(file)) ?? 0);
    } catch { /* arquivo em uso ou apagado */ }
  }
  return best;
}
