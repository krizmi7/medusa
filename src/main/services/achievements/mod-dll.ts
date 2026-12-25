/**
 * Medusa — a DLL do Goldberg que a pessoa guardou (Configurações → Compatibilidade → Conquistas → DLL mod).
 *
 * A Medusa não baixa nem traz DLL nenhuma: usa a que está guardada, só no jogo que precisa dela, com o jogo fechado, e
 * deixa a original ao lado com outro nome. Se algo falha no meio, a original volta para o lugar.
 * Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import { app } from "electron";
import { msg } from "@shared/l";
import { readDll } from "./game-identity";
import { nameFor, type Bits, type DllNeed } from "./steam-dll";

export interface StoredDll {
  bits: Bits;
  name: string;
  isStored: boolean;
}

interface Applied {
  folder: string;
  name: string;
  /** Nome da original, na mesma pasta; null = não está mais trocada. */
  backup: string | null;
  /** A pessoa pediu a original de volta: não troca de novo sozinha. */
  isOff?: boolean;
  problem?: string;
}

const root = () => path.join(app.getPath("userData"), "libre", "dll-mod");
const recordsFile = () => path.join(root(), "jogos.json");
const storedFile = (bits: Bits) => path.join(root(), nameFor(bits));

function readRecords(): Record<string, Applied> {
  try {
    return JSON.parse(fs.readFileSync(recordsFile(), "utf8")) as Record<
      string,
      Applied
    >;
  } catch {
    return {};
  }
}

function writeRecord(game: string, record: Applied) {
  fs.mkdirSync(root(), { recursive: true });
  const file = recordsFile();
  fs.writeFileSync(
    `${file}.novo`,
    JSON.stringify({ ...readRecords(), [game]: record }, null, 2)
  );
  fs.renameSync(`${file}.novo`, file);
}

export const recordOf = (game: string): Applied | null =>
  readRecords()[game] ?? null;

export const storedDlls = (): StoredDll[] =>
  ([32, 64] as const).map((bits) => ({
    bits,
    name: nameFor(bits),
    isStored: fs.existsSync(storedFile(bits)),
  }));

/** Guarda a DLL no lugar certo pelo que há dentro dela, seja qual for o nome do arquivo escolhido. */
export function storeDll(file: string): StoredDll[] {
  const { emulators, bits } = readDll(file);
  if (!emulators.includes("Goldberg / GSE") || !bits)
    throw Error("Este arquivo não é a steam_api do Goldberg.");
  fs.mkdirSync(root(), { recursive: true });
  replaceWith(file, storedFile(bits));
  return storedDlls();
}

export function removeDll(bits: Bits): StoredDll[] {
  fs.rmSync(storedFile(bits), { force: true });
  return storedDlls();
}

/** Copia para o lado e só então troca o nome: nunca fica um arquivo pela metade no lugar. */
function replaceWith(source: string, target: string) {
  const draft = `${target}.medusa`;
  try {
    fs.copyFileSync(source, draft);
    if (!fs.readFileSync(draft).equals(fs.readFileSync(source)))
      throw Error("A cópia da DLL ficou diferente.");
    fs.renameSync(draft, target);
  } finally {
    fs.rmSync(draft, { force: true });
  }
}

function freeName(folder: string, name: string) {
  const base = name.replace(/\.dll$/i, "_original");
  for (let count = 1; ; count++) {
    const option = `${base}${count > 1 ? `_${count}` : ""}.dll`;
    if (!fs.existsSync(path.join(folder, option))) return option;
  }
}

/** Coloca a DLL guardada no jogo. Só com o jogo fechado. Devolve se trocou. */
export function applyDll(game: string, need: DllNeed): boolean {
  const { folder, name, bits } = need;
  if (recordOf(game)?.isOff || !fs.existsSync(storedFile(bits))) return false;
  const target = path.join(folder, name);
  const backup = freeName(folder, name);
  let isMoved = false;
  try {
    fs.renameSync(target, path.join(folder, backup));
    isMoved = true;
    replaceWith(storedFile(bits), target);
    writeRecord(game, { folder, name, backup });
    return true;
  } catch (error) {
    if (isMoved) fs.renameSync(path.join(folder, backup), target);
    const reason =
      error instanceof Error ? error.message.split("\n")[0] : String(error);
    writeRecord(game, {
      folder,
      name,
      backup: null,
      problem: `A Medusa não conseguiu colocar a DLL do Goldberg: ${reason}`,
    });
    return false;
  }
}

/** Devolve a original. `isOff`: a pessoa pediu, então a Medusa não troca de novo sozinha. */
export function restoreOriginal(
  game: string,
  isOff: boolean,
  problem?: string
): boolean {
  const record = recordOf(game);
  if (!record?.backup) return false;
  const { folder, name, backup } = record;
  const original = path.join(folder, backup);
  if (!fs.existsSync(original))
    throw Error("A DLL original não está mais na pasta do jogo.");
  // Trocar o nome por cima substitui a do Goldberg, que continua guardada na Medusa.
  fs.renameSync(original, path.join(folder, name));
  writeRecord(game, { folder, name, backup: null, isOff, problem });
  return true;
}

export function useGoldbergAgain(game: string) {
  const record = recordOf(game);
  if (record)
    writeRecord(game, { ...record, isOff: false, problem: undefined });
}

/** A DLL sumiu depois da troca (o antivírus pode apagar): sem nenhuma, o jogo não abre. Volta a original. */
export function healMissingDll(game: string): boolean {
  const record = recordOf(game);
  if (!record?.backup || fs.existsSync(path.join(record.folder, record.name)))
    return false;
  if (!fs.existsSync(path.join(record.folder, record.backup))) return false;
  return restoreOriginal(
    game,
    true,
    msg(
      "A DLL do Goldberg sumiu da pasta do jogo (o antivírus pode ter apagado), então a Medusa devolveu a original."
    )
  );
}

/** Um programa aberto está com a DLL carregada. */
export function isBusy(file: string) {
  try {
    fs.closeSync(fs.openSync(file, "r+"));
    return false;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === "EBUSY";
  }
}
