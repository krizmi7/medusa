const fs = require("node:fs/promises");
const path = require("node:path");
const crypto = require("node:crypto");
const { promisify } = require("node:util");
const { inspectSnapshot, planRestore, fingerprint, applyFiles, keyMap, legacyRoots, portableKey } = require("./save-files.cjs");
const execFile = promisify(require("node:child_process").execFile);
const locks = new Map();
// Antes de jogar: se o save local não mudou e o Drive foi conferido há menos que isto, confirma na hora.
// Confirmação rápida antes de jogar (sem consultar o Drive) só logo depois de uma sincronização deste
// PC. Era 20 min: nesse intervalo um save mais novo enviado por outro PC não era baixado antes de jogar.
const FRESH_MS = 2 * 60 * 1000;
const empty = { files: [], registry: null };
const KEEP_RECOVERIES = 5;

/** Fica só com as cópias de recuperação mais recentes do jogo. Nunca falha: é só limpeza. */
async function pruneRecoveries(root, keep = KEEP_RECOVERIES) {
  try {
    const found = [];
    for (const entry of await fs.readdir(root, { withFileTypes: true })) {
      if (!entry.isDirectory() || !/^recovery-[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(entry.name)) continue;
      const dir = path.join(root, entry.name);
      found.push({ dir, time: (await fs.stat(dir)).mtimeMs });
    }
    found.sort((a, b) => b.time - a.time);
    for (const { dir } of found.slice(keep)) await fs.rm(dir, { recursive: true, force: true });
  } catch { /* tenta de novo na próxima sincronização */ }
}

async function run(binary, args) {
  const { stdout } = await execFile(binary, args, { windowsHide: true, timeout: 300000, maxBuffer: 32 * 1024 * 1024 });
  return stdout;
}

// Retain the original hash format so previous Windows backups can be read.
async function digestTree(root) {
  const hash = crypto.createHash("sha256");
  async function visit(dir) {
    for (const name of (await fs.readdir(dir)).sort()) {
      const p = path.join(dir, name);
      const info = await fs.lstat(p);
      if (info.isDirectory()) { await visit(p); continue; }
      if (!info.isFile()) throw Error("Arquivo especial no backup");
      hash.update(JSON.stringify(path.relative(root, p).split(path.sep).join("/")));
      for await (const chunk of require("node:fs").createReadStream(p)) hash.update(chunk);
      hash.update("\0");
    }
  }
  await visit(root);
  return hash.digest("hex");
}

function graphOf(names) {
  const commits = new Map();
  for (const name of new Set(names.filter(Boolean))) {
    const match = /^(root|[0-9a-f]{32}(?:\+[0-9a-f]{32})*)_([0-9a-f]{32})_([0-9a-f]{64})\.ok$/.exec(name);
    if (!match || commits.has(match[2])) throw Error("Histórico de saves inválido no Drive.");
    commits.set(match[2], { id: match[2], hash: match[3], parents: match[1] === "root" ? [] : match[1].split("+") });
  }
  const ancestors = new Set();
  const visiting = new Set();
  const checked = new Set();
  function visit(id) {
    if (checked.has(id)) return;
    if (visiting.has(id) || !commits.has(id)) throw Error("O histórico de saves do Drive está incompleto ou corrompido.");
    visiting.add(id);
    for (const parent of commits.get(id).parents) {
      visit(parent);
      ancestors.add(parent);
    }
    visiting.delete(id);
    checked.add(id);
  }
  for (const id of commits.keys()) visit(id);
  const heads = [...commits.values()].filter(commit => !ancestors.has(commit.id)).sort((a, b) => a.id.localeCompare(b.id));
  return { commits, heads };
}

function headOf(names) {
  const { heads } = graphOf(names);
  if (heads.length > 1) throw Error("Conflito entre dispositivos.");
  return heads[0];
}

function newEngine({ ludusavi, rclone, config, storage, remote, rcloneConfig, parseYaml, roots = {},
  allow = () => false, customFolder, customFiles = null, idle = () => true, choose, onStep = () => {}, rcloneClient = null,
  progressOf = null, freshMs = FRESH_MS }) {
  // revision: restaura UMA versão escolhida do histórico do Drive (importar do Drive) e a torna a atual.
  async function sync({ shop, id, title, phase, revision = null }) {
    if (!/^[\p{L}\p{N}_-]{1,100}$/u.test(id) || !/^[a-z]{1,20}$/.test(shop) || !title) throw Error("Identificação de jogo inválida");
    if (revision !== null && (phase !== "restore" || !/^[0-9a-f]{32}$/.test(revision))) throw Error("Versão do Drive inválida.");
    const root = path.join(storage, shop + "-" + id);
    const previous = locks.get(root);
    const job = (previous ? previous.catch(() => {}) : Promise.resolve()).then(perform)
      // Só depois de dar certo: se a sincronização falhou, nenhuma cópia é apagada.
      .then(async (result) => { await pruneRecoveries(root); return result; });
    locks.set(root, job);
    try { return await job; } finally { if (locks.get(root) === job) locks.delete(root); }

    async function perform() {
      if (!(await idle())) throw Error("Feche o jogo antes de sincronizar o save.");
      await fs.mkdir(root, { recursive: true });
      const stage = await fs.mkdtemp(path.join(root, "stage-"));
      const remoteRoot = remote + "/" + shop + "-" + id;
      const marker = path.join(root, "baseline.json");
      const payload = path.join(stage, "local");
      let localConfig = config;
      // Com rcloneClient, usa o Rclone em segundo plano (bem mais rápido); senão, um processo por comando.
      const rc = (...args) => rcloneClient ? rcloneClient.cli(args) : run(rclone, [...args, ...(rcloneConfig ? ["--config", rcloneConfig] : []),
        "--tpslimit", "4", "--retries", "3", "--retries-sleep", "3s", "--low-level-retries", "5",
        "--contimeout", "15s", "--timeout", "60s"]);
      const step = (name, detail) => { try { onStep(name, detail); } catch { /* UI only */ } };
      async function graph() {
        let entries;
        try { entries = JSON.parse(await rc("lsjson", remoteRoot + "/commits", "--files-only")); }
        catch (error) {
          if (error.code !== 3) throw error;
          entries = [];
        }
        const history = graphOf(entries.map(entry => entry.Name));
        for (const commit of history.heads) {
          const recorded = entries.find(entry => entry.Name.split("_")[1] === commit.id);
          commit.date = recorded?.ModTime;
        }
        return history;
      }
      async function capture(dir) {
        const output = JSON.parse(await run(ludusavi, ["--config", localConfig, "--no-manifest-update", "backup",
          "--api", "--force", "--no-cloud-sync", "--format", "simple", "--path", dir, "--", title]));
        if (output.games?.[title]?.errors || output.errors) throw Error("O Ludusavi não conseguiu ler todos os saves.");
        if (!output.games?.[title] || !output.overall.processedGames) return empty;
        return inspectSnapshot(dir, title, parseYaml);
      }
      let currentNames = [];
      let currentFiles = [];
      // Linha de base = última versão sincronizada neste PC: id no Drive, fingerprint e, por arquivo,
      // a chave portátil e o hash (para comparar arquivo a arquivo, em três vias).
      // checkedAt = quando este PC confirmou pela última vez que a versão do Drive é esta (envio ou
      // comparação). Serve para a confirmação rápida antes de jogar (veja FRESH_MS).
      let knownCheckedAt = 0;
      async function remember(id, localFingerprint, keys, checked = true) {
        const tmp = path.join(stage, "baseline.json");
        const checkedAt = checked ? Date.now() : knownCheckedAt;
        await fs.writeFile(tmp, JSON.stringify({
          id, fingerprint: localFingerprint, files: currentNames, keys: keys ?? keyMap(currentFiles, roots), version: 2, checkedAt,
        }));
        await fs.rename(tmp, marker);
        knownCheckedAt = checkedAt;
      }
      const remoteCache = new Map();
      async function readRemote(commit) {
        if (remoteCache.has(commit.id)) return remoteCache.get(commit.id);
        const result = await readRemoteUncached(commit);
        remoteCache.set(commit.id, result);
        return result;
      }
      /** Resumo de uma versão para a tela de escolha: data, arquivos, tamanho e progresso no jogo. */
      async function describe(files, date) {
        let bytes = 0;
        let newest = 0;
        for (const file of files) {
          const info = await fs.stat(file.source).catch(() => null);
          if (info) bytes += info.size;
          const original = await fs.stat(file.original).catch(() => null);
          if (original && !date) newest = Math.max(newest, original.mtimeMs);
        }
        let progress = null;
        if (progressOf) {
          try { progress = await progressOf(files.map(file => ({ path: file.source, original: file.original }))); }
          catch { progress = null; }
        }
        return { files: files.length, bytes, date: date ?? (newest ? new Date(newest).toISOString() : null), progress };
      }
      async function readRemoteUncached(commit) {
        const dest = path.join(stage, commit.id);
        await rc("copy", remoteRoot + "/snapshots/" + commit.id, dest);
        if (await digestTree(dest) !== commit.hash) throw Error("Backup remoto incompleto ou corrompido.");
        return { dir: dest, snapshot: await inspectSnapshot(dest, title, parseYaml) };
      }
      async function verifyUpload(dir, target) {
        const local = new Map();
        async function walk(d) {
          for (const entry of await fs.readdir(d, { withFileTypes: true })) {
            const p = path.join(d, entry.name);
            if (entry.isDirectory()) await walk(p);
            else local.set(path.relative(dir, p).split(path.sep).join("/"), (await fs.stat(p)).size);
          }
        }
        await walk(dir);
        const remoteFiles = JSON.parse(await rc("lsjson", target, "-R", "--files-only"));
        const missing = [...local].filter(([name, size]) => !remoteFiles.some(f => f.Path === name && f.Size === size));
        if (missing.length || remoteFiles.length !== local.size) {
          throw Error("O envio ao Google Drive ficou incompleto (" + (missing[0]?.[0] ?? "arquivos a mais") + "). Nada foi marcado como enviado.");
        }
      }
      async function publish(dir, parents, localFingerprint) {
        const revision = crypto.randomUUID().replaceAll("-", "");
        const hash = await digestTree(dir);
        const file = (parents.map(p => p.id).join("+") || "root") + "_" + revision + "_" + hash + ".ok";
        if (file.length > 240) throw Error("Há muitas versões em conflito para resolver de uma vez.");
        step("upload");
        await rc("copy", dir, remoteRoot + "/snapshots/" + revision);
        // Confere no Drive: mesmos arquivos e tamanhos antes de publicar o registro.
        step("verify");
        await verifyUpload(dir, remoteRoot + "/snapshots/" + revision);
        const commit = path.join(stage, file);
        await fs.writeFile(commit, "");
        await rc("copyto", commit, remoteRoot + "/commits/" + file);
        await remember(revision, localFingerprint);
      }
      try {
        if (customFolder) {
          localConfig = path.join(stage, "config");
          await fs.mkdir(localConfig);
          const options = parseYaml(await fs.readFile(path.join(config, "config.yaml"), "utf8")) ?? {};
          options.customGames = [...(options.customGames ?? []).filter(game => game.name !== title),
            // customFiles: padrões achados pela Medusa (ex.: "E:/Jogo/Save*.rvdata2"); senão, a pasta inteira.
            { name: title, files: customFiles?.length ? customFiles : [customFolder.replaceAll("\\", "/")], registry: [] }];
          options.redirects = [];
          await fs.writeFile(path.join(localConfig, "config.yaml"), JSON.stringify(options));
          const manifest = path.join(config, "manifest.yaml");
          try { await fs.link(manifest, path.join(localConfig, "manifest.yaml")); }
          catch { await fs.copyFile(manifest, path.join(localConfig, "manifest.yaml")); }
        }
        let baseline;
        try { baseline = JSON.parse(await fs.readFile(marker, "utf8")); }
        catch (error) { if (error.code !== "ENOENT") throw error; }
        knownCheckedAt = Number(baseline?.checkedAt) || 0;
        // Antes de jogar, a consulta ao Drive corre junto com a leitura do save local.
        const pendingGraph = phase === "after" ? null : graph();
        pendingGraph?.catch(() => {});
        step("local");
        const local = await capture(payload);
        const localHash = fingerprint(local);
        currentNames = local.files.map(file => file.original.toLowerCase()).sort();
        currentFiles = local.files;
        const hasLocal = !!(local.files.length || local.registry);
        if (hasLocal) await fs.writeFile(path.join(payload, "hydralivre.json"), JSON.stringify({
          version: 1, title, roots,
        }));

        // ===== Ao fechar o jogo: só envia o que mudou neste PC =====
        // A verificação de conflitos e a restauração acontecem antes de abrir o jogo. Aqui basta
        // comparar com a última versão sincronizada; sem mudança, o Drive nem é consultado.
        if (phase === "after") {
          if (!hasLocal) return "sem-save";
          if (baseline && localHash === baseline.fingerprint) return "em-dia";
          if (baseline?.keys && !String(baseline.fingerprint ?? "").startsWith("pendente:")) {
            const now = keyMap(local.files, roots);
            // Arquivo que sumiu da pasta do jogo (troca/atualização do .exe) não conta como mudança de save.
            const changed = Object.entries(now).some(([key, value]) => baseline.keys[key] !== value) ||
              Object.keys(baseline.keys).some(key => !key.startsWith("install:") && !(key in now));
            if (!changed) {
              await remember(baseline.id, localHash, undefined, false);
              return "em-dia";
            }
          }
          step("drive");
          const { heads } = await graph();
          if (!heads.length) {
            if (baseline) throw Error("O histórico remoto desapareceu. Reconecte a conta que contém o backup.");
            await publish(payload, [], localHash);
            return "enviado";
          }
          // A versão do Drive continua sendo a que este PC conhece: envia por cima dela.
          if (heads.length === 1 && baseline?.id === heads[0].id) {
            await publish(payload, heads, localHash);
            return "enviado";
          }
          // Outro PC enviou uma versão enquanto este jogava (ou este PC nunca sincronizou):
          // o save local fica intacto e é combinado com o do Drive na próxima abertura do jogo.
          return "remoto-novo";
        }

        // ===== Antes de jogar: confirmação rápida =====
        // O save local é exatamente o último sincronizado e este PC conferiu o Drive há pouco (envio
        // ao fechar ou verificação anterior): não espera a consulta ao Drive, que com a conta do
        // Google limitando pedidos podia levar dezenas de segundos. Se outro PC tiver enviado algo
        // nesse intervalo, nada se perde: ao fechar, a Medusa vê a versão nova e não sobrescreve
        // ("remoto-novo"); na próxima abertura as duas são combinadas.
        if (phase === "before" && hasLocal && baseline?.fingerprint && localHash === baseline.fingerprint &&
          !String(baseline.fingerprint).startsWith("pendente:") && Date.now() - knownCheckedAt < freshMs) {
          step("compare", "confirmado há pouco");
          return "em-dia";
        }
        step("drive");
        const { heads, commits } = await pendingGraph;
        const chosen = revision ? commits.get(revision) : null;
        if (revision && !chosen) throw Error("Essa versão não existe mais no Google Drive.");
        if (!heads.length) {
          if (phase === "restore") return "sem-backup";
          if (!hasLocal) return "sem-save";
          if (baseline) throw Error("O histórico remoto desapareceu. Reconecte a conta que contém o backup.");
          if (phase === "before") return "local";
          await publish(payload, [], localHash);
          return "enviado";
        }
        const head = heads.length === 1 ? heads[0] : null;
        const existing = new Set(local.files.map(file => file.original.toLowerCase()));
        let incoming = null;

        // ===== Comparação em três vias (arquivo a arquivo, contra a última versão sincronizada) =====
        // Só existe conflito quando o MESMO arquivo de save mudou de forma diferente aqui e no Drive.
        // Mudanças na pasta do jogo (trocar/atualizar o .exe, mover a instalação) não geram conflito.
        if (!revision && phase !== "restore" && head && baseline?.id && hasLocal) {
          let base = baseline.keys;
          if (!base && baseline.id === head.id) {
            // Linha de base antiga (sem chaves): a versão do Drive É a linha de base.
            step("download");
            incoming = await readRemote(head);
            base = keyMap(incoming.snapshot.files, incoming.snapshot.roots);
          }
          if (base) {
            const localKeys = keyMap(local.files, roots);
            const diff = (from, to) => {
              const out = new Map();
              for (const key of new Set([...Object.keys(from), ...Object.keys(to)])) {
                if ((from[key] ?? null) !== (to[key] ?? null)) out.set(key, to[key] ?? null);
              }
              return out;
            };
            const localChanges = diff(base, localKeys);
            // Arquivo que sumiu da pasta do jogo = arquivo do jogo (atualização/troca de .exe), não perda de save.
            for (const [key, value] of [...localChanges]) if (value === null && key.startsWith("install:")) localChanges.delete(key);
            let remoteKeys = base;
            let remoteChanges = new Map();
            if (head.id !== baseline.id) {
              if (!incoming) { step("download"); incoming = await readRemote(head); }
              remoteKeys = keyMap(incoming.snapshot.files, incoming.snapshot.roots);
              remoteChanges = diff(base, remoteKeys);
            }
            const conflicts = [...localChanges].filter(([key, value]) => remoteChanges.has(key) && remoteChanges.get(key) !== value);
            step("compare");
            if (!conflicts.length) {
              // Aplica do Drive só os arquivos indicados (nunca apaga nada local).
              const applyKeys = async (keys, status, keepLocalChanges) => {
                if (!incoming) { step("download"); incoming = await readRemote(head); }
                const snapshotRoots = incoming.snapshot.roots;
                const subset = { ...incoming.snapshot, files: incoming.snapshot.files.filter(file =>
                  keys.has(portableKey(file.original, snapshotRoots ?? legacyRoots(file.original)))) };
                if (!subset.files.length) {
                  await remember(head.id, keepLocalChanges ? "pendente:" + head.id : localHash, keepLocalChanges ? remoteKeys : localKeys);
                  return keepLocalChanges ? "local-novo" : "em-dia";
                }
                const plan = planRestore(subset, roots, allow, existing);
                step("apply");
                const recovery = path.join(root, "recovery-" + crypto.randomUUID());
                await fs.cp(payload, path.join(recovery, "backup-ludusavi"), { recursive: true });
                const restoredHash = await applyFiles({ files: plan.files, registry: null }, local, recovery, idle, async () => {
                  const restored = await capture(path.join(stage, "verified"));
                  currentNames = restored.files.map(file => file.original.toLowerCase()).sort();
                  currentFiles = restored.files;
                  const restoredFiles = new Map(restored.files.map(file => [file.original.toLowerCase(), file.hash]));
                  if (plan.files.some(file => restoredFiles.get(file.target.toLowerCase()) !== file.hash)) {
                    throw Error("O Ludusavi não reconheceu todos os arquivos no destino.");
                  }
                  return fingerprint(restored);
                });
                // Com mudanças locais pendentes, a linha de base é a versão do Drive: ao fechar o jogo,
                // o save combinado (local + Drive) é enviado.
                if (keepLocalChanges) await remember(head.id, "pendente:" + head.id, remoteKeys);
                else await remember(head.id, restoredHash);
                return status;
              };
              if (!remoteChanges.size) {
                if (!localChanges.size) {
                  await remember(head.id, localHash, localKeys);
                  return "em-dia";
                }
                if (phase === "manual") {
                  await publish(payload, heads, localHash);
                  return "enviado";
                }
                // Antes de jogar: só restaura arquivos de save que sumiram deste PC.
                const lost = new Set([...localChanges].filter(([, value]) => value === null).map(([key]) => key));
                if (!lost.size) return "local-novo";
                return await applyKeys(lost, "restaurado", localChanges.size > lost.size);
              }
              return await applyKeys(new Set(remoteChanges.keys()), localChanges.size ? "mesclado" : "restaurado", localChanges.size > 0);
            }
            // Conflito real: segue para a escolha abaixo.
          }
        }

        if (phase !== "restore" && head?.id === baseline?.id && baseline?.fingerprint && hasLocal) {
          if (localHash === baseline.fingerprint) {
            await remember(head.id, localHash, baseline.keys);
            return "em-dia";
          }
          if (phase === "manual") {
            await publish(payload, heads, localHash);
            return "enviado";
          }
          // Só o save local mudou desde o último envio e nenhum arquivo sumiu: ele é o mais novo.
          // Se algum arquivo do último save sincronizado sumiu, segue para a restauração abaixo.
          const lost = Array.isArray(baseline.files) ? baseline.files.some(name => !currentNames.includes(name)) : true;
          if (!lost) return "local-novo";
        }

        if (head && !incoming) { step("download"); incoming = await readRemote(head); }
        step("compare");
        const asPlan = snapshot => planRestore(snapshot, roots, allow, existing);
        let plan;
        try { if (incoming) plan = asPlan(incoming.snapshot); } catch { /* Surface destination error only if restoring. */ }
        if (!revision && head && plan && fingerprint(plan) === localHash) {
          await remember(head.id, localHash);
          return "em-dia";
        }

        let unchanged = baseline?.fingerprint === localHash;
        if (baseline?.id && !baseline.fingerprint) {
          const oldCopy = path.join(root, "copies", baseline.id);
          if (/^[0-9a-f]{32}$/.test(baseline.id)) {
            try { unchanged = fingerprint(await inspectSnapshot(oldCopy, title, parseYaml)) === localHash; }
            catch { unchanged = false; }
          }
        }
        // A legacy baseline pointing at the sole current revision can be compared directly.
        if (phase !== "restore" && head && baseline?.id === head.id && !baseline?.fingerprint && unchanged) {
          await remember(head.id, localHash);
          return "em-dia";
        }
        // A missing slot alongside unchanged configuration files is a partial local loss.
        // Only repair it automatically when every remaining file agrees with this revision.
        const remoteFiles = new Map(plan?.files.map(file => [file.target.toLowerCase(), file.hash]));
        const missingOnly = head?.id === baseline?.id && plan && local.registry === plan.registry &&
          local.files.length < remoteFiles.size &&
          local.files.every(file => remoteFiles.get(file.original.toLowerCase()) === file.hash);
        const diverged = !head || (hasLocal && !unchanged && !missingOnly);
        let selected = chosen ?? head;
        if (!chosen && (phase === "restore" ? !head : diverged)) {
          if (!choose) return "conflito";
          // Para a tela de escolha: cada versão com data, tamanho e o progresso que o save mostra.
          step("compare");
          const options = [];
          if (hasLocal && phase !== "restore") options.push({ id: "local", ...(await describe(local.files, null)) });
          for (const candidate of heads) {
            const remote = candidate === head && incoming ? incoming : await readRemote(candidate);
            options.push({ id: candidate.id, ...(await describe(remote.snapshot.files, candidate.date ?? null)) });
          }
          selected = await choose({ heads, hasLocal: hasLocal && phase !== "restore", options });
          if (!selected) return "adiado";
          const fresh = await graph();
          if (fresh.heads.map(h => h.id).join() !== heads.map(h => h.id).join()) throw Error("O Drive mudou enquanto a escolha estava aberta. Tente novamente.");
          const current = await capture(path.join(stage, "confirm"));
          if (!(await idle()) || fingerprint(current) !== localHash) throw Error("O jogo ou o save local mudou enquanto a escolha estava aberta.");
          if (selected === "local") {
            if (!hasLocal || phase === "restore") throw Error("Não há save local para publicar.");
            await publish(payload, heads, localHash);
            return "enviado";
          }
          selected = heads.find(commit => commit.id === selected);
          if (!selected) throw Error("Versão do Drive inválida.");
        }
        if (selected !== head) step("download");
        const download = selected === head ? incoming : await readRemote(selected);
        step("apply");
        const restore = asPlan(download.snapshot);
        const recovery = path.join(root, "recovery-" + crypto.randomUUID());
        if (hasLocal) await fs.cp(payload, path.join(recovery, "backup-ludusavi"), { recursive: true });
        const restoredHash = await applyFiles(restore, local, recovery, idle, async () => {
          const restored = await capture(path.join(stage, "verified"));
          currentNames = restored.files.map(file => file.original.toLowerCase()).sort();
          currentFiles = restored.files;
          const restoredFiles = new Map(restored.files.map(file => [file.original.toLowerCase(), file.hash]));
          if (restore.files.some(file => restoredFiles.get(file.target.toLowerCase()) !== file.hash)) {
            throw Error("O Ludusavi não reconheceu todos os arquivos no destino.");
          }
          return fingerprint(restored);
        });
        // Versão escolhida que não é a atual (conflito resolvido ou versão antiga importada do Drive):
        // vira a nova versão atual, sem apagar as outras do histórico.
        const becomesCurrent = chosen ? !(heads.length === 1 && heads[0].id === chosen.id) : heads.length > 1 && phase !== "restore";
        if (becomesCurrent) await publish(download.dir, heads, restoredHash);
        else await remember(selected.id, restoredHash);
        return restore.registry ? "restaurado-arquivos" : "restaurado";
      } catch (error) {
        // Do not leave temporary configs alongside saves.
        if (phase !== "before" && await fs.stat(payload).then(() => true, () => false)) {
          const rescue = path.join(root, "recovery-" + crypto.randomUUID());
          await fs.rename(payload, rescue);
        }
        throw error;
      } finally {
        await fs.rm(stage, { recursive: true, force: true });
      }
    }
  }
  return { sync };
}
module.exports = { newEngine, pruneRecoveries, headOf, graphOf, digestTree, run };
