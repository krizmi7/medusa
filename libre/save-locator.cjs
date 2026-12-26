/**
 * Medusa — localizador de saves.
 *
 * A Steam sabe onde cada jogo salva porque o desenvolvedor cadastra "raiz + caminho + padrão"
 * (Auto-Cloud: ex. WinAppDataLocalLow + "Empresa/Jogo" + "*.sav"). A Medusa não tem esse cadastro
 * para todo jogo (o manifesto do Ludusavi cobre muitos, mas não versões fora da Steam nem jogos
 * adicionados pelo .exe), então descobre a mesma informação, nesta ordem:
 *
 *   1. Motor do jogo (regras fixas de onde cada motor grava): RPG Maker XP/VX/VX Ace/MV/MZ, Ren'Py,
 *      Unity, Unreal, GameMaker, Godot.
 *   2. Emuladores da Steam (Goldberg/GSE), que guardam o "Steam Cloud" do jogo numa pasta própria.
 *   3. Busca por nome (título, executável, pasta da instalação) nas raízes onde jogos costumam
 *      salvar: Documentos, Documentos\My Games, Jogos Salvos, AppData (Roaming/Local/LocalLow) e a
 *      própria pasta do jogo.
 *   4. Aprendizado pela sessão: depois que o jogo fecha, procura os arquivos que foram gravados
 *      durante a partida nessas mesmas raízes (é o "a Medusa procura onde o jogo salvou").
 *
 * O resultado é sempre uma lista de "especificações" no formato da Steam: { dir, pattern }, onde
 * pattern é relativo a dir ("Save*.rvdata2", "**" = tudo, menos arquivos de log/cache).
 * Nada aqui grava ou apaga arquivos do jogo: só lê.
 */
const fs = require("node:fs");
const path = require("node:path");

// ---------------------------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------------------------

/** "Black Souls Remastered V 0.6.7h" → "blacksoulsremasteredv067h" (sem acento, só letras e números). */
function norm(text) {
  return String(text ?? "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]/g, "");
}

function stat(file) {
  try { return fs.statSync(file); } catch { return null; }
}
function isDir(file) { return !!stat(file)?.isDirectory(); }
function isFile(file) { return !!stat(file)?.isFile(); }
function readdir(dir) {
  try { return fs.readdirSync(dir, { withFileTypes: true }); } catch { return []; }
}
function readText(file, max = 256 * 1024) {
  try {
    const info = fs.statSync(file);
    if (!info.isFile() || info.size > max) return null;
    return fs.readFileSync(file, "utf8");
  } catch { return null; }
}
const samePath = (a, b) => path.resolve(a).toLowerCase() === path.resolve(b).toLowerCase();
function inside(child, parent) {
  const relative = path.relative(path.resolve(parent), path.resolve(child));
  return relative === "" || (!!relative && !relative.startsWith("..") && !path.isAbsolute(relative));
}

/** Pastas e arquivos que nunca são save (logs, caches, relatórios de erro, capturas de tela). */
const NOISE_DIR = /^(cache|caches|gpucache|gpu ?cache|code ?cache|shadercache|shader ?cache|shaders|dxcache|glcache|d3dscache|grshadercache|graphitedawncache|dawn.*cache|logs?|crash(es|dumps|reports|pad)?|crash ?reports?(client|er)?|crashreportclient|dumps?|temp|tmp|webcache|analytics|telemetry|unity|screenshots?|__pycache__|blob_storage|service worker|indexeddb|local storage|session storage|cookies|network|mods?|workshop|downloads?|movies?|videos?|node_modules|\.medusa-traducao|\.git|\.svn|\.vs|\.idea|dist|build|out|target)$/i;
const NOISE_FILE = /(\.log|\.log\.\d+|\.tmp|\.temp|\.dmp|\.mdmp|\.lock|\.pid|\.etl|\.crash|\.lnk|\.url)$|^(player(-prev)?\.log|output_log\.txt|desktop\.ini|thumbs\.db|\.ds_store|crash.*\.txt|log\.txt|errorlog.*)$/i;
/** Extensões de executáveis e dados do jogo: num save não aparecem. */
const GAME_FILE = /\.(exe|dll|pak|pck|ucas|utoc|bundle|assets|ress|resource|resS|bank|wem|bnk|ogg|wav|mp3|mp4|webm|bik|usm|png|jpe?g|dds|ttf|otf|rgss[23]?a|rgssad|asar|so|dylib|py[cd]?|rpyc|rpa|rpy|js|html|css|map)$/i;
const SAVE_NAME = /(save|slot|profile|progress|persist|checkpoint|autosave|quicksave|savegame|savedata|player|user|global|settings|config|options|\.sav$|\.sl2$|\.es3$)/i;

/** Raízes "à la Steam": onde os jogos de Windows costumam gravar. */
function standardRoots(env = process.env) {
  const home = env.USERPROFILE || require("node:os").homedir();
  const roaming = env.APPDATA || path.join(home, "AppData", "Roaming");
  const local = env.LOCALAPPDATA || path.join(home, "AppData", "Local");
  return {
    roaming,
    local,
    low: path.join(home, "AppData", "LocalLow"),
    documents: path.join(home, "Documents"),
    savedGames: path.join(home, "Saved Games"),
    home,
  };
}

/** Pastas de programas comuns dentro de AppData/Documentos: nunca são de jogo. */
const NOT_GAMES = new Set([
  "microsoft", "google", "mozilla", "packages", "temp", "nvidia", "nvidiacorporation", "amd", "ati", "intel",
  "steam", "discord", "code", "npm", "npmcache", "pip", "claude", "anthropic", "medusa", "medusalauncher", "hydra",
  "hydralauncher", "hydralivrelocal", "rclone", "ludusavi", "comms", "connecteddevicesplatform", "crashdumps",
  "spotify", "opera", "operasoftware", "bravesoftware", "microsoftedge", "kaspersky", "kasperskylab", "adobe",
  "apple", "applecomputer", "zoom", "slack", "telegramdesktop", "whatsapp", "obsstudio", "epicgameslauncher",
  "unrealengine", "unity", "unitytechnologies", "gog", "gogcom", "galaxy", "ubisoft", "ea", "electronicarts",
  "origin", "battlenet", "blizzardentertainment", "riotgames", "programs", "githubdesktop", "github", "jetbrains",
  "python", "nodejs", "yarn", "electron", "squirreltemp", "virtualstore", "d3dscache", "fontcache", "history",
  "mygames", "savedgames", "documents", "desktop", "downloads", "onedrive", "dropbox", "googledrive", "icloud",
  "goldbergsteamemusaves", "gsesaves", "crashreportclient", "steamvr", "openvr", "obs", "vlc", "7zip", "winrar",
]);

// ---------------------------------------------------------------------------------------------
// Listar os arquivos de uma especificação
// ---------------------------------------------------------------------------------------------

/** Converte um padrão estilo Steam ("Save*.rvdata2", "sub/**") numa expressão regular. */
function patternToRegex(pattern) {
  let out = "";
  const text = pattern.replaceAll("\\", "/");
  for (let i = 0; i < text.length; i++) {
    const char = text[i];
    if (char === "*") {
      if (text[i + 1] === "*") { out += ".*"; i++; if (text[i + 1] === "/") i++; }
      else out += "[^/]*";
    } else if (char === "?") out += "[^/]";
    else out += char.replace(/[.+^${}()|[\]\\]/g, "\\$&");
  }
  return new RegExp("^" + out + "$", "i");
}

/**
 * Arquivos de uma especificação { dir, pattern }. Logs, caches e arquivos do jogo nunca entram,
 * mesmo com pattern "**". limit evita varrer uma pasta gigante por engano.
 */
function listSpec(spec, { limit = 2000, maxDepth = 6 } = {}) {
  const files = [];
  const regex = patternToRegex(spec.pattern || "**");
  const recursive = (spec.pattern || "**").includes("/") || (spec.pattern || "**").includes("**");
  const walk = (dir, rel, depth) => {
    if (files.length >= limit || depth > maxDepth) return;
    for (const entry of readdir(dir)) {
      if (files.length >= limit) return;
      const full = path.join(dir, entry.name);
      const relative = rel ? rel + "/" + entry.name : entry.name;
      if (entry.isDirectory()) {
        if (recursive && !NOISE_DIR.test(entry.name)) walk(full, relative, depth + 1);
      } else if (entry.isFile() && !NOISE_FILE.test(entry.name) && regex.test(relative)) {
        const info = stat(full);
        if (info) files.push({ path: full, bytes: info.size, mtimeMs: info.mtimeMs });
      }
    }
  };
  if (isDir(spec.dir)) walk(spec.dir, "", 0);
  return files;
}

/**
 * Globs para o Ludusavi (customGames). Um "**" vira a lista do que existe hoje na pasta, sem logs
 * nem caches — o Ludusavi não tem exclusão por jogo, e um Player.log mudando a cada partida faria o
 * save parecer "alterado" sempre (e geraria conflito entre PCs).
 */
function escapeGlob(text) {
  return text.replaceAll("\\", "/").replace(/[[\]*?{}]/g, (char) => (char === "]" ? "[]]" : "[" + char + "]"));
}
function toLudusaviGlobs(specs) {
  const out = [];
  for (const spec of specs) {
    const base = escapeGlob(spec.dir.replace(/[\\/]+$/, ""));
    const pattern = (spec.pattern || "**").replaceAll("\\", "/");
    if (pattern !== "**") { out.push(base + "/" + pattern); continue; }
    for (const entry of readdir(spec.dir)) {
      if (entry.isDirectory() && !NOISE_DIR.test(entry.name)) out.push(base + "/" + escapeGlob(entry.name) + "/**");
      else if (entry.isFile() && !NOISE_FILE.test(entry.name) && !GAME_FILE.test(entry.name)) out.push(base + "/" + escapeGlob(entry.name));
    }
  }
  return [...new Set(out)];
}

// ---------------------------------------------------------------------------------------------
// 1. Motores de jogo
// ---------------------------------------------------------------------------------------------

/** Nomes pelos quais o jogo pode aparecer em pastas de save. */
const SEQUEL = /^(\d+|i{1,3}|iv|vi{0,3}|ix|x)$/i;
/** O que uma pasta pode ter a mais que o nome do jogo e ainda ser dele. Outra palavra é outro jogo da série. */
const SAME_GAME = /^(?:the|a|remaster(?:ed)?|remake|definitive|enhanced|complete|ultimate|deluxe|premium|gold|special|anniversary|directors?|cut|goty|gameoftheyear|collectors?|final|edition|version|hd|redux|reloaded|vr|demo|beta|game|games|saves?|savedata|savegames?|data|user|profiles?|pc|win(?:dows)?|win64|win32|x64|x86|steam|gog|epic|ptbr|en|(?:19|20)\d\d)+$/;

function nameKeys({ title, executablePath }) {
  const keys = new Set();
  const add = (value) => { const key = norm(value); if (key.length >= 3) keys.add(key); };
  add(title);
  if (executablePath) {
    const exe = path.basename(executablePath, path.extname(executablePath))
      .replace(/-(win64|win32|wingdk|wingdk-shipping)(-shipping)?$/i, "").replace(/[-_ ]?(shipping|x64|x86|64|32|launcher|game)$/i, "");
    add(exe);
    // Pasta da instalação sem versão/idioma: "Black Souls Remastered V 0.6.7h PT-BR" → "Black Souls Remastered".
    const folder = path.basename(path.dirname(executablePath))
      .replace(/[[(].*?[\])]/g, " ").replace(/\b(v|ver|version)\s*\d[\w.]*/gi, " ").replace(/\b(pt-?br|en|eng|multi\d*|repack|portable|goty|deluxe|edition)\b/gi, " ");
    add(folder);
    // E sem a última palavra ("Remastered", "Definitive"...): muitos jogos salvam com o nome curto.
    const words = folder.trim().split(/\s+/);
    // O número da continuação fica: "Resident Evil 2" sem ele viraria a série inteira.
    if (words.length > 2 && !SEQUEL.test(words.at(-1))) add(words.slice(0, -1).join(" "));
  }
  return [...keys];
}

/** Quanto o nome de uma pasta se parece com o jogo (0 = nada). */
function nameScore(folderName, keys) {
  const name = norm(folderName);
  if (name.length < 3) return 0;
  let best = 0;
  for (const key of keys) {
    if (name === key) best = Math.max(best, 3);
    else if (Math.min(name.length, key.length) >= 5 && (name.includes(key) || key.includes(name))) {
      // "SilentHill2" não é a pasta de "Silent Hill" (Downpour): o que sobra não pode ser só um número
      // de continuação, e o nome menor precisa ser a maior parte do maior (evita "silenthill2" dentro de
      // "silenthill2enhancededitionbyfulano", que é outro jogo da série).
      const [short, long] = name.length <= key.length ? [name, key] : [key, name];
      const rest = long.replace(short, "");
      if (SEQUEL.test(rest)) continue;
      // Pasta com mais nome que o jogo: "Resident Evil Revelations" não é de "Resident Evil", nem "Hollow Knight
      // Silksong" de "Hollow Knight". Com menos nome, só falta o subtítulo, que não pode começar pelo número.
      if (long === name ? !SAME_GAME.test(rest) : long.startsWith(short) && /^\d/.test(rest) && !SAME_GAME.test(rest)) continue;
      if (short.length / long.length < 0.5) continue;
      best = Math.max(best, 2);
    }
  }
  return best;
}

function rpgMakerRgss(dir) {
  if (!isFile(path.join(dir, "Game.ini"))) return null;
  const has = (name) => fs.existsSync(path.join(dir, name));
  let version = null;
  let ext = null;
  if (has("Game.rgss3a") || has("Data/Scripts.rvdata2") || has("System/RGSS301.dll") || has("System/RGSS300.dll")) { version = "VX Ace"; ext = "rvdata2"; }
  else if (has("Game.rgss2a") || has("Data/Scripts.rvdata")) { version = "VX"; ext = "rvdata"; }
  else if (has("Game.rgssad") || has("Data/Scripts.rxdata")) { version = "XP"; ext = "rxdata"; }
  if (!version) return null;
  const specs = [];
  const engineFolders = /^(data|graphics|audio|system|fonts|movies|bonus)$/i;
  // Padrão do RPG Maker: SaveNN.<ext> na pasta do jogo. Alguns jogos mudam para uma subpasta.
  const rootSaves = readdir(dir).some((entry) => entry.isFile() && new RegExp("\\." + ext + "$", "i").test(entry.name));
  for (const entry of readdir(dir)) {
    if (!entry.isDirectory() || engineFolders.test(entry.name)) continue;
    const sub = path.join(dir, entry.name);
    if (readdir(sub).some((file) => file.isFile() && new RegExp("\\." + ext + "$", "i").test(file.name))) {
      specs.push({ dir: sub, pattern: "*." + ext });
    }
  }
  if (rootSaves || !specs.length) specs.unshift({ dir, pattern: "Save*." + ext });
  return { engine: "RPG Maker " + version, specs, reason: `RPG Maker ${version}: arquivos Save*.${ext}` };
}

function rpgMakerMvMz(dir) {
  const mv = isDir(path.join(dir, "www")) && (isFile(path.join(dir, "www", "js", "rpg_core.js")) || isDir(path.join(dir, "www", "save")));
  if (mv) return { engine: "RPG Maker MV", specs: [{ dir: path.join(dir, "www", "save"), pattern: "*.rpgsave" }], reason: "RPG Maker MV: pasta www\\save" };
  const mz = isFile(path.join(dir, "js", "rmmz_core.js")) || isDir(path.join(dir, "save")) && readdir(path.join(dir, "save")).some((e) => /\.rmmzsave$/i.test(e.name));
  if (mz) return { engine: "RPG Maker MZ", specs: [{ dir: path.join(dir, "save"), pattern: "*.rmmzsave" }], reason: "RPG Maker MZ: pasta save" };
  return null;
}

function renpy(dir, roots, keys) {
  if (!isDir(path.join(dir, "renpy")) || !isDir(path.join(dir, "game"))) return null;
  const specs = [{ dir: path.join(dir, "game", "saves"), pattern: "**" }];
  // O Ren'Py grava também em %APPDATA%\RenPy\<config.save_directory> (é a cópia que vale entre versões).
  let saveDirectory = null;
  const options = readText(path.join(dir, "game", "options.rpy"));
  const match = options && /config\.save_directory\s*=\s*["']([^"']+)["']/.exec(options);
  if (match) saveDirectory = match[1];
  const renpyRoot = path.join(roots.roaming, "RenPy");
  if (saveDirectory) specs.push({ dir: path.join(renpyRoot, saveDirectory), pattern: "**" });
  else {
    const best = readdir(renpyRoot).filter((e) => e.isDirectory())
      .map((e) => ({ name: e.name, score: nameScore(e.name.replace(/-\d+$/, ""), keys) }))
      .filter((e) => e.score >= 2).sort((a, b) => b.score - a.score)[0];
    if (best) specs.push({ dir: path.join(renpyRoot, best.name), pattern: "**" });
  }
  return { engine: "Ren'Py", specs, reason: "Ren'Py: pasta game\\saves e AppData\\Roaming\\RenPy" };
}

function unity(dir, roots, exeBase) {
  const dataDirs = readdir(dir).filter((e) => e.isDirectory() && /_Data$/i.test(e.name));
  const data = dataDirs.find((e) => norm(e.name.slice(0, -5)) === norm(exeBase)) ?? dataDirs[0];
  if (!data) return null;
  const info = readText(path.join(dir, data.name, "app.info"), 4096);
  if (!info) return null;
  const [company, product] = info.split(/\r?\n/).map((line) => line.trim());
  if (!company || !product) return null;
  // Application.persistentDataPath = AppData\LocalLow\<empresa>\<produto>
  return {
    engine: "Unity",
    specs: [{ dir: path.join(roots.low, company, product), pattern: "**" }],
    reason: `Unity: AppData\\LocalLow\\${company}\\${product}`,
  };
}

function unreal(executablePath, roots) {
  // <Raiz>\<Projeto>\Binaries\Win64\<Projeto>-Win64-Shipping.exe, ou um .exe na raiz com essa estrutura ao lado.
  let project = null;
  let base = null;
  const parts = path.resolve(executablePath).split(path.sep);
  const bin = parts.findIndex((part, i) => /^binaries$/i.test(part) && /^win(64|32|gdk)$/i.test(parts[i + 1] ?? ""));
  if (bin > 1) { project = parts[bin - 1]; base = parts.slice(0, bin - 1).join(path.sep); }
  else {
    const dir = path.dirname(executablePath);
    for (const entry of readdir(dir)) {
      if (entry.isDirectory() && !/^engine$/i.test(entry.name) && isDir(path.join(dir, entry.name, "Binaries"))) {
        project = entry.name; base = dir; break;
      }
    }
  }
  if (!project) return null;
  const candidates = [
    { dir: path.join(roots.local, project, "Saved", "SaveGames"), pattern: "**" },
    { dir: path.join(base, project, "Saved", "SaveGames"), pattern: "**" },
    { dir: path.join(roots.documents, "My Games", project, "Saved", "SaveGames"), pattern: "**" },
  ];
  const existing = candidates.filter((spec) => isDir(spec.dir));
  return { engine: "Unreal Engine", specs: existing.length ? existing : [candidates[0]], reason: `Unreal Engine: ${project}\\Saved\\SaveGames` };
}

function gameMaker(dir, roots, keys, exeBase) {
  if (!isFile(path.join(dir, "data.win")) && !isFile(path.join(dir, "game.unx"))) return null;
  const direct = path.join(roots.local, exeBase);
  if (isDir(direct)) return { engine: "GameMaker", specs: [{ dir: direct, pattern: "**" }], reason: `GameMaker: AppData\\Local\\${exeBase}` };
  const best = readdir(roots.local).filter((e) => e.isDirectory() && !NOT_GAMES.has(norm(e.name)))
    .map((e) => ({ name: e.name, score: nameScore(e.name, keys) })).filter((e) => e.score >= 2).sort((a, b) => b.score - a.score)[0];
  return { engine: "GameMaker", specs: [{ dir: best ? path.join(roots.local, best.name) : direct, pattern: "**" }], reason: "GameMaker: AppData\\Local" };
}

function godot(dir, roots, keys, exeBase) {
  if (!readdir(dir).some((e) => e.isFile() && /\.pck$/i.test(e.name))) return null;
  for (const root of [path.join(roots.roaming, "Godot", "app_userdata"), roots.roaming]) {
    const best = readdir(root).filter((e) => e.isDirectory() && !NOT_GAMES.has(norm(e.name)))
      .map((e) => ({ name: e.name, score: nameScore(e.name, keys) })).filter((e) => e.score >= 2).sort((a, b) => b.score - a.score)[0];
    if (best) return { engine: "Godot", specs: [{ dir: path.join(root, best.name), pattern: "**" }], reason: "Godot: AppData\\Roaming" };
  }
  return { engine: "Godot", specs: [{ dir: path.join(roots.roaming, "Godot", "app_userdata", exeBase), pattern: "**" }], reason: "Godot: AppData\\Roaming\\Godot" };
}

function detectEngine({ executablePath, title }, roots) {
  if (!executablePath || !path.isAbsolute(executablePath)) return null;
  const dir = path.dirname(executablePath);
  const exeBase = path.basename(executablePath, path.extname(executablePath));
  const keys = nameKeys({ title, executablePath });
  return rpgMakerRgss(dir) ?? rpgMakerMvMz(dir) ?? renpy(dir, roots, keys) ?? unity(dir, roots, exeBase) ??
    unreal(executablePath, roots) ?? gameMaker(dir, roots, keys, exeBase) ?? godot(dir, roots, keys, exeBase);
}

// ---------------------------------------------------------------------------------------------
// 2. Emuladores da Steam
// ---------------------------------------------------------------------------------------------

function steamEmulator({ appIds = [], executablePath }, roots) {
  const dirs = [];
  for (const id of appIds) {
    if (!/^\d+$/.test(id)) continue;
    dirs.push(path.join(roots.roaming, "Goldberg SteamEmu Saves", id, "remote"));
    dirs.push(path.join(roots.roaming, "GSE Saves", id, "remote"));
    if (executablePath) {
      // Goldberg em modo portátil: steam_settings\local_save.txt → saves ao lado do jogo.
      const local = path.join(path.dirname(executablePath), "steam_settings", "local_save.txt");
      if (isFile(local)) {
        const folder = (readText(local, 1024) ?? "").trim() || "goldbergsave";
        dirs.push(path.join(path.dirname(executablePath), folder, id, "remote"));
      }
    }
  }
  const found = dirs.filter((dir) => listSpec({ dir, pattern: "**" }, { limit: 1 }).length);
  if (!found.length) return null;
  return { engine: "Goldberg/GSE", specs: found.map((dir) => ({ dir, pattern: "**" })), reason: "Pasta “remote” do Goldberg/GSE (o Steam Cloud do emulador)" };
}

// ---------------------------------------------------------------------------------------------
// 3. Busca por nome
// ---------------------------------------------------------------------------------------------

function searchRoots(roots) {
  const list = [
    { dir: roots.savedGames, depth: 1 },
    { dir: path.join(roots.documents, "My Games"), depth: 1 },
    { dir: roots.documents, depth: 1 },
    { dir: roots.roaming, depth: 2 },
    { dir: roots.local, depth: 2 },
    { dir: roots.low, depth: 2 },
  ];
  return list.filter((root) => root.dir && isDir(root.dir));
}

/** Pastas cujo nome lembra o jogo, com arquivos que parecem save. */
function searchByName({ title, executablePath }, roots) {
  const keys = nameKeys({ title, executablePath });
  if (!keys.length) return null;
  const found = [];
  for (const root of searchRoots(roots)) {
    const visit = (dir, depth) => {
      for (const entry of readdir(dir)) {
        if (!entry.isDirectory() || NOT_GAMES.has(norm(entry.name)) || NOISE_DIR.test(entry.name)) continue;
        const full = path.join(dir, entry.name);
        const score = nameScore(entry.name, keys);
        if (score >= 2) {
          const files = listSpec({ dir: full, pattern: "**" }, { limit: 400 }).filter((file) => !GAME_FILE.test(file.path));
          if (files.length && files.length < 400) {
            const saveLike = files.filter((file) => SAVE_NAME.test(path.basename(file.path))).length;
            found.push({ dir: full, score: score * 10 + Math.min(saveLike, 5), files: files.length });
          }
        } else if (depth > 1) visit(full, depth - 1); // pasta da empresa (LocalLow\Empresa\Jogo)
      }
    };
    visit(root.dir, root.depth);
  }
  // Pasta do jogo: subpastas típicas de save.
  if (executablePath && path.isAbsolute(executablePath)) {
    const dir = path.dirname(executablePath);
    for (const entry of readdir(dir)) {
      if (entry.isDirectory() && /^(saves?|savedata|save ?games?|savegame|userdata|profiles?)$/i.test(entry.name)) {
        const full = path.join(dir, entry.name);
        const files = listSpec({ dir: full, pattern: "**" }, { limit: 400 });
        if (files.length) found.push({ dir: full, score: 25, files: files.length });
      }
    }
  }
  found.sort((a, b) => b.score - a.score);
  const best = found[0];
  if (!best) return null;
  return { engine: null, specs: [{ dir: best.dir, pattern: "**" }], reason: "Pasta com o nome do jogo: " + best.dir };
}

// ---------------------------------------------------------------------------------------------
// Detecção completa
// ---------------------------------------------------------------------------------------------

/**
 * Onde este jogo guarda os saves. Devolve { specs, reason, engine, source, files } ou null.
 * source: "engine" (regra do motor), "emulator" (Goldberg/GSE) ou "search" (busca por nome).
 * Uma regra de motor vale mesmo sem arquivos ainda (o jogo nunca salvou): a pasta é conhecida.
 */
function detectSaveLocation(game, roots = standardRoots()) {
  const engine = detectEngine(game, roots);
  const withFiles = (result, source) => {
    if (!result) return null;
    const files = result.specs.flatMap((spec) => listSpec(spec));
    return { ...result, source, files };
  };
  const byEngine = withFiles(engine, "engine");
  if (byEngine?.files.length) return byEngine;
  const byEmulator = withFiles(steamEmulator(game, roots), "emulator");
  if (byEmulator?.files.length) return byEmulator;
  const byName = withFiles(searchByName(game, roots), "search");
  if (byName?.files.length) return byName;
  return byEngine; // motor conhecido, mas o jogo ainda não salvou
}

// ---------------------------------------------------------------------------------------------
// 4. Aprendizado pela sessão
// ---------------------------------------------------------------------------------------------

/**
 * Depois de uma partida: arquivos gravados entre since e until nas raízes de save e na pasta do
 * jogo. Agrupa por pasta, sobe até a pasta "do jogo" (a que fica logo abaixo da raiz, ou a pasta com
 * o nome do jogo) e escolhe a mais provável. Devolve null quando não há indício claro.
 */
function learnFromSession(game, { since, until = Date.now(), roots = standardRoots(), budgetMs = 8000, exclude = [] } = {}) {
  const started = Date.now();
  const keys = nameKeys(game);
  const slack = 3000;
  const touched = [];
  const installDir = game.executablePath && path.isAbsolute(game.executablePath) ? path.dirname(game.executablePath) : null;
  // Documentos guarda projetos e downloads do usuário: só os primeiros níveis (My Games fica à parte).
  const depthOf = (dir) => (samePath(dir, roots.documents) ? 2 : 5);
  const scanRoots = searchRoots(roots).map((root) => ({ dir: root.dir, depth: depthOf(root.dir) }));
  const excluded = (dir) => exclude.some((item) => item && inside(dir, item));
  if (installDir) scanRoots.push({ dir: installDir, depth: 4, install: true });
  for (const root of scanRoots) {
    const walk = (dir, depth, top) => {
      if (depth < 0 || Date.now() - started > budgetMs) return;
      for (const entry of readdir(dir)) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          if (NOISE_DIR.test(entry.name) || excluded(full)) continue;
          if (depth === root.depth && !root.install && NOT_GAMES.has(norm(entry.name))) continue;
          if (!root.install && installDir && samePath(full, installDir)) continue; // a instalação tem a sua própria vez
          walk(full, depth - 1, top ?? full);
        } else if (entry.isFile() && !NOISE_FILE.test(entry.name) && !GAME_FILE.test(entry.name)) {
          const info = stat(full);
          if (info && info.mtimeMs >= since - slack && info.mtimeMs <= until + slack && info.size < 200 * 1024 * 1024) {
            touched.push({ path: full, top: top ?? dir, root: root.dir, install: !!root.install });
          }
        }
      }
    };
    walk(root.dir, root.depth, null);
  }
  if (!touched.length) return null;
  // Agrupa pela pasta onde os arquivos estão (sem repetir: My Games também está dentro de Documentos).
  const groups = new Map();
  const seen = new Set();
  for (const file of touched) {
    if (seen.has(file.path.toLowerCase())) continue;
    seen.add(file.path.toLowerCase());
    const dir = path.dirname(file.path);
    const group = groups.get(dir.toLowerCase()) ?? { dir, files: [], top: file.top, root: file.root, install: file.install };
    group.files.push(file.path);
    groups.set(dir.toLowerCase(), group);
  }
  const scored = [...groups.values()].map((group) => {
    let score = 0;
    const chain = path.relative(group.root, group.dir).split(path.sep);
    score += Math.max(0, ...chain.map((part) => nameScore(part, keys))) * 10;
    score += Math.min(group.files.filter((file) => SAVE_NAME.test(path.basename(file))).length, 5) * 2;
    if (/(^|[\\/])(saves?|savedata|save ?games?|remote|profiles?)([\\/]|$)/i.test(group.dir)) score += 6;
    // A pasta da instalação é, por definição, "do jogo"; na raiz dela só contam arquivos com cara de save.
    if (group.install) score += 10;
    if (group.install && samePath(group.dir, group.root) && !group.files.some((file) => SAVE_NAME.test(path.basename(file)))) score -= 30;
    return { ...group, score };
  }).sort((a, b) => b.score - a.score);
  const best = scored[0];
  if (!best || best.score < 10) return null;
  // Arquivos na raiz da pasta do jogo: só os que têm cara de save (nunca a instalação inteira).
  if (best.install && samePath(best.dir, best.root)) {
    const names = best.files.map((file) => path.basename(file)).filter((name) => SAVE_NAME.test(name));
    const exts = [...new Set(names.map((name) => path.extname(name).toLowerCase()).filter(Boolean))];
    if (!exts.length) return null;
    return {
      source: "session", engine: null, reason: "Arquivos gravados pelo jogo na última partida",
      specs: exts.map((ext) => ({ dir: best.dir, pattern: "*" + ext })),
      files: exts.flatMap((ext) => listSpec({ dir: best.dir, pattern: "*" + ext })),
    };
  }
  // Sobe da pasta dos arquivos até a mais alta que tem o nome do jogo (ex.: LocalLow\Empresa\Jogo),
  // sem passar da raiz; sem nome parecido, fica na própria pasta dos arquivos.
  let dir = best.dir;
  if (!best.install) {
    for (let current = best.dir; inside(current, best.root) && !samePath(current, best.root); current = path.dirname(current)) {
      if (nameScore(path.basename(current), keys) >= 2) dir = current;
    }
  }
  return {
    source: "session", engine: null, reason: "Arquivos gravados pelo jogo na última partida",
    specs: [{ dir, pattern: "**" }],
    files: listSpec({ dir, pattern: "**" }),
  };
}

/**
 * Pasta escolhida pelo usuário que é a INSTALAÇÃO do jogo (ou a contém): copiar tudo levaria o jogo
 * inteiro ao Drive. Nesse caso, a regra do motor (ou os arquivos com cara de save) dentro dela.
 */
function refineUserFolder(folder, game, roots = standardRoots()) {
  const exe = game.executablePath && path.isAbsolute(game.executablePath) ? game.executablePath : null;
  const containsGame = exe && inside(exe, folder);
  const looksInstalled = readdir(folder).some((entry) => entry.isFile() && /\.(exe|dll)$/i.test(entry.name));
  if (!containsGame && !looksInstalled) return null;
  const engine = exe && inside(exe, folder) ? detectEngine(game, roots) : null;
  if (engine) return { ...engine, source: "engine", files: engine.specs.flatMap((spec) => listSpec(spec)) };
  const saveLike = readdir(folder).filter((entry) => entry.isFile() && SAVE_NAME.test(entry.name) && !GAME_FILE.test(entry.name) && !NOISE_FILE.test(entry.name));
  const exts = [...new Set(saveLike.map((entry) => path.extname(entry.name).toLowerCase()).filter(Boolean))];
  if (!exts.length) return { engine: null, source: "user", reason: "Pasta do jogo sem arquivos de save", specs: [], files: [] };
  const specs = exts.map((ext) => ({ dir: folder, pattern: "*" + ext }));
  return { engine: null, source: "user", reason: "Só os arquivos de save da pasta do jogo", specs, files: specs.flatMap((spec) => listSpec(spec)) };
}

module.exports = {
  norm, nameKeys, nameScore, standardRoots, patternToRegex, listSpec, toLudusaviGlobs, escapeGlob,
  detectEngine, steamEmulator, searchByName, detectSaveLocation, learnFromSession, refineUserFolder, inside,
};
