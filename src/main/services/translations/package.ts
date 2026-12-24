/**
 * A Medusa — o que vem dentro de um pacote de tradução, visto SEM executar nada.
 *
 * Quase todos trazem um instalador. Os da Nullsoft (NSIS) deixam ler a lista de arquivos do jogo que eles
 * trocam: comparando com a pasta, a Medusa sabe se a tradução é desta versão e, quando é só troca de
 * arquivos, aplica sozinha. Os do Inno Setup são vistos em inno.ts; os outros são abertos para a pessoa.
 * Sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import { execFile } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export interface ArchiveEntry {
  /** Caminho com "/" entre as pastas. */
  path: string;
  size: number;
  folder: boolean;
  /** Só nos instaladores NSIS: a posição do arquivo dentro do pacote, que é como o roteiro o chama. */
  offset?: number;
}

const MAX_OUTPUT = 64 * 1024 * 1024;
const runSevenZip = (binary: string, args: string[], signal?: AbortSignal) =>
  new Promise<string>((resolve, reject) => {
    execFile(
      binary,
      args,
      { maxBuffer: MAX_OUTPUT, windowsHide: true, signal },
      (error, stdout, stderr) => {
        if (error)
          reject(
            new Error(
              `7-Zip: ${(stderr || error.message).trim().slice(0, 300)}`
            )
          );
        else resolve(stdout);
      }
    );
  });

export async function listArchive(
  binary: string,
  file: string,
  password?: string
) {
  const output = await runSevenZip(binary, [
    "l",
    "-slt",
    "-ba",
    "-sccUTF-8",
    `-p${password ?? ""}`,
    file,
  ]);
  const entries: ArchiveEntry[] = [];
  for (const block of output.split(/\r?\n\r?\n/)) {
    const value = (name: string) =>
      new RegExp(`^${name} = (.*)$`, "m").exec(block)?.[1]?.trim() ?? "";
    const name = value("Path");
    if (!name) continue;
    entries.push({
      path: name.replaceAll("\\", "/"),
      size: Number(value("Size")) || 0,
      folder: value("Folder") === "+" || /^D/.test(value("Attributes")),
      ...(value("Offset") && { offset: Number(value("Offset")) }),
    });
  }
  return entries;
}

export const extractArchive = (
  binary: string,
  file: string,
  destination: string,
  password?: string,
  signal?: AbortSignal
) =>
  runSevenZip(
    binary,
    // Nomes repetidos são opções do instalador: a primeira, a padrão, fica com o nome certo.
    ["x", "-y", "-aou", "-bd", `-p${password ?? ""}`, `-o${destination}`, file],
    signal
  );

/** O nome que cada arquivo recebe ao ser extraído: os repetidos ganham _1, _2… antes da extensão. */
export function extractedNames(entries: ArchiveEntry[]): string[] {
  const used = new Set<string>();
  return entries.map(({ path: name }) => {
    const { dir, name: stem, ext } = path.posix.parse(name);
    let chosen = name;
    for (let copy = 1; used.has(chosen.toLowerCase()); copy++)
      chosen = path.posix.join(dir, `${stem}_${copy}${ext}`);
    used.add(chosen.toLowerCase());
    return chosen;
  });
}

export type InstallerKind = "nsis" | "inno" | "proprio" | "desconhecido";

export interface Installer {
  file: string;
  kind: InstallerKind;
}

/** Ferramentas que vêm junto em alguns pacotes e não são o instalador. */
const TOOLS = /^(?:deltapatcher|xdelta\w*|flips|unins\w*)\.exe$/i;

export function installerKind(file: string): InstallerKind {
  if (fs.existsSync(path.join(path.dirname(file), "traducao.enc")))
    return "proprio";
  const handle = fs.openSync(file, "r");
  try {
    const head = Buffer.alloc(
      Math.min(fs.fstatSync(handle).size, 6 * 1024 * 1024)
    );
    fs.readSync(handle, head, 0, head.length, 0);
    if (head.includes("NullsoftInst")) return "nsis";
    return head.includes("Inno Setup") ? "inno" : "desconhecido";
  } finally {
    fs.closeSync(handle);
  }
}

const walk = (folder: string): string[] =>
  fs.readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(folder, entry.name);
    if (entry.isDirectory()) return walk(full);
    return entry.isFile() ? [full] : [];
  });

export const findInstallers = (folder: string): Installer[] =>
  walk(folder)
    .filter((file) => /\.exe$/i.test(file) && !TOOLS.test(path.basename(file)))
    .map((file) => ({ file, kind: installerKind(file) }));

/** Pacote com um instalador por loja (Steam, GOG, Epic): escolhe o da loja deste jogo. */
export function pickInstaller(
  installers: Installer[],
  store: string | null
): Installer | null {
  if (installers.length < 2) return installers[0] ?? null;
  if (!store) return null;
  const word = new RegExp(`\\b${store.split(" ")[0]}\\b`, "i");
  const matching = installers.filter((item) =>
    word.test(item.file.split(/[\\/]/).slice(-2).join(" "))
  );
  return matching.length === 1 ? matching[0] : null;
}

/** Peças do próprio instalador (telas, créditos, desinstalador), que não são arquivos do jogo. */
const INSTALLER_PARTS = [
  /^\$(?:PLUGINSDIR|PROGRAM_?FILES(?:32|64)?|DESKTOP|SMPROGRAMS|STARTMENU|FONTS)(?:\/|$)/i,
  /(?:^|\/)(?:desinst|uninst|unins\d)[^/]*\.exe$/i,
  /(?:^|\/)cr.{0,3}ditos\.exe$/i,
  /(?:^|\/)(?:notas|creditos|leia-?me)\.(?:exe|html?|txt)$/i,
  /(?:^|\/)atualizador\.exe$/i,
  /(?:^|\/)favicon\.ico$/i,
  /(?:^|\/)thumbs\.db$/i,
  /\.url$/i,
];
/**
 * Arquivos temporários dos dois modelos de instalador mais usados, sempre com o mesmo tamanho: a animação da
 * barra de progresso (com dois ícones, na Tribo Gamer) e o auxiliar que o GameVicio põe ao lado do jogo.
 */
const ANIMATION_SIZE = 44_544;
const HELPER_SIZE = 35_328;
const templateFiles = (entries: ArchiveEntry[]) => {
  const icons = entries.filter((entry) => /(?:^|\/)\$R\d$/.test(entry.path));
  const isTemplate =
    icons.length === 3 && icons.some((entry) => entry.size === ANIMATION_SIZE);
  return new Set([
    ...(isTemplate ? icons : []),
    ...entries.filter(
      ({ path: name, size }) =>
        (name === "$TEMP/$_0_" && size === ANIMATION_SIZE) ||
        (/(?:^|\/)\$_\d+_$/.test(name) && size === HELPER_SIZE)
    ),
  ]);
};
/** Um arquivo novo que é do instalador (créditos, notas, desinstalador), e não do jogo. */
export const isInstallerPart = (name: string, size: number) =>
  INSTALLER_PARTS.some((pattern) => pattern.test(name)) ||
  (/\.exe$/i.test(name) && size === HELPER_SIZE) ||
  /(?:^|\/)(?:instru[^/]*instala[^/]*|cr.{0,3}ditos[^/]*|notas[^/]*|leia-?me[^/]*)\.(?:txt|html?|rtf)$/i.test(
    name
  );
const PATCHES = /\.(?:pat|xdelta|vcdiff|bsdiff|bps|ips|ppf|diff|patch|delta)$/i;

export interface InstallerPlan {
  /** Arquivos do jogo que a tradução troca ou cria. */
  files: ArchiveEntry[];
  /** A troca de arquivos é tudo o que o instalador faz, até onde dá para ver. */
  simple: boolean;
}

export function planInstaller(entries: ArchiveEntry[]): InstallerPlan {
  const items = entries.filter((entry) => !entry.folder);
  const template = templateFiles(items);
  const parts = items.filter((entry) =>
    INSTALLER_PARTS.some((pattern) => pattern.test(entry.path))
  );
  const rest = items.filter(
    (entry) => !parts.includes(entry) && !template.has(entry)
  );

  const names = new Set<string>();
  let simple = rest.length > 0;
  for (const { path: name } of rest) {
    const lower = name.toLowerCase();
    // Variáveis, nomes repetidos (opções do instalador), programas e remendos: só o instalador sabe o que faz.
    if (
      name.includes("$") ||
      name.includes("\uFFFD") ||
      names.has(lower) ||
      /\.(?:exe|bat|cmd|msi|vbs|ps1)$/i.test(name) ||
      /^noname\b/i.test(path.posix.basename(name)) ||
      PATCHES.test(name)
    ) {
      simple = false;
    }
    names.add(lower);
  }
  if (parts.some((entry) => PATCHES.test(entry.path))) simple = false;

  return { files: rest.filter((entry) => !entry.path.includes("$")), simple };
}

export interface FolderMatch {
  /** Pasta do jogo de onde os caminhos da tradução partem. */
  folder: string;
  existing: number;
  total: number;
}

const childFolders = (folder: string) => {
  try {
    return fs
      .readdirSync(folder, { withFileTypes: true })
      .filter((entry) => entry.isDirectory() && !entry.name.startsWith("."))
      .slice(0, 80)
      .map((entry) => path.join(folder, entry.name));
  } catch {
    return [];
  }
};

export const countExisting = (folder: string, files: ArchiveEntry[]) =>
  files.filter((entry) => fs.existsSync(path.join(folder, entry.path))).length;

/** Em qual pasta da instalação os arquivos da tradução se encaixam, e quantos deles existem lá. */
export function matchFolder(
  root: string,
  executable: string,
  files: ArchiveEntry[]
): FolderMatch {
  const candidates = new Set([root]);
  let folder = path.dirname(executable);
  while (folder.length > root.length && folder.startsWith(root)) {
    candidates.add(folder);
    folder = path.dirname(folder);
  }
  for (const child of childFolders(root)) {
    candidates.add(child);
    if (candidates.size > 400) break;
    for (const grandchild of childFolders(child)) candidates.add(grandchild);
  }

  let best: FolderMatch = { folder: root, existing: 0, total: files.length };
  for (const candidate of candidates) {
    const existing = countExisting(candidate, files);
    if (existing > best.existing)
      best = { folder: candidate, existing, total: files.length };
  }
  return best;
}
