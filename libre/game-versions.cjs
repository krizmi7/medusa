// Medusa — saves independentes por versão do mesmo jogo.
//
// Muitos jogos gravam o save sempre na mesma pasta (Documentos, AppData…), qualquer que seja a
// versão instalada. Para cada versão ter o próprio progresso, o Medusa guarda os saves de cada
// versão num "cofre" próprio (um backup do Ludusavi) e sabe qual versão está com os saves "em uso"
// nas pastas reais do jogo. Ao abrir outra versão:
//   1. copia os saves em uso para o cofre da versão dona deles e confere cada arquivo pelo hash;
//   2. só então tira esses arquivos das pastas compartilhadas (apenas os que foram copiados e
//      continuam idênticos — nada desconhecido é apagado);
//   3. coloca nas pastas os saves do cofre da versão que vai abrir, conferindo cada arquivo.
// Se qualquer passo falhar, desfaz o que fez e devolve os saves anteriores. Saves que ficam dentro
// da pasta de instalação de cada versão já são separados por natureza e não são mexidos.
// Os cofres antigos são mantidos (os dois últimos) como cópia de segurança.

const fs = require("node:fs/promises");
const path = require("node:path");
const crypto = require("node:crypto");
const { createReadStream, constants } = require("node:fs");
const { inspectSnapshot, relativeTo } = require("./save-files.cjs");
const { run } = require("./cloud.cjs");

const KEEP_OLD = 2;
const empty = () => ({ files: [], registry: null });

async function exists(file) {
  try { await fs.lstat(file); return true; } catch (error) { if (error.code !== "ENOENT") throw error; return false; }
}

async function fileHash(file) {
  const hash = crypto.createHash("sha1");
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest("hex");
}

async function hashOrNull(file) {
  try { return await fileHash(file); } catch (error) { if (error.code === "ENOENT") return null; throw error; }
}

async function placeFile(source, target) {
  await fs.mkdir(path.win32.dirname(target), { recursive: true });
  const temp = path.join(path.dirname(target), ".medusa-" + crypto.randomUUID());
  try {
    await fs.copyFile(source, temp, constants.COPYFILE_EXCL);
    await fs.rename(temp, target);
  } finally { await fs.rm(temp, { force: true }); }
}

/**
 * @param {object} o
 * @param {string} o.ludusavi caminho do ludusavi.exe
 * @param {string} o.config pasta de configuração do Ludusavi do Medusa
 * @param {string} o.storage pasta dos cofres deste jogo (uma subpasta por versão)
 * @param {(text: string) => unknown} o.parseYaml
 * @param {string[]|null} [o.customFiles] pastas/padrões de save do jogo (escolhidos à mão ou achados
 *   pela Medusa, ex.: ["E:/Jogo/Save*.rvdata2", "E:/Jogo/System.rvdata2"])
 * @param {() => Promise<boolean>} [o.idle] confirma que nenhuma versão do jogo está aberta
 */
function newVersionSaves({ ludusavi, config, storage, parseYaml, customFiles = null, idle = async () => true }) {
  const vaultOf = (id) => {
    if (!/^[a-z0-9-]{1,64}$/.test(id)) throw Error("Versão inválida.");
    return path.join(storage, id);
  };

  async function withConfig(stage, title) {
    if (!customFiles?.length) return config;
    // Jogo com pasta ou padrões de save próprios: mesmo truque do Cloud Save (config temporária).
    const local = path.join(stage, "config");
    await fs.mkdir(local, { recursive: true });
    const options = parseYaml(await fs.readFile(path.join(config, "config.yaml"), "utf8")) ?? {};
    options.customGames = [...(options.customGames ?? []).filter((game) => game.name !== title),
      { name: title, files: customFiles.map((file) => file.replaceAll("\\", "/")), registry: [] }];
    options.redirects = [];
    await fs.writeFile(path.join(local, "config.yaml"), JSON.stringify(options));
    try { await fs.link(path.join(config, "manifest.yaml"), path.join(local, "manifest.yaml")); }
    catch { await fs.copyFile(path.join(config, "manifest.yaml"), path.join(local, "manifest.yaml")); }
    return local;
  }

  /** Lê os saves em uso (pastas reais) com o Ludusavi para dentro de `dir`. */
  async function capture(title, dir, stage) {
    const cfg = await withConfig(stage, title);
    await fs.mkdir(dir, { recursive: true });
    const output = JSON.parse(await run(ludusavi, ["--config", cfg, "--no-manifest-update", "backup",
      "--api", "--force", "--no-cloud-sync", "--format", "simple", "--path", dir, "--", title]));
    if (output.games?.[title]?.errors || output.errors) throw Error("O Ludusavi não conseguiu ler todos os saves.");
    if (!output.games?.[title] || !output.overall?.processedGames) return empty();
    return inspectSnapshot(dir, title, parseYaml);
  }

  /** Confere que cada arquivo do cofre bate com o hash registrado. */
  async function verifyVault(snapshot) {
    for (const file of snapshot.files) {
      if (await fileHash(file.source) !== file.hash) throw Error("A cópia do save no cofre ficou incompleta.");
    }
  }

  async function readVault(id, title) {
    const dir = vaultOf(id);
    if (!(await exists(path.join(dir, "medusa-versao.json")))) return null;
    const meta = JSON.parse(await fs.readFile(path.join(dir, "medusa-versao.json"), "utf8"));
    if (meta.title !== title) return null;
    if (!meta.files) return empty();
    return inspectSnapshot(dir, title, parseYaml);
  }

  /** Copia os saves em uso para o cofre da versão `id` (substitui o cofre de forma atômica). */
  async function store(id, title) {
    await fs.mkdir(storage, { recursive: true });
    const stage = await fs.mkdtemp(path.join(storage, ".etapa-"));
    try {
      const dir = path.join(stage, "cofre");
      const snapshot = await capture(title, dir, stage);
      await verifyVault(snapshot);
      await fs.writeFile(path.join(dir, "medusa-versao.json"), JSON.stringify({
        version: 1, title, savedAt: new Date().toISOString(), files: snapshot.files.length,
        registry: !!snapshot.registry,
      }));
      const target = vaultOf(id);
      if (await exists(target)) {
        await fs.rename(target, target + ".antigo-" + Date.now());
        // Mantém só as cópias antigas mais recentes.
        const old = (await fs.readdir(storage)).filter((name) => name.startsWith(id + ".antigo-")).sort().reverse();
        for (const name of old.slice(KEEP_OLD)) await fs.rm(path.join(storage, name), { recursive: true, force: true });
      }
      await fs.rename(dir, target);
      return snapshot.files.length ? await readVault(id, title) : empty();
    } finally {
      await fs.rm(stage, { recursive: true, force: true });
    }
  }

  const isPrivate = (file, installDirs) => installDirs.some((dir) => dir && relativeTo(path.win32.normalize(dir), file));

  /**
   * Troca os saves em uso da versão `fromId` para a `toId`.
   * `installDirs`: pastas de instalação de todas as versões (saves lá dentro não são movidos).
   * Devolve quantos arquivos foram guardados e quantos foram colocados.
   */
  async function swap({ title, fromId, toId, installDirs, onStep = () => {} }) {
    if (fromId === toId) return { stored: 0, restored: 0 };
    if (!(await idle())) throw Error("Feche o jogo antes de trocar de versão.");

    // 1. Guarda os saves em uso no cofre da versão dona deles (e confere).
    onStep("guardar");
    const current = fromId ? await store(fromId, title) : empty();
    const shared = current.files.filter((file) => !isPrivate(file.original, installDirs));

    // 2. Saves da versão que vai abrir.
    const incoming = (await readVault(toId, title)) ?? empty();
    if (incoming.files.length) await verifyVault(incoming);
    const toPlace = incoming.files.filter((file) => !isPrivate(file.original, installDirs));

    if (!(await idle())) throw Error("Feche o jogo antes de trocar de versão.");

    // 3. Tira das pastas compartilhadas só os arquivos guardados que continuam idênticos.
    onStep("trocar");
    const removed = [];
    const placed = [];
    try {
      for (const file of shared) {
        const live = await hashOrNull(file.original);
        if (live === null) continue;
        if (live !== file.hash) throw Error("Um save mudou durante a troca de versão: " + file.original);
        await fs.unlink(file.original);
        removed.push(file);
      }
      // 4. Coloca os saves da outra versão.
      for (const file of toPlace) {
        const present = await hashOrNull(file.original);
        if (present !== null && !removed.some((r) => r.original.toLowerCase() === file.original.toLowerCase())) {
          // Arquivo desconhecido no lugar: não sobrescreve nada que não foi guardado.
          throw Error("Há um arquivo de save que não pertence a nenhuma versão: " + file.original);
        }
        await placeFile(file.source, file.original);
        placed.push(file);
        if (await fileHash(file.original) !== file.hash) throw Error("Um save não foi copiado corretamente: " + file.original);
      }
      if (incoming.registry) {
        // Saves no Registro do Windows: o próprio Ludusavi restaura.
        await run(ludusavi, ["--config", config, "--no-manifest-update", "restore", "--api", "--force",
          "--path", vaultOf(toId), "--", title]);
      }
    } catch (error) {
      // Desfaz: tira o que foi colocado e devolve o que foi removido (do cofre recém-conferido).
      const failed = [];
      for (const file of placed) {
        try { if (await hashOrNull(file.original) === file.hash) await fs.unlink(file.original); }
        catch { failed.push(file.original); }
      }
      for (const file of removed) {
        try {
          if (await hashOrNull(file.original) === null) await placeFile(file.source, file.original);
        } catch { failed.push(file.original); }
      }
      if (failed.length) {
        throw Error("A troca de versão foi interrompida. Os saves estão guardados em " + vaultOf(fromId), { cause: error });
      }
      throw error;
    }
    return { stored: current.files.length, restored: placed.length };
  }

  /** Arquiva o cofre de uma versão removida (nada é apagado). */
  async function archive(id, newId) {
    const from = vaultOf(id);
    if (!(await exists(from))) return;
    await fs.rename(from, vaultOf(newId));
  }

  /** Copia o cofre de uma versão para outra (nova versão começando com o progresso atual). */
  async function copyVault(fromId, toId, title) {
    const source = await readVault(fromId, title);
    if (!source) return false;
    await fs.cp(vaultOf(fromId), vaultOf(toId), { recursive: true, errorOnExist: true, force: false });
    return true;
  }

  return { store, swap, archive, copyVault, readVault, vaultOf };
}

module.exports = { newVersionSaves };
