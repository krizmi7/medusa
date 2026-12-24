/**
 * A Medusa — trocar arquivos do jogo com volta garantida.
 *
 * Tudo o que a tradução muda fica guardado em .medusa-traducao, dentro da pasta do jogo: some junto com o
 * jogo, acompanha a pasta quando ela é movida e está sempre no mesmo disco.
 * Sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import fs from "node:fs/promises";
import path from "node:path";
import type { FilePair } from "./compat";

export const KEEP_FOLDER = ".medusa-traducao";
const ORIGINALS = "originais";
const RECORD = "registro.json";
const PENDING = "pendente.json";
const FREE_SPACE_MARGIN = 2 * 1024 ** 3;

export interface ChangedFile {
  /** Caminho a partir da pasta do jogo, com "/". */
  path: string;
  /** Tamanho e data depois da tradução: se mudarem, o jogo foi atualizado e o arquivo não é mais nosso. */
  after: string;
}

export interface AppliedTranslation {
  id: string;
  title: string;
  version: string;
  updated: string;
  link: string;
  file: string;
  /** A pessoa quis aplicar mesmo com o aviso de outra versão. */
  forced?: boolean;
  /** Os textos foram levados para a versão instalada: frases em português e frases ao todo. */
  adapted?: { done: number; total: number };
  appliedAt: string;
  mode: "automatico" | "instalador";
  /** false = não houve espaço para a cópia de segurança: não dá para desfazer por aqui. */
  undo: boolean;
  replaced: ChangedFile[];
  added: ChangedFile[];
}

export interface Snapshot {
  files: Map<string, { size: number; mtime: number }>;
  bytes: number;
}

const exists = (file: string) =>
  fs.access(file).then(
    () => true,
    () => false
  );
const signature = (stat: { size: number; mtimeMs: number }) =>
  `${stat.size}:${Math.round(stat.mtimeMs / 1000)}`;
const keepPath = (root: string, ...parts: string[]) =>
  path.join(root, KEEP_FOLDER, ...parts);

/** Caminho dentro da pasta do jogo; um pacote com "../" não escreve fora dela. */
const inside = (root: string, relative: string) => {
  const full = path.resolve(root, relative);
  if (
    full !== path.resolve(root) &&
    !full.startsWith(path.resolve(root) + path.sep)
  ) {
    throw new Error("Caminho inválido no pacote da tradução");
  }
  return full;
};

export async function readApplied(
  root: string
): Promise<AppliedTranslation | null> {
  try {
    return JSON.parse(
      await fs.readFile(keepPath(root, RECORD), "utf8")
    ) as AppliedTranslation;
  } catch {
    return null;
  }
}

async function writeJson(root: string, name: string, value: unknown) {
  await fs.mkdir(keepPath(root), { recursive: true });
  const file = keepPath(root, name);
  await fs.writeFile(`${file}.novo`, JSON.stringify(value));
  await fs.rename(`${file}.novo`, file);
}

/** Grava o resultado; só então o que estava pendente deixa de valer. */
async function finish(root: string, record: AppliedTranslation) {
  await writeJson(root, RECORD, record);
  await fs.rm(keepPath(root, PENDING), { force: true });
}

/** O que está sendo feito agora: se a Medusa ou o PC desligar no meio, `recover` termina ou desfaz. */
type Pending =
  | { mode: "automatico"; existing: string[]; added: string[] }
  | {
      mode: "instalador";
      origin: Origin;
      backedUp: boolean;
      before: [string, number, number][];
    };

export async function canWrite(root: string) {
  try {
    await fs.rmdir(await fs.mkdtemp(path.join(root, ".medusa-")));
    return true;
  } catch {
    return false;
  }
}

export async function takeSnapshot(root: string): Promise<Snapshot> {
  const files: Snapshot["files"] = new Map();
  let bytes = 0;
  const visit = async (folder: string, prefix: string) => {
    for (const entry of await fs.readdir(folder, { withFileTypes: true })) {
      if (!prefix && entry.name === KEEP_FOLDER) continue;
      const relative = prefix + entry.name;
      const full = path.join(folder, entry.name);
      if (entry.isDirectory()) await visit(full, `${relative}/`);
      else if (entry.isFile()) {
        const stat = await fs.stat(full);
        files.set(relative, { size: stat.size, mtime: stat.mtimeMs });
        bytes += stat.size;
      }
    }
  };
  await visit(root, "");
  return { files, bytes };
}

export async function hasRoomFor(root: string, bytes: number) {
  const disk = await fs.statfs(root);
  return disk.bavail * disk.bsize > bytes + FREE_SPACE_MARGIN;
}

async function copyKeepingDate(from: string, to: string) {
  await fs.mkdir(path.dirname(to), { recursive: true });
  await fs.copyFile(from, to);
  const stat = await fs.stat(from);
  await fs.utimes(to, stat.atime, stat.mtime);
}

/** Guarda uma cópia dos arquivos antes de qualquer mudança. */
export async function backUp(
  root: string,
  relatives: string[],
  onFile?: (relative: string) => void,
  signal?: AbortSignal
) {
  await fs.rm(keepPath(root, ORIGINALS), { recursive: true, force: true });
  for (const relative of relatives) {
    signal?.throwIfAborted();
    await copyKeepingDate(
      inside(root, relative),
      inside(keepPath(root, ORIGINALS), relative)
    );
    onFile?.(relative);
  }
}

export const discardBackup = (root: string) =>
  fs.rm(keepPath(root), { recursive: true, force: true });

export type Origin = Omit<
  AppliedTranslation,
  "appliedAt" | "undo" | "replaced" | "added" | "mode"
>;

/** Troca os arquivos um a um. Se algo falhar no meio, volta tudo como estava. */
export async function applyFiles(
  root: string,
  files: { from: string; to: string }[],
  origin: Origin,
  onFile?: () => void,
  /** Arquivos do jogo que a tradução tira. */
  removed: string[] = []
): Promise<AppliedTranslation> {
  const existing: string[] = [];
  const added: string[] = [];
  for (const { to } of files) {
    ((await exists(inside(root, to))) ? existing : added).push(to);
  }
  const replaced = [...existing];
  existing.push(...removed);
  await backUp(root, existing);
  await writeJson(root, PENDING, {
    mode: "automatico",
    existing,
    added,
  } satisfies Pending);

  const changed = async (relatives: string[]) =>
    Promise.all(
      relatives.map(async (relative) => ({
        path: relative,
        after: signature(await fs.stat(inside(root, relative))),
      }))
    );

  try {
    for (const { from, to } of files) {
      const target = inside(root, to);
      await fs.mkdir(path.dirname(target), { recursive: true });
      await fs.copyFile(from, target);
      onFile?.();
    }
    for (const relative of removed)
      await fs.rm(inside(root, relative), { force: true });
    const record: AppliedTranslation = {
      ...origin,
      appliedAt: new Date().toISOString(),
      mode: "automatico",
      undo: true,
      replaced: [
        ...(await changed(replaced)),
        ...removed.map((relative) => ({ path: relative, after: "" })),
      ],
      added: await changed(added),
    };
    await finish(root, record);
    return record;
  } catch (error) {
    await rollBack(root, existing, added);
    throw error;
  }
}

/** Volta tudo como estava. Se um arquivo não puder voltar, a cópia dele continua guardada. */
async function rollBack(root: string, existing: string[], added: string[]) {
  for (const relative of existing) {
    await copyKeepingDate(
      inside(keepPath(root, ORIGINALS), relative),
      inside(root, relative)
    );
  }
  for (const relative of added)
    await fs.rm(inside(root, relative), { force: true });
  await discardBackup(root);
}

/** Chamar com a cópia de segurança pronta, antes de abrir o instalador. */
export const startInstaller = (
  root: string,
  origin: Origin,
  before: Snapshot,
  backedUp: boolean
) =>
  writeJson(root, PENDING, {
    mode: "instalador",
    origin,
    backedUp,
    before: [...before.files].map(([name, stat]) => [
      name,
      stat.size,
      stat.mtime,
    ]),
  } satisfies Pending);

/** Termina o que ficou pela metade (a Medusa foi fechada ou o PC desligou). */
export async function recover(root: string) {
  let pending: Pending;
  try {
    pending = JSON.parse(
      await fs.readFile(keepPath(root, PENDING), "utf8")
    ) as Pending;
  } catch {
    // Parou durante a cópia de segurança: nada do jogo foi mexido, é só a cópia que sobrou.
    if (!(await readApplied(root))) await discardBackup(root);
    return;
  }
  if (pending.mode === "automatico") {
    await rollBack(root, pending.existing, pending.added);
    return;
  }
  const files = new Map(
    pending.before.map(
      ([name, size, mtime]) => [name, { size, mtime }] as const
    )
  );
  const record = await recordInstaller(
    root,
    { files, bytes: 0 },
    pending.backedUp,
    pending.origin
  );
  if (!record) await discardBackup(root);
}

async function sameContent(a: string, b: string) {
  const [one, two] = await Promise.all([fs.open(a, "r"), fs.open(b, "r")]);
  try {
    const size = 1024 * 1024;
    const [bufferA, bufferB] = [
      Buffer.allocUnsafe(size),
      Buffer.allocUnsafe(size),
    ];
    for (let position = 0; ; position += size) {
      const [readA, readB] = await Promise.all([
        one.read(bufferA, 0, size, position),
        two.read(bufferB, 0, size, position),
      ]);
      if (readA.bytesRead !== readB.bytesRead) return false;
      if (!readA.bytesRead) return true;
      if (
        !bufferA
          .subarray(0, readA.bytesRead)
          .equals(bufferB.subarray(0, readB.bytesRead))
      ) {
        return false;
      }
    }
  } finally {
    await Promise.all([one.close(), two.close()]);
  }
}

/**
 * Depois do instalador original: descobre o que ele mudou, guarda só as cópias desses arquivos e apaga as
 * outras. Devolve null, sem mexer em nada, quando nada mudou (desistência ou outra pasta escolhida).
 */
export async function recordInstaller(
  root: string,
  before: Snapshot,
  backedUp: boolean,
  origin: Origin
): Promise<AppliedTranslation | null> {
  const after = await takeSnapshot(root);
  const replaced: string[] = [];
  const added: string[] = [];

  for (const [relative, stat] of after.files) {
    const old = before.files.get(relative);
    if (!old) added.push(relative);
    else if (old.size !== stat.size) replaced.push(relative);
    else if (old.mtime !== stat.mtime) {
      const original = inside(keepPath(root, ORIGINALS), relative);
      if (!backedUp || !(await sameContent(original, inside(root, relative))))
        replaced.push(relative);
    }
  }
  // Apagados pelo instalador também voltam ao desfazer.
  const removed = [...before.files.keys()].filter(
    (relative) => !after.files.has(relative)
  );

  if (!replaced.length && !added.length && !removed.length) return null;

  const keep = new Set([...replaced, ...removed]);
  if (backedUp) {
    for (const relative of before.files.keys()) {
      if (!keep.has(relative)) {
        await fs.rm(inside(keepPath(root, ORIGINALS), relative), {
          force: true,
        });
      }
    }
    await removeEmptyFolders(keepPath(root, ORIGINALS));
  }

  const describe = (relative: string): ChangedFile => {
    const stat = after.files.get(relative);
    return {
      path: relative,
      after: stat ? signature({ size: stat.size, mtimeMs: stat.mtime }) : "",
    };
  };
  const record: AppliedTranslation = {
    ...origin,
    appliedAt: new Date().toISOString(),
    mode: "instalador",
    undo: backedUp,
    replaced: [...keep].map(describe),
    added: added.map(describe),
  };
  await finish(root, record);
  return record;
}

async function removeEmptyFolders(folder: string) {
  for (const entry of await fs
    .readdir(folder, { withFileTypes: true })
    .catch(() => [])) {
    if (entry.isDirectory())
      await removeEmptyFolders(path.join(folder, entry.name));
  }
  await fs.rmdir(folder).catch(() => undefined);
}

/** A tradução ainda está no jogo? Uma atualização do jogo pode ter trocado os arquivos de volta. */
export async function isIntact(root: string, record: AppliedTranslation) {
  const files = [...record.replaced, ...record.added].filter(
    (file) => file.after
  );
  const states = await Promise.all(
    files.map((file) =>
      fs.stat(inside(root, file.path)).then(
        (stat) => signature(stat) === file.after,
        () => false
      )
    )
  );
  return !files.length || states.some(Boolean);
}

/** Cada arquivo trocado, ao lado da cópia do original. */
export const replacedPairs = (
  root: string,
  record: AppliedTranslation
): FilePair[] =>
  record.undo
    ? record.replaced
        .filter((file) => file.after)
        .map((file) => ({
          name: file.path,
          original: inside(keepPath(root, ORIGINALS), file.path),
          translated: inside(root, file.path),
        }))
    : [];

export interface UndoResult {
  restored: number;
  /** Mudaram depois da tradução (atualização do jogo): ficam como estão. */
  kept: number;
}

/** Volta os arquivos originais e tira os que a tradução criou. */
export async function undoTranslation(root: string): Promise<UndoResult> {
  const record = await readApplied(root);
  if (!record) return { restored: 0, kept: 0 };
  if (!record.undo)
    throw new Error("Esta tradução foi aplicada sem cópia de segurança");

  const current = async (relative: string) =>
    fs.stat(inside(root, relative)).then(signature, () => "");
  let restored = 0;
  let kept = 0;

  for (const file of record.replaced) {
    const now = await current(file.path);
    if (now && now !== file.after) {
      kept++;
      continue;
    }
    await copyKeepingDate(
      inside(keepPath(root, ORIGINALS), file.path),
      inside(root, file.path)
    );
    restored++;
  }
  const folders = new Set<string>();
  for (const file of record.added) {
    if ((await current(file.path)) !== file.after) continue;
    await fs.rm(inside(root, file.path), { force: true });
    folders.add(path.dirname(inside(root, file.path)));
  }
  for (const folder of folders) {
    if (folder !== path.resolve(root))
      await fs.rmdir(folder).catch(() => undefined);
  }
  await discardBackup(root);
  return { restored, kept };
}
