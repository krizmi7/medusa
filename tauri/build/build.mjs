#!/usr/bin/env node
/**
 * A Medusa (Tauri) — etapas de compilação em Node.
 *
 *   node tauri/build/build.mjs prepare   depois do "electron-vite build" (interface em out/renderer):
 *       • processo principal (src/main) → out/tauri/app/main.mjs, sem Electron (esbuild);
 *       • preload + comportamento de janela → out/tauri/app/medusa-init.js;
 *       • medusa-dialog.html → out/renderer; ícones → tauri/src-tauri/icons.
 *
 *   node tauri/build/build.mjs package   depois do "cargo build --release":
 *       • monta dist-tauri/Medusa-<versão>/ com Medusa.exe, runtime\node.exe e resources\.
 *
 * Usa só o Node e o esbuild que já estão em node_modules (vem com o vite).
 */
import fs from "node:fs";
import path from "node:path";
import { builtinModules, createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const tauriDir = path.resolve(here, "..");
const root = path.resolve(tauriDir, "..");
const outDir = path.join(root, "out", "tauri");
const appOut = path.join(outDir, "app");
const require = createRequire(path.join(root, "package.json"));
// A versão da Medusa Tauri vem de tauri/src-tauri/tauri.conf.json (a do package.json segue sendo a da versão Electron).
const tauriConf = JSON.parse(fs.readFileSync(path.join(tauriDir, "src-tauri", "tauri.conf.json"), "utf8"));
const pkg = { version: tauriConf.version };

const say = (message) => console.log(`[medusa-tauri] ${message}`);
const fail = (message) => {
  console.error(`[medusa-tauri] ERRO: ${message}`);
  process.exit(1);
};

function readEnv() {
  const env = {};
  for (const name of [".env", ".env.production"]) {
    const file = path.join(root, name);
    if (!fs.existsSync(file)) continue;
    for (const line of fs.readFileSync(file, "utf8").split(/\r?\n/)) {
      const match = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.*)\s*$/);
      if (match) env[match[1]] = match[2].replace(/^["']|["']$/g, "");
    }
  }
  return env;
}

// ---------------------------------------------------------------------------------------------
// prepare
// ---------------------------------------------------------------------------------------------

// Os módulos de substituição viram pacotes em resources\app\node_modules (assim qualquer pedaço do
// pacote, em qualquer pasta, os encontra pelo nome).
const SHIMS = {
  electron: "electron",
  "electron/main": "electron",
  "@electron-toolkit/utils": "medusa-shim-toolkit",
  "electron-log": "medusa-shim-log",
  "electron-log/main": "medusa-shim-log",
  "electron-log/node": "medusa-shim-log",
};
const SHIM_PACKAGES = {
  electron: "electron-main.cjs",
  "medusa-shim-toolkit": "electron-toolkit.cjs",
  "medusa-shim-log": "electron-log.cjs",
};

const SOURCE_ALIASES = [
  ["@main/", "src/main/"],
  ["@main", "src/main/index.ts"],
  ["@shared/", "src/shared/"],
  ["@shared", "src/shared/index.ts"],
  ["@locales", "src/locales/index.ts"],
  ["@types", "src/types/index.ts"],
  ["@resources/", "resources/"],
];

// Bibliotecas formadas por centenas de arquivos, das quais o processo principal usa uma ou duas funções:
// entram no pacote só com o que é usado. Carregadas inteiras na abertura, date-fns (com todos os idiomas)
// e lodash-es custavam ~50 MB de memória e ~0,5 s.
const BUNDLED = new Set(["date-fns", "date-fns/locale", "lodash-es"]);

const builtins = new Set([...builtinModules, ...builtinModules.map((m) => `node:${m}`)]);

function mainPlugin() {
  return {
    name: "medusa-tauri-main",
    setup(build) {
      // "@resources/icon.png?asset" (electron-vite) → caminho do arquivo em resources\ ao rodar.
      build.onResolve({ filter: /\?asset$/ }, (args) => ({
        path: path.basename(args.path.replace(/\?asset$/, "")),
        namespace: "medusa-asset",
      }));
      build.onLoad({ filter: /.*/, namespace: "medusa-asset" }, (args) => ({
        contents: `import path from "node:path";\nexport default path.join(process.resourcesPath, ${JSON.stringify(args.path)});\n`,
        loader: "js",
        resolveDir: root,
      }));

      // hls.js é só da interface: src/shared traz o player de vídeo, que o processo principal nunca usa
      // (mesma regra do electron.vite.config.ts). Vira um módulo vazio em vez de ser carregado na abertura.
      build.onResolve({ filter: /^hls\.js$/ }, () => ({ path: "hls.js", namespace: "medusa-empty" }));
      build.onLoad({ filter: /.*/, namespace: "medusa-empty" }, () => ({
        contents: "export default class Hls { static isSupported() { return false; } }\n",
        loader: "js",
      }));

      build.onResolve({ filter: /^[^./]/ }, async (args) => {
        if (args.kind === "entry-point" || path.isAbsolute(args.path)) return undefined;
        const spec = args.path;
        if (SHIMS[spec]) return { path: SHIMS[spec], external: true };
        for (const [alias, target] of SOURCE_ALIASES) {
          const exact = !alias.endsWith("/");
          if ((exact && spec === alias) || (!exact && spec.startsWith(alias))) {
            const mapped = exact ? target : target + spec.slice(alias.length);
            const relative = "./" + path.relative(root, path.join(root, mapped)).split(path.sep).join("/");
            const result = await build.resolve(relative, { resolveDir: root, kind: args.kind });
            if (result.errors.length) return { errors: result.errors };
            return { path: result.path };
          }
        }
        if (builtins.has(spec)) return { path: spec, external: true };
        if (BUNDLED.has(spec)) return undefined;
        // Dependências ficam fora do pacote (como no electron-vite) e vão para resources\app\node_modules.
        return { path: spec, external: true };
      });
    },
  };
}

function packageNameOf(spec) {
  if (spec.startsWith("@")) return spec.split("/").slice(0, 2).join("/");
  return spec.split("/")[0];
}

async function prepare() {
  const esbuild = require("esbuild");
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(appOut, { recursive: true });

  const env = readEnv();
  const define = {
    "import.meta.env.DEV": "false",
    "import.meta.env.PROD": "true",
    "import.meta.env.MODE": JSON.stringify("production"),
  };
  for (const key of ["MAIN_VITE_API_URL", "MAIN_VITE_AUTH_URL", "MAIN_VITE_WS_URL", "MAIN_VITE_NIMBUS_API_URL", "MAIN_VITE_LAUNCHER_SUBDOMAIN", "MAIN_VITE_CHECKOUT_URL"]) {
    define[`import.meta.env.${key}`] = env[key] ? JSON.stringify(env[key]) : "undefined";
  }
  for (const [key, value] of Object.entries(env)) {
    if (key.startsWith("MAIN_VITE_")) define[`import.meta.env.${key}`] = JSON.stringify(value);
  }

  say("processo principal (src/main) → out/tauri/app/main.mjs");
  const banner = [
    'import { createRequire as __mdsCreateRequire } from "node:module";',
    'import { fileURLToPath as __mdsFileURLToPath } from "node:url";',
    'import { dirname as __mdsDirname } from "node:path";',
    "const require = __mdsCreateRequire(import.meta.url);",
    "const __filename = __mdsFileURLToPath(import.meta.url);",
    "const __dirname = __mdsDirname(__filename);",
  ].join("\n");
  // Divisão em pedaços (como o Rollup do electron-vite): os import() dinâmicos e os módulos com
  // "await" no nível de cima (process-watcher, find-achivement-files) ficam como ESM de verdade,
  // sem os embrulhos de inicialização preguiçosa que quebravam a ordem de carga.
  const main = await esbuild.build({
    entryPoints: { index: path.join(root, "src", "main", "index.ts") },
    outdir: path.join(appOut, "main"),
    splitting: true,
    chunkNames: "chunks/[name]-[hash]",
    bundle: true,
    platform: "node",
    target: "node22",
    format: "esm",
    sourcemap: "linked",
    metafile: true,
    tsconfig: path.join(root, "tsconfig.node.json"),
    banner: { js: banner },
    define,
    loader: { ".node": "copy", ".png": "file", ".wav": "file" },
    logLevel: "warning",
    plugins: [mainPlugin()],
  });

  // Dependências usadas pelo processo principal (para copiar só elas).
  const externals = new Set();
  for (const output of Object.values(main.metafile.outputs)) {
    for (const item of output.imports || []) {
      if (!item.external) continue;
      if (item.path.startsWith(".") || builtins.has(item.path) || item.path.startsWith("node:")) continue;
      externals.add(packageNameOf(item.path));
    }
  }
  for (const name of Object.keys(SHIM_PACKAGES)) externals.delete(name);
  fs.writeFileSync(path.join(appOut, "externals.json"), JSON.stringify([...externals].sort(), null, 2));
  say(`dependências do processo principal: ${externals.size}`);

  fs.mkdirSync(path.join(appOut, "shim"), { recursive: true });
  for (const file of ["electron-main.cjs", "electron-toolkit.cjs", "electron-log.cjs"]) {
    fs.copyFileSync(path.join(tauriDir, "shim", file), path.join(appOut, "shim", file));
  }
  for (const [name, file] of Object.entries(SHIM_PACKAGES)) {
    const dir = path.join(appOut, "node_modules", name);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, "package.json"), JSON.stringify({ name, version: "0.0.0-medusa-tauri", main: "index.js" }, null, 2));
    fs.writeFileSync(path.join(dir, "index.js"), `module.exports = require("../../shim/${file}");\n`);
  }
  fs.writeFileSync(path.join(appOut, "package.json"), JSON.stringify({ name: "medusa-main", version: pkg.version, type: "module", private: true }, null, 2));
  // Ponto de entrada: carrega o "electron" (que ajusta execPath, resourcesPath e a pasta de dados)
  // antes de qualquer código da Medusa.
  fs.writeFileSync(
    path.join(appOut, "main.mjs"),
    [
      'import "electron";',
      "try {",
      '  await import("./main/index.js");',
      "} catch (error) {",
      "  // Se o processo principal nem carrega, o Node precisa sair: senão o Medusa.exe fica",
      "  // aberto sem janela (e trava o próprio arquivo). Saindo, ele avisa e mostra os registros.",
      '  console.error("[medusa] o processo principal não carregou:", error);',
      "  setTimeout(() => process.exit(1), 300);",
      "}",
      "",
    ].join("\n")
  );

  say("preload + janela → out/tauri/app/medusa-init.js");
  const preload = await esbuild.build({
    entryPoints: [path.join(root, "src", "preload", "index.ts")],
    bundle: true,
    write: false,
    platform: "browser",
    target: "chrome110",
    format: "iife",
    tsconfig: path.join(root, "tsconfig.node.json"),
    alias: { electron: path.join(tauriDir, "shim", "electron-renderer.js") },
    define: {
      "process.platform": JSON.stringify(process.platform),
      "process.env.NODE_ENV": JSON.stringify("production"),
    },
    logLevel: "warning",
  });
  const windowScript = fs.readFileSync(path.join(tauriDir, "shim", "medusa-window.js"), "utf8");
  fs.writeFileSync(
    path.join(appOut, "medusa-init.js"),
    `/* Medusa ${pkg.version} — preload (src/preload) + tauri/shim/medusa-window.js */\n${preload.outputFiles[0].text}\n${windowScript}\n`
  );

  const renderer = path.join(root, "out", "renderer");
  if (!fs.existsSync(path.join(renderer, "index.html"))) fail("out/renderer/index.html não existe: rode o electron-vite build antes");
  for (const file of fs.readdirSync(path.join(tauriDir, "frontend-extra"))) {
    fs.copyFileSync(path.join(tauriDir, "frontend-extra", file), path.join(renderer, file));
  }

  const icons = path.join(tauriDir, "src-tauri", "icons");
  fs.mkdirSync(icons, { recursive: true });
  fs.copyFileSync(path.join(root, "build", "icon.ico"), path.join(icons, "icon.ico"));
  fs.copyFileSync(path.join(root, "build", "icon.png"), path.join(icons, "icon.png"));
  say("prepare OK");
}

// ---------------------------------------------------------------------------------------------
// package
// ---------------------------------------------------------------------------------------------

function findPackageDir(name, fromDir) {
  let dir = fromDir;
  for (;;) {
    const candidate = path.join(dir, "node_modules", name);
    if (fs.existsSync(path.join(candidate, "package.json"))) return fs.realpathSync(candidate);
    const parent = path.dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

function copyDependencyClosure(names, destModules) {
  const rootModules = path.join(root, "node_modules");
  const done = new Set();
  const queue = names.map((name) => ({ name, from: root, required: true }));
  let count = 0;
  while (queue.length) {
    const { name, from, required } = queue.shift();
    const dir = findPackageDir(name, from);
    if (!dir) {
      if (required) say(`aviso: dependência não encontrada: ${name}`);
      continue;
    }
    if (done.has(dir)) continue;
    done.add(dir);
    const relative = path.relative(rootModules, dir);
    if (relative.startsWith("..")) {
      say(`aviso: ${name} fora de node_modules (${dir}), ignorado`);
      continue;
    }
    const target = path.join(destModules, relative);
    fs.cpSync(dir, target, {
      recursive: true,
      dereference: true,
      filter: (source) => {
        const rel = path.relative(dir, source);
        if (rel === "node_modules" || rel.startsWith(`node_modules${path.sep}`)) return false;
        // Só pastas de primeiro nível que nunca são carregadas em execução.
        const first = rel.split(/[\\/]/)[0];
        return !/^(\.github|test|tests|__tests__|example|examples|benchmark|benchmarks)$/i.test(first);
      },
    });
    count++;
    const info = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8"));
    for (const dep of Object.keys(info.dependencies || {})) queue.push({ name: dep, from: dir, required: true });
    for (const dep of Object.keys(info.optionalDependencies || {})) queue.push({ name: dep, from: dir, required: false });
    for (const dep of Object.keys(info.peerDependencies || {})) {
      if (dep === "electron") continue;
      queue.push({ name: dep, from: dir, required: false });
    }
  }
  return count;
}

function copyIfExists(source, target) {
  if (!fs.existsSync(source)) {
    say(`aviso: não encontrado: ${path.relative(root, source)}`);
    return false;
  }
  fs.cpSync(source, target, { recursive: true, dereference: true });
  return true;
}

function packageApp() {
  const version = pkg.version;
  const exeName = process.platform === "win32" ? "Medusa.exe" : "Medusa";
  const release = path.join(tauriDir, "src-tauri", "target", "release");
  const exe = path.join(release, exeName);
  if (!fs.existsSync(exe)) fail(`${path.relative(root, exe)} não existe: rode o cargo build --release antes`);
  if (!fs.existsSync(path.join(appOut, "main.mjs"))) fail("out/tauri/app/main.mjs não existe: rode a etapa prepare antes");

  // MEDUSA_PASTA: outro nome de pasta, para montar ao lado de uma cópia que está em uso.
  const dist = path.join(root, "dist-tauri", path.basename(process.env.MEDUSA_PASTA || `Medusa-${version}`));
  say(`montando ${path.relative(root, dist)}`);
  // Medusa aberta a partir desta pasta: para antes de apagar qualquer arquivo dela.
  const current = path.join(dist, exeName);
  if (fs.existsSync(current)) {
    try {
      fs.closeSync(fs.openSync(current, "r+"));
    } catch {
      fail(`${path.relative(root, current)} está em uso: feche a Medusa ou escolha outra pasta com MEDUSA_PASTA`);
    }
  }
  // Recompilar não apaga os dados de teste: "dados" e "medusa-portatil.txt" ficam onde estão.
  if (fs.existsSync(dist)) {
    for (const entry of fs.readdirSync(dist)) {
      if (entry === "dados" || entry === "medusa-portatil.txt" || entry === "medusa-devtools.txt") continue;
      fs.rmSync(path.join(dist, entry), { recursive: true, force: true });
    }
  }
  const resources = path.join(dist, "resources");
  const app = path.join(resources, "app");
  fs.mkdirSync(app, { recursive: true });

  fs.copyFileSync(exe, path.join(dist, exeName));
  for (const file of fs.readdirSync(release)) {
    if (/\.dll$/i.test(file)) fs.copyFileSync(path.join(release, file), path.join(dist, file));
  }
  // Alvo GNU do Rust: o WebView2Loader.dll pode ficar só na pasta de saída do webview2-com-sys.
  if (process.platform === "win32" && !fs.existsSync(path.join(dist, "WebView2Loader.dll"))) {
    const buildDir = path.join(release, "build");
    const stack = fs.existsSync(buildDir) ? fs.readdirSync(buildDir).filter((d) => d.startsWith("webview2-com-sys")).map((d) => path.join(buildDir, d)) : [];
    while (stack.length) {
      const dir = stack.pop();
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) stack.push(full);
        else if (entry.name.toLowerCase() === "webview2loader.dll" && /x64/i.test(full)) {
          fs.copyFileSync(full, path.join(dist, "WebView2Loader.dll"));
          stack.length = 0;
          break;
        }
      }
    }
  }

  // Node.js do processo principal: o mesmo que instalou os módulos nativos (classic-level, sharp).
  fs.mkdirSync(path.join(dist, "runtime"), { recursive: true });
  fs.copyFileSync(process.execPath, path.join(dist, "runtime", path.basename(process.execPath)));
  const nodeLicense = path.join(path.dirname(process.execPath), "LICENSE");
  if (fs.existsSync(nodeLicense)) fs.copyFileSync(nodeLicense, path.join(dist, "runtime", "LICENSE-node.txt"));

  fs.cpSync(appOut, app, { recursive: true });
  const externals = JSON.parse(fs.readFileSync(path.join(appOut, "externals.json"), "utf8"));
  const modules = path.join(app, "node_modules");
  const copied = copyDependencyClosure(externals, modules);
  say(`node_modules: ${copied} pacotes`);

  // Mesmos recursos que o electron-builder colocava em resources\ (electron-builder.yml).
  for (const folder of ["libre", "ludusavi", "medusa-downloads", "hydra-native"]) {
    copyIfExists(path.join(root, folder), path.join(resources, folder));
  }
  copyIfExists(path.join(root, "LICENSE"), path.join(resources, "LICENSE-Hydra.txt"));
  copyIfExists(path.join(root, "node_modules", "create-desktop-shortcuts", "src", "windows.vbs"), path.join(resources, "windows.vbs"));
  for (const file of ["achievement.wav", "icon.png", "tray-icon.png", "medusa.ico"]) {
    copyIfExists(path.join(root, "resources", file), path.join(resources, file));
  }
  if (process.platform === "win32") {
    copyIfExists(path.join(root, "binaries", "7z.exe"), path.join(resources, "7z.exe"));
    copyIfExists(path.join(root, "binaries", "7z.dll"), path.join(resources, "7z.dll"));
    for (const file of ["innoextract.exe", "innoextract-LICENSE.txt"])
      copyIfExists(path.join(root, "binaries", file), path.join(resources, file));
  }
  const extra = path.join(root, "tauri", "extra-resources");
  if (fs.existsSync(extra)) fs.cpSync(extra, resources, { recursive: true });

  // Sem o Ludusavi a Medusa não faz backup de saves e o "Jogar" para no Cloud Save.
  const ludusaviExe = path.join(resources, "ludusavi", process.platform === "win32" ? "ludusavi.exe" : "ludusavi");
  if (!fs.existsSync(ludusaviExe)) fail(`${path.relative(root, ludusaviExe)} não existe: coloque o ludusavi.exe na pasta ludusavi do projeto`);

  // Assistente do Google Drive: programa separado (assistente\compilar-assistente.cmd), vai ao lado do Medusa.exe.
  const assistente = path.join(root, "assistente", "Assistente-Google-Drive-Medusa.exe");
  if (fs.existsSync(assistente)) fs.copyFileSync(assistente, path.join(dist, "Assistente-Google-Drive-Medusa.exe"));
  else say("AVISO: assistente\\Assistente-Google-Drive-Medusa.exe não existe (rode assistente\\compilar-assistente.cmd)");

  fs.writeFileSync(path.join(dist, "medusa-versao.txt"), version);
  fs.writeFileSync(path.join(root, "dist-tauri", "saida.txt"), dist);
  say(`package OK → ${dist}`);
}

const step = process.argv[2];
if (step === "prepare") await prepare();
else if (step === "package") packageApp();
else fail("uso: node tauri/build/build.mjs prepare|package");
