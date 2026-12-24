/**
 * A Medusa — faz o que um instalador NSIS faria no jogo, sem abri-lo: segue o roteiro dele (nsis-run.ts) e devolve os
 * arquivos prontos. Sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { Refused, simulate, Unsupported } from "./nsis-run";
import { readNsis } from "./nsis-script";
import { pickVariant } from "./variants";
import {
  type ArchiveEntry,
  extractedNames,
  extractArchive,
  isInstallerPart,
  listArchive,
  matchFolder,
  planInstaller,
} from "./package";

export interface NsisResult {
  /** Pasta do jogo de onde os caminhos partem. */
  folder: string;
  source: string;
  files: ArchiveEntry[];
  /** Arquivos que o instalador tira do jogo. */
  removed: string[];
  /** O roteiro cita o .exe deste jogo nesta pasta, ou troca arquivos que existem nela. */
  isRightFolder: boolean;
}
export type NsisOutcome =
  | { kind: "pronto"; result: NsisResult }
  /** O próprio instalador recusaria este jogo. */
  | { kind: "recusado"; reason: string }
  /** Há algo no roteiro que a Medusa não sabe refazer. */
  | { kind: "nao-da"; reason: string };

interface Query {
  sevenZip: string;
  installer: string;
  /** Pasta de trabalho, vazia. */
  work: string;
  /** Onde os arquivos do instalador são extraídos, dentro da pasta de trabalho. */
  extracted: string;
  root: string;
  executable: string;
  signal?: AbortSignal;
}

/** Em que pasta a pessoa instalaria: a que deixa o .exe do jogo onde o roteiro espera, ou onde os arquivos encaixam. */
function installFolders(
  { root, executable }: Query,
  programs: string[],
  entries: ArchiveEntry[]
): { folders: string[]; known: Set<string> } {
  const folders = new Set<string>();
  const parts = executable.toLowerCase().split(/[\\/]/);
  for (const program of programs) {
    const wanted = program.toLowerCase().split("\\");
    if (wanted.join("/") !== parts.slice(-wanted.length).join("/")) continue;
    const folder = path.resolve(executable, ...wanted.map(() => ".."));
    if (!path.relative(root, folder).startsWith("..")) folders.add(folder);
  }
  const known = new Set(folders);
  const { files } = planInstaller(entries);
  const match = matchFolder(root, executable, files);
  if (match.existing) folders.add(match.folder);
  folders.add(root);
  folders.add(path.dirname(executable));
  return { folders: [...folders], known };
}

export async function followNsis(query: Query): Promise<NsisOutcome> {
  const { sevenZip, installer, work, extracted, signal } = query;
  const script = readNsis(installer);
  if (!script) return { kind: "nao-da", reason: "roteiro desconhecido" };
  const entries = await listArchive(sevenZip, installer);
  await extractArchive(sevenZip, installer, extracted, undefined, signal);

  const byOffset = new Map<number, string>();
  extractedNames(entries).forEach((name, at) => {
    const { offset, size, folder } = entries[at];
    const file = path.join(extracted, name);
    if (offset === undefined || folder || byOffset.has(offset)) return;
    if (fs.existsSync(file) && fs.statSync(file).size === size)
      byOffset.set(offset, file);
  });
  const unpack = (file: string, password = "") => {
    const folder = fs.mkdtempSync(path.join(work, "zip-"));
    execFileSync(
      sevenZip,
      ["x", "-y", "-bd", `-p${password}`, `-o${folder}`, file],
      { windowsHide: true, stdio: "ignore" }
    );
    return folder;
  };

  let failure: NsisOutcome | null = null;
  const { folders, known } = installFolders(query, script.programs, entries);
  for (const folder of folders) {
    signal?.throwIfAborted();
    try {
      const runner = simulate({
        script,
        game: folder,
        work: fs.mkdtempSync(path.join(work, "jogo-")),
        fileAt: (offset) => byOffset.get(offset) ?? null,
        unpack,
        signal,
      });
      for (const [name, options] of runner.variants()) {
        const best = await pickVariant(
          path.join(folder, ...name.split("\\").slice(2)),
          options,
          { sevenZip, unpack }
        );
        if (!best) throw new Unsupported(`qual versão de ${name}`);
        runner.put(name, best);
      }
      const result = collect(folder, runner.changes(), work);
      result.isRightFolder ||= known.has(folder);
      if (result.files.length) return { kind: "pronto", result };
      failure ??= { kind: "recusado", reason: runner.messages.at(-1) ?? "" };
    } catch (error) {
      if (error instanceof Refused)
        failure ??= { kind: "recusado", reason: error.message };
      else if (error instanceof Unsupported)
        failure = { kind: "nao-da", reason: error.message };
      else {
        signal?.throwIfAborted();
        const { message } = error as Error;
        failure = { kind: "nao-da", reason: message };
      }
    }
  }
  return failure!;
}

/** Junta os arquivos prontos numa pasta só, com os nomes que terão no jogo. */
function collect(
  folder: string,
  changes: { name: string; from: string | null }[],
  work: string
): NsisResult {
  const source = fs.mkdtempSync(path.join(work, "pronto-"));
  const files: ArchiveEntry[] = [];
  const removed: string[] = [];
  let isRightFolder = false;
  for (const { name, from } of changes) {
    if (!from) {
      removed.push(name);
      continue;
    }
    const { size } = fs.statSync(from);
    const isNew = !fs.existsSync(path.join(folder, name));
    if (isNew && isInstallerPart(name, size)) continue;
    isRightFolder ||= !isNew;
    const target = path.join(source, name);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    // Um arquivo do próprio jogo é copiado: um atalho para ele mudaria junto quando o jogo fosse alterado.
    if (path.relative(work, from).startsWith(".."))
      fs.copyFileSync(from, target);
    else fs.linkSync(from, target);
    files.push({ path: name, size, folder: false });
  }
  return { folder, source, files, removed, isRightFolder };
}
