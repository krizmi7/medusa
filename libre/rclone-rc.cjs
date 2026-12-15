// Rclone em segundo plano ("rclone rcd"): um único processo atende todas as operações do
// Google Drive. Mantém login e IDs de pastas em memória — cada chamada custa ~0,3–1 s em vez
// de 1,3–17 s de um processo novo. Se o processo não subir, as chamadas usam o modo antigo
// (um processo por comando), então nada deixa de funcionar.
const { spawn, execFile } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const IDLE_MS = 5 * 60 * 1000;

function runCli(binary, args) {
  return new Promise((resolve, reject) => {
    execFile(binary, args, { windowsHide: true, timeout: 300000, maxBuffer: 64 * 1024 * 1024 }, (error, stdout, stderr) => {
      if (error) {
        error.stderr = String(stderr || "");
        reject(error);
      } else resolve(String(stdout));
    });
  });
}

/** "pessoal:HydraLivre/a/b" → { fs: "pessoal:", remote: "HydraLivre/a/b" }; caminho local → pasta + resto. */
function splitRemote(target) {
  const match = /^([A-Za-z0-9_\-.]{2,}):(.*)$/.exec(target);
  if (match) return { fs: match[1] + ":", remote: match[2].replace(/^\/+/, "") };
  return { fs: target, remote: "" };
}

function splitFile(target) {
  const { fs: base, remote } = splitRemote(target);
  if (base.endsWith(":")) {
    const index = remote.lastIndexOf("/");
    return { fs: base + (index >= 0 ? remote.slice(0, index) : ""), remote: index >= 0 ? remote.slice(index + 1) : remote };
  }
  const local = /^[a-z]:[\\/]/i.test(target) ? path.win32 : path;
  return { fs: local.dirname(target), remote: local.basename(target) };
}

function createRclone({ rclone, config, flags = [], log = () => {} }) {
  const user = "hl";
  const pass = crypto.randomBytes(18).toString("hex");
  const auth = "Basic " + Buffer.from(user + ":" + pass).toString("base64");
  let daemon = null;
  let starting = null;
  let idleTimer = null;
  let disabledUntil = 0;

  async function post(port, command, body, timeoutMs = 300000) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    try {
      const response = await fetch(`http://127.0.0.1:${port}/${command}`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: auth },
        body: JSON.stringify(body ?? {}),
        signal: controller.signal,
      });
      const json = await response.json().catch(() => ({}));
      if (!response.ok) {
        const message = String(json.error || "rclone rc HTTP " + response.status);
        const error = Error(message);
        // Mesmos códigos de saída do rclone de linha de comando.
        error.code = /directory not found/i.test(message) ? 3 : /object not found|file not found|not found/i.test(message) ? 4 : 1;
        error.stderr = message;
        error.rc = true;
        throw error;
      }
      return json;
    } finally {
      clearTimeout(timer);
    }
  }

  async function start() {
    for (let attempt = 0; attempt < 3; attempt++) {
      const port = 20000 + crypto.randomInt(30000);
      const child = spawn(rclone, ["rcd", "--rc-addr", "127.0.0.1:" + port,
        "--config", config, ...flags], { windowsHide: true, stdio: "ignore",
        // Por variável de ambiente: a linha de comando aparece para qualquer programa do usuário.
        env: { ...process.env, RCLONE_RC_USER: user, RCLONE_RC_PASS: pass } });
      let exited = false;
      child.on("exit", () => {
        exited = true;
        if (daemon?.child === child) daemon = null;
      });
      child.on("error", () => { exited = true; });
      for (let i = 0; i < 150 && !exited; i++) {
        try {
          await post(port, "core/version", {}, 2000);
          daemon = { child, port };
          log("rclone rcd ativo na porta " + port);
          return daemon;
        } catch {
          await sleep(100);
        }
      }
      try { child.kill(); } catch { /* já saiu */ }
    }
    throw Error("O Rclone em segundo plano não iniciou.");
  }

  function touch() {
    clearTimeout(idleTimer);
    idleTimer = setTimeout(stop, IDLE_MS);
    idleTimer.unref?.();
  }

  // Operações que escrevem no Drive: depois delas o cache de pastas do processo é descartado,
  // para que a próxima listagem enxergue o que acabou de ser criado.
  const WRITES = new Set(["sync/copy", "operations/copyfile", "operations/mkdir", "operations/purge", "operations/deletefile"]);
  async function call(command, body) {
    if (!daemon) {
      starting ??= start().finally(() => { starting = null; });
      await starting;
    }
    touch();
    try {
      return await post(daemon.port, command, body);
    } finally {
      if (WRITES.has(command) && daemon) await post(daemon.port, "fscache/clear", {}, 10000).catch(() => {});
    }
  }

  function stop() {
    clearTimeout(idleTimer);
    if (daemon) {
      try { daemon.child.kill(); } catch { /* já saiu */ }
      daemon = null;
    }
  }

  async function withRetry(task, attempts = 3) {
    for (let attempt = 1; ; attempt++) {
      try { return await task(); }
      catch (error) {
        if (attempt >= attempts || error.code === 3 || error.code === 4) throw error;
        await sleep(1500 * attempt);
      }
    }
  }

  /** Traduz os comandos de linha usados pelo Hydra Livre para chamadas ao processo em segundo plano. */
  async function viaRc(args) {
    const [command, ...rest] = args;
    const options = [];
    const positional = [];
    for (let i = 0; i < rest.length; i++) {
      if (rest[i] === "--include") { options.push(rest[i], rest[++i]); continue; }
      (rest[i].startsWith("-") ? options : positional).push(rest[i]);
    }
    const has = (...names) => names.some((name) => options.includes(name));
    if ((command === "lsjson" || command === "lsf") && positional.length === 1) {
      // Lista usando o caminho completo como "fs": mesmo objeto (e cache) usado nos envios para essa pasta.
      const base = positional[0];
      const remote = "";
      const include = rest.includes("--include") ? rest[rest.indexOf("--include") + 1] : null;
      const opt = {
        recurse: has("-R", "--recursive"),
        filesOnly: has("--files-only"),
        dirsOnly: has("--dirs-only"),
        metadata: has("--metadata", "-M"),
        showHash: has("--hash"),
        hashTypes: has("--hash") ? ["md5"] : undefined,
      };
      const result = await withRetry(() => call("operations/list", { fs: base, remote, opt }));
      let list = result.list ?? [];
      if (include) list = list.filter((item) => item.Name === include);
      if (command === "lsjson") return JSON.stringify(list);
      return list.map((item) => item.Path + (item.IsDir ? "/" : "")).join("\n") + (list.length ? "\n" : "");
    }
    if (command === "copy" && positional.length === 2) {
      await withRetry(() => call("sync/copy", { srcFs: positional[0], dstFs: positional[1], createEmptySrcDirs: false }));
      return "";
    }
    if (command === "copyto" && positional.length === 2) {
      const src = splitFile(positional[0]);
      const dst = splitFile(positional[1]);
      await withRetry(() => call("operations/copyfile", { srcFs: src.fs, srcRemote: src.remote, dstFs: dst.fs, dstRemote: dst.remote }));
      return "";
    }
    if (command === "cat" && positional.length === 1) {
      const src = splitFile(positional[0]);
      const dir = await fs.mkdtemp(path.join(os.tmpdir(), "hl-cat-"));
      try {
        await withRetry(() => call("operations/copyfile", { srcFs: src.fs, srcRemote: src.remote, dstFs: dir, dstRemote: "arquivo" }));
        return await fs.readFile(path.join(dir, "arquivo"), "utf8");
      } finally {
        await fs.rm(dir, { recursive: true, force: true });
      }
    }
    if (command === "mkdir" && positional.length === 1) {
      const { fs: base, remote } = splitRemote(positional[0]);
      await withRetry(() => call("operations/mkdir", { fs: base, remote }));
      return "";
    }
    return null;
  }

  /**
   * Mesmo contrato de "rclone <args>" (devolve o stdout): usa o processo em segundo plano
   * quando possível e o modo antigo para o resto ou se o processo falhar.
   */
  async function cli(args) {
    const clean = [];
    for (let i = 0; i < args.length; i++) {
      // Opções globais já são passadas ao processo em segundo plano na criação.
      if (["--config", "--tpslimit", "--retries", "--retries-sleep", "--low-level-retries", "--contimeout", "--timeout"].includes(args[i])) { i++; continue; }
      clean.push(args[i]);
    }
    if (Date.now() >= disabledUntil) {
      try {
        const output = await viaRc(clean);
        if (output !== null) return output;
      } catch (error) {
        if (error.rc) throw error;
        // O processo em segundo plano não subiu: usa o modo antigo por 10 minutos.
        log("rclone rcd indisponível, usando o modo antigo: " + (error.message || error));
        disabledUntil = Date.now() + 10 * 60 * 1000;
        stop();
      }
    }
    return runCli(rclone, [...args, ...(args.includes("--config") ? [] : ["--config", config])]);
  }

  return { cli, call, stop };
}

module.exports = { createRclone, splitRemote, splitFile };
