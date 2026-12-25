/**
 * Medusa — o que há dentro de uma steam_api(64).dll, lido do próprio arquivo.
 *
 * Só lê. Diz se é a original da Valve (pela assinatura digital), se é de 32 ou 64 bits e que versões das funções da
 * Steam ela oferece. Uma pasta com o nome de um emulador não prova que a DLL dele está no jogo; a DLL prova.
 * Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import { msg } from "@shared/l";

export type Bits = 32 | 64;

export interface SteamDll {
  file: string;
  bits: Bits | null;
  /** Assinada pela Valve: a original, que só fala com a Steam. */
  isValve: boolean;
  /** Goldberg ou GSE. */
  isGoldberg: boolean;
}

/** Onde começa o cabeçalho do programa; null = não é um programa do Windows. */
function headerOf(data: Buffer) {
  if (data.length < 0x40 || data.readUInt16LE(0) !== 0x5a4d) return null;
  const at = data.readUInt32LE(0x3c);
  return at + 0xb8 <= data.length && data.readUInt32LE(at) === 0x4550
    ? at
    : null;
}

export function bitsOf(data: Buffer): Bits | null {
  const at = headerOf(data);
  if (at === null) return null;
  const machine = data.readUInt16LE(at + 4);
  return machine === 0x14c ? 32 : machine === 0x8664 ? 64 : null;
}

/** Só o começo do arquivo: o programa de um jogo pode ter centenas de MB. */
export function bitsOfFile(file: string): Bits | null {
  let handle: number | null = null;
  try {
    handle = fs.openSync(file, "r");
    const start = Buffer.alloc(4096);
    return bitsOf(
      start.subarray(0, fs.readSync(handle, start, 0, start.length, 0))
    );
  } catch {
    return null;
  } finally {
    if (handle !== null) fs.closeSync(handle);
  }
}

/** A assinatura digital fica no fim do arquivo, num lugar que o cabeçalho aponta. */
export function isSignedByValve(data: Buffer) {
  const at = headerOf(data);
  const bits = bitsOf(data);
  if (at === null || !bits) return false;
  const entry = at + 24 + (bits === 64 ? 112 : 96) + 4 * 8;
  if (entry + 8 > data.length) return false;
  const start = data.readUInt32LE(entry);
  const size = data.readUInt32LE(entry + 4);
  return size > 0 && data.subarray(start, start + size).includes("Valve");
}

const VERSION =
  /(?:Steam[A-Z][A-Za-z]+\d{3}|STEAM[A-Z]+_INTERFACE(?:_VERSION)?_?V?\d{3})(?=\0)/g;

/**
 * Versões das funções de uma DLL antiga da Valve. O Goldberg precisa delas no steam_interfaces.txt para se comportar
 * como a que saiu. As mais novas (com SteamInternal_CreateInterface) recebem a versão do próprio jogo: nada a anotar.
 */
export function oldInterfacesOf(data: Buffer): string[] {
  if (!isSignedByValve(data) || data.includes("SteamInternal_CreateInterface"))
    return [];
  return [...new Set(data.toString("latin1").match(VERSION) ?? [])].sort();
}

/** A original guardada com outro nome ao lado da nova (steam_api_original.dll, steam_api.dll.bak...). */
export function oldInterfacesIn(folder: string): string[] {
  try {
    for (const name of fs.readdirSync(folder)) {
      if (!/steam_api/i.test(name)) continue;
      const file = path.join(folder, name);
      const stat = fs.statSync(file);
      if (!stat.isFile() || stat.size > 8 * 1024 * 1024) continue;
      const found = oldInterfacesOf(fs.readFileSync(file));
      if (found.length) return found;
    }
  } catch {
    /* pasta sem leitura: nada a anotar */
  }
  return [];
}

const nameFor = (bits: Bits) =>
  bits === 64 ? "steam_api64.dll" : "steam_api.dll";
const bitsFor = (file: string): Bits => (/64\.dll$/i.test(file) ? 64 : 32);

export interface DllNeed {
  why: "missing" | "wrong-bits";
  folder: string;
  name: string;
  bits: Bits;
}

/**
 * A DLL do Goldberg que falta para as conquistas passarem por ela. `programs`: de quantos bits são os programas da
 * pasta do jogo (o escolhido primeiro).
 */
export function neededDll(dlls: SteamDll[], programs: Bits[]): DllNeed | null {
  const need = (why: DllNeed["why"], { file }: SteamDll): DllNeed => {
    const bits = bitsFor(file);
    return { why, folder: path.dirname(file), name: nameFor(bits), bits };
  };
  // A de 64 bits com o nome da de 32 (ou o contrário) nem é carregada pelo jogo.
  const swapped = dlls.find(
    (dll) => dll.isGoldberg && dll.bits && dll.bits !== bitsFor(dll.file)
  );
  if (swapped) return need("wrong-bits", swapped);

  const originals = dlls.filter((dll) => dll.isValve);
  if (!originals.length) return null;
  const mine = programs[0];
  const ready = dlls.filter((dll) => dll.isGoldberg);
  if (ready.length) {
    // Já tem uma: só falta outra se todos os programas do jogo são dos outros bits.
    const isUsed =
      !mine || ready.some(({ file }) => programs.includes(bitsFor(file)));
    const other = originals.find(({ file }) => bitsFor(file) === mine);
    return !isUsed && other ? need("missing", other) : null;
  }
  return need(
    "missing",
    originals.find(({ file }) => bitsFor(file) === mine) ?? originals[0]
  );
}

export interface NeedText {
  title: string;
  detail: string;
  steps: string[];
}

/** O aviso, com a DLL certa, a pasta certa e o que fazer. `cited`: conquistas achadas no programa. */
export function explainNeed(
  need: DllNeed,
  cited: { cited: number; total: number } | null
): NeedText {
  const { name, bits, folder } = need;
  const original = name.replace(".dll", "_original.dll");
  const open = msg(
    "Abra o jogo pela Medusa. Ela prepara a lista de conquistas sozinha."
  );
  if (need.why === "wrong-bits") {
    return {
      title: "DLL do Goldberg errada",
      detail: `A ${name} que está no jogo é de ${bits === 64 ? 32 : 64} bits, e com esse nome ela precisa ser de ${bits} bits.`,
      steps: [
        `Troque pela ${name} do Goldberg de ${bits} bits, nesta pasta: ${folder}`,
        open,
      ],
    };
  }
  return {
    title: `Necessário: ${name} do Goldberg`,
    detail: cited
      ? `Este jogo tem suporte a conquistas: a Medusa achou ${cited.cited} das ${cited.total} no programa. Mas ele só as entrega à Steam, e esta versão roda sem ela. Com a DLL do Goldberg, elas ficam gravadas no PC e a Medusa registra.`
      : `O Goldberg está neste jogo, mas o programa é de ${bits} bits e usa a ${name}, que ainda é a original da Steam.`,
    steps: [
      `Renomeie a ${name} para ${original}, nesta pasta: ${folder}`,
      `Coloque no lugar a ${name} do Goldberg, de ${bits} bits.`,
      open,
    ],
  };
}

/** Liga, no configs.main.ini do GSE, os contadores que não estão na lista dele. O que a pessoa escolheu fica. */
export function allowUnknownStats(ini: string) {
  if (/^[ \t]*allow_unknown_stats[ \t]*=/m.test(ini)) return ini;
  const line = "allow_unknown_stats=1";
  const section = /^[ \t]*\[main::stats\][ \t]*$/m;
  if (section.test(ini))
    return ini.replace(section, (head) => `${head}\n${line}`);
  return `${ini}${ini && !ini.endsWith("\n") ? "\n" : ""}[main::stats]\n${line}\n`;
}
