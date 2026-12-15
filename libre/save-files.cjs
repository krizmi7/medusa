const fs = require("node:fs/promises");
const path = require("node:path");
const { createHash, randomUUID } = require("node:crypto");
const { createReadStream } = require("node:fs");

const win = path.win32;
const samePath = (a, b) => a.toLowerCase() === b.toLowerCase();
async function lstat(file) {
  try { return await fs.lstat(file); }
  catch (error) { if (error.code !== "ENOENT") throw error; return null; }
}

function windowsPath(value) {
  if (typeof value !== "string" || !/^[a-z]:[\\/]/i.test(value)) throw Error("O backup contém um caminho do Windows inválido.");
  const normalized = value.replaceAll("/", "\\");
  const parts = normalized.slice(3).split("\\").filter(Boolean);
  if (parts.some(part => /[<>:"|?*\x00-\x1f]|[ .]$/.test(part) ||
    /^(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(?:\.|$)/i.test(part))) {
    throw Error("O backup contém um caminho do Windows inválido.");
  }
  return win.normalize(normalized);
}

function relativeTo(root, file) {
  const relative = win.relative(root, file);
  return relative && relative !== ".." && !relative.startsWith("..\\") && !win.isAbsolute(relative) ? relative : null;
}

function legacyRoots(file) {
  const match = /^([a-z]:\\Users\\[^\\]+)\\/i.exec(file);
  if (!match) return {};
  const home = match[1];
  return {
    roaming: win.join(home, "AppData", "Roaming"),
    local: win.join(home, "AppData", "Local"),
    low: win.join(home, "AppData", "LocalLow"),
    documents: win.join(home, "Documents"),
    savedGames: win.join(home, "Saved Games"),
  };
}

async function inspectSnapshot(directory, title, parseYaml) {
  const folders = await fs.readdir(directory, { withFileTypes: true });
  const matches = [];
  for (const folder of folders) {
    if (!folder.isDirectory()) continue;
    const folderPath = path.join(directory, folder.name);
    const file = path.join(folderPath, "mapping.yaml");
    if (!(await lstat(file))?.isFile()) continue;
    const mapping = parseYaml(await fs.readFile(file, "utf8"));
    if (mapping?.name === title) matches.push({ mapping, folderPath });
  }
  if (matches.length !== 1) throw Error("O backup do jogo não pôde ser identificado.");
  const { mapping, folderPath } = matches[0];
  const versions = mapping.backups;
  if (!Array.isArray(versions) || versions.length !== 1 || versions[0].name !== "." ||
      versions[0].children?.length || versions[0].os !== "windows") {
    throw Error("Este formato de backup precisa ser restaurado pelo Ludusavi.");
  }
  const version = versions[0];
  const meta = path.join(directory, "hydralivre.json");
  const metadata = (await lstat(meta)) ? JSON.parse(await fs.readFile(meta, "utf8")) : null;
  if (metadata && (metadata.title !== title || metadata.version !== 1)) throw Error("Metadados de backup inválidos.");
  const files = Object.entries(version.files ?? {}).map(([file, value]) => {
    const original = windowsPath(file);
    const drive = Object.entries(mapping.drives ?? {}).find(([, root]) =>
      typeof root === "string" && samePath(root, original.slice(0, 2)));
    if (!drive || !/^drive-[a-z]$/i.test(drive[0]) || !/^[a-f0-9]{40}$/i.test(value?.hash)) {
      throw Error("Mapeamento de arquivo inválido.");
    }
    return { original, hash: value.hash.toLowerCase(), source: path.join(folderPath, drive[0], original.slice(3)) };
  });
  return { files, roots: metadata?.roots, registry: version.registry?.hash ?? null };
}

function planRestore(snapshot, roots, allow, existing) {
  const seen = new Set();
  const files = snapshot.files.map(file => {
    const sourceRoots = snapshot.roots ?? legacyRoots(file.original);
    const candidates = Object.entries(roots).flatMap(([kind, dest]) => {
      if (!dest || !sourceRoots[kind]) return [];
      const sourceRoot = windowsPath(sourceRoots[kind]);
      const relative = relativeTo(sourceRoot, file.original);
      return relative ? [{ kind, relative, target: win.join(windowsPath(dest), relative), length: sourceRoot.length }] : [];
    }).sort((a, b) => b.length - a.length);
    const match = candidates.find(item => item.kind === "custom" || allow(item.kind, item.relative) ||
      existing.has(item.target.toLowerCase()));
    // Legacy backups may still be applied to a file already detected locally.
    const target = match?.target ?? (existing.has(file.original.toLowerCase()) ? file.original : null);
    if (!target) throw Error("Pasta local não validada para " + file.original +
      ". Configure a pasta de saves do jogo em Gerenciar arquivos.");
    const id = target.toLowerCase();
    if (seen.has(id)) throw Error("Dois arquivos do backup apontam para o mesmo destino.");
    seen.add(id);
    return { ...file, target };
  });
  return { files, registry: snapshot.registry };
}

function fingerprint(snapshot) {
  const rows = snapshot.files.map(file => [(file.target ?? file.original).toLowerCase(), file.hash]).sort();
  return createHash("sha256").update(JSON.stringify([rows, snapshot.registry ?? null])).digest("hex");
}

async function fileHash(file) {
  const hash = createHash("sha1");
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest("hex");
}

async function verifyTarget(target) {
  const item = await lstat(target);
  if (item && (!item.isFile() || item.isSymbolicLink())) throw Error("Destino de save inválido: " + target);
  for (let dir = win.dirname(target); dir !== win.dirname(dir); dir = win.dirname(dir)) {
    const entry = await lstat(dir);
    if (entry && (!entry.isDirectory() || entry.isSymbolicLink())) throw Error("A pasta do save contém um link ou destino inválido: " + dir);
  }
  return item;
}

async function applyFiles(plan, current, recovery, idle, verify) {
  if (!plan.files.length) throw Error("O backup não contém arquivos que possam ser aplicados automaticamente. Use o Ludusavi para restaurar dados do Registro.");
  const localHashes = new Map(current.files.map(file => [file.original.toLowerCase(), file.hash]));
  const changes = [];
  for (const file of plan.files) {
    if (await fileHash(file.source) !== file.hash) throw Error("Um arquivo do backup está corrompido.");
    const prior = await verifyTarget(file.target);
    const hash = prior ? await fileHash(file.target) : null;
    if (hash !== (localHashes.get(file.target.toLowerCase()) ?? null)) throw Error("O save local mudou durante a sincronização. Tente novamente.");
    if (hash !== file.hash) changes.push({ file, hash, saved: path.join(recovery, String(changes.length)) });
  }
  if (!changes.length) return verify();
  await fs.mkdir(recovery, { recursive: true });
  for (const change of changes) {
    if (change.hash !== null) {
      await fs.copyFile(change.file.target, change.saved, require("node:fs").constants.COPYFILE_EXCL);
      if (await fileHash(change.saved) !== change.hash) throw Error("O save mudou enquanto a cópia de recuperação era criada.");
    }
  }
  await fs.writeFile(path.join(recovery, "arquivos.json"), JSON.stringify(changes.map(change => ({
    destino: change.file.target, copia: change.hash === null ? null : path.basename(change.saved),
  })), null, 2));
  const applied = [];
  try {
    if (!(await idle())) throw Error("Feche o jogo antes de restaurar o save.");
    for (const change of changes) {
      const target = change.file.target;
      await fs.mkdir(win.dirname(target), { recursive: true });
      const present = await verifyTarget(target);
      if ((present ? await fileHash(target) : null) !== change.hash) throw Error("O save local mudou antes de aplicar o backup.");
      await replaceFile(change.file.source, target);
      applied.push(change);
      if (await fileHash(target) !== change.file.hash) throw Error("O arquivo restaurado não corresponde ao backup.");
    }
    return await verify();
  } catch (error) {
    const failed = [];
    for (const change of applied.reverse()) {
      try {
        const target = change.file.target;
        if (!(await verifyTarget(target)) || await fileHash(target) !== change.file.hash) {
          failed.push(target);
          continue;
        }
        if (change.hash === null) await fs.unlink(target);
        else await replaceFile(change.saved, target);
      } catch { failed.push(change.file.target); }
    }
    if (failed.length) throw Error("A restauração foi interrompida. Cópias para recuperação em " + recovery, { cause: error });
    throw error;
  }
}

async function replaceFile(source, target) {
  const temp = path.join(path.dirname(target), ".hydralivre-" + randomUUID());
  try {
    await fs.copyFile(source, temp, require("node:fs").constants.COPYFILE_EXCL);
    await fs.rename(temp, target);
  } finally { await fs.rm(temp, { force: true }); }
}

/**
 * Chave portátil de um arquivo de save: tipo de pasta + caminho relativo (ex.: "install:saves/slot1.sav").
 * Não muda quando o jogo é movido, reinstalado em outra pasta ou quando o .exe é trocado.
 */
function portableKey(original, roots) {
  let best = null;
  for (const [kind, dir] of Object.entries(roots ?? {})) {
    if (typeof dir !== "string" || !dir) continue;
    let rootPath;
    try { rootPath = windowsPath(dir); } catch { continue; }
    const relative = relativeTo(rootPath, original);
    if (relative && (!best || rootPath.length > best.length)) best = { kind, relative, length: rootPath.length };
  }
  return best ? best.kind + ":" + best.relative.toLowerCase().replaceAll("\\", "/") : "abs:" + original.toLowerCase();
}

/** { chave portátil → hash } de um snapshot (ou do save local). */
function keyMap(files, roots) {
  const map = {};
  for (const file of files) map[portableKey(file.original, roots ?? legacyRoots(file.original))] = file.hash;
  return map;
}

module.exports = { inspectSnapshot, planRestore, fingerprint, applyFiles, windowsPath, relativeTo, legacyRoots, portableKey, keyMap };

