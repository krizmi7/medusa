/** A Medusa — loja e versão de um jogo instalado, lidas da pasta dele (sem alterar nada). */
import fs from "node:fs";
import path from "node:path";
import type { Store } from "./matching";

/** Pastas que guardam vários jogos ou o sistema: nunca são "a pasta do jogo". */
const SHARED_FOLDERS =
  /^(?:program files(?: \(x86\))?|users|windows|system32|appdata|programdata|steamapps|common|desktop|documents|downloads|games|jogos|área de trabalho|documentos)$/i;
export const isShared = (folder: string) =>
  path.dirname(folder) === folder || SHARED_FOLDERS.test(path.basename(folder));

/** Pastas que só guardam o executável; o jogo começa acima delas. */
const EXECUTABLE_FOLDERS =
  /^(?:bin|binaries|system|release|retail|shipping|exe|(?:bin_?)?(?:x64|x86|win32|win64|32|64)(?:_?(?:master|release|retail|shipping))?|wingdk)$/i;

export function climbToRoot(start: string): string | null {
  let folder = start;
  while (
    EXECUTABLE_FOLDERS.test(path.basename(folder)) &&
    !isShared(path.dirname(folder))
  ) {
    folder = path.dirname(folder);
  }
  // Unreal: <jogo>/<Projeto>/Binaries/Win64, com a pasta Engine ao lado do projeto.
  const parent = path.dirname(folder);
  if (
    folder !== start &&
    !isShared(parent) &&
    fs.existsSync(path.join(parent, "Engine"))
  ) {
    folder = parent;
  }
  return isShared(folder) ? null : folder;
}

const list = (folder: string) => {
  try {
    return fs.readdirSync(folder).map((name) => name.toLowerCase());
  } catch {
    return [];
  }
};

export function detectStore(root: string, executable: string): Store | null {
  const names = new Set([...list(root), ...list(path.dirname(executable))]);
  const has = (pattern: RegExp) =>
    [...names].some((name) => pattern.test(name));
  if (has(/^goggame-\d+\.(?:info|hashdb|ico|dll)$|^galaxy(?:64)?\.dll$/))
    return "GOG";
  if (has(/^\.egstore$|^eossdk-win\d+-shipping\.dll$/) && !has(/^steam_api/))
    return "Epic Games";
  if (has(/^microsoftgame\.config$|^appxmanifest\.xml$/)) return "Microsoft";
  if (has(/^(?:uplay_r\d*_loader(?:64)?|upc_r2_loader(?:64)?)\.dll$/))
    return "Ubisoft";
  if (
    /[\\/]steamapps[\\/]common[\\/]/i.test(executable) ||
    has(
      /^(?:steam_api(?:64)?|steamclient(?:64)?)\.dll$|^steam_appid\.txt$|^(?:steam_emu|smartsteamemu)\.ini$|^steam_settings$|_install\.vdf$/
    )
  ) {
    return "Steam";
  }
  return null;
}

/** Versão numérica gravada no .exe (VS_FIXEDFILEINFO): a do arquivo e a do produto. */
export function executableVersions(executable: string): string[] {
  const SIGNATURE = Buffer.from([
    0xbd, 0x04, 0xef, 0xfe, 0x00, 0x00, 0x01, 0x00,
  ]);
  const TAIL = 32 * 1024 * 1024;
  let handle: number | null = null;
  try {
    handle = fs.openSync(executable, "r");
    const { size } = fs.fstatSync(handle);
    const data = Buffer.alloc(Math.min(size, TAIL));
    fs.readSync(handle, data, 0, data.length, size - data.length);
    const at = data.lastIndexOf(SIGNATURE);
    if (at < 0 || at + 24 > data.length) return [];
    const read = (offset: number) => {
      const [high, low] = [
        data.readUInt32LE(at + offset),
        data.readUInt32LE(at + offset + 4),
      ];
      return [high >>> 16, high & 0xffff, low >>> 16, low & 0xffff]
        .join(".")
        .replace(/(?:\.0)+$/, "");
    };
    return [...new Set([read(8), read(16)])].filter((version) =>
      version.includes(".")
    );
  } catch {
    return [];
  } finally {
    if (handle !== null) fs.closeSync(handle);
  }
}

/** "Jogo v1.2.3 [grupo]" → 1.2.3 */
export const versionsInName = (name: string) =>
  [...name.matchAll(/(?:^|[\s._([-])v\.?\s?(\d+(?:\.\d+)+)/gi)].map(
    (match) => match[1]
  );
