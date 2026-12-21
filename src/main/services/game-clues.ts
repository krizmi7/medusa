/**
 * Medusa — pistas do nome de um jogo adicionado pelo executável (sem lista de jogos: vale para qualquer um).
 *
 * Lê só arquivos da instalação, sem alterar nada, e devolve os nomes candidatos na ordem de confiança:
 *  1. dados da loja na pasta (GOG: goggame-*.info);
 *  2. o nome que o próprio jogo declara no motor (RPG Maker XP/VX/VX Ace: Game.ini; MV/MZ: System.json e
 *     package.json; Unity: app.info; Ren'Py: options.rpy; Unreal: pasta do projeto);
 *  3. o nome que a pessoa deu ao jogo;
 *  4. os dados internos do .exe (ProductName / FileDescription);
 *  5. as pastas da instalação e o nome do .exe.
 * Cada candidato é limpo de versões, idiomas e etiquetas de repack ("V 0.5.9", "PT-BR", "Tradução", "[FitGirl]").
 * Candidatos menos confiáveis (pastas, .exe, nome cortado) só valem com nome igual na loja (strict).
 * Sem Electron nem banco: testado em scripts/medusa/test-identificacao.mjs.
 */
import fs from "node:fs";
import path from "node:path";

export interface NameClue {
  term: string;
  /** De onde veio (aparece no aviso quando o jogo não é achado). */
  source: string;
  /** true = só aceita nome igual na loja, sem aproximação por palavras. */
  strict: boolean;
  /** Pista fraca (pasta, .exe): o jogo achado é conferido com a data do .exe (ver exeBuildTime). */
  weak: boolean;
  /** Só vale se a data do .exe puder conferir o jogo achado (nomes cortados). */
  needsDate?: boolean;
}

const read = (file: string, max = 4 * 1024 * 1024): Buffer | null => {
  try {
    const stat = fs.statSync(file);
    if (!stat.isFile() || stat.size > max) return null;
    return fs.readFileSync(file);
  } catch {
    return null;
  }
};
const list = (dir: string) => {
  try {
    return fs.readdirSync(dir);
  } catch {
    return [];
  }
};
/** Texto em UTF-8; se não for, Shift-JIS (jogos japoneses do RPG Maker) e por fim latin1. */
function decode(data: Buffer): string {
  const text = data.toString("utf8").replace(/^\uFEFF/, "");
  if (!text.includes("\uFFFD")) return text;
  try {
    return new TextDecoder("shift_jis", { fatal: true }).decode(data);
  } catch {
    return data.toString("latin1");
  }
}
const readText = (file: string, max?: number) => {
  const data = read(file, max);
  return data ? decode(data) : null;
};
const findFile = (dir: string, name: string) => list(dir).find((entry) => entry.toLowerCase() === name.toLowerCase());

// ---------------------------------------------------------------------------------------------
// Limpeza
// ---------------------------------------------------------------------------------------------

/** Etiquetas de versão, idioma, tradução e repack que nunca fazem parte do nome na loja. */
const TAGS = [
  /\b(?:v|ver|version|vers[aã]o|build|update|patch|rev)\s*[.\s]?\s*\d+(?:[._]\d+)*[a-z]?\b.*$/i,
  /\b\d+(?:\.\d+){1,3}[a-z]?\b.*$/i,
  /\b(?:pt|pt[-_ ]?br|br|ptbr|eng?|en[-_ ]?us|jp|jpn|esp?|multi\d*|multilang(?:uage)?)\b(?=$|[\s\]\)])/gi,
  /\b(?:tradu[cç][aã]o|traduzido|traduzida|legendado|legendada|dublado|dublada|portugu[eê]s|english|translated|translation|uncensored|censored)\b.*$/i,
  /\b(?:repack|fitgirl|dodi|elamigos|kaos|gog|steamrip|onlinefix|online[-_ ]fix|portable|port[aá]til|crack(?:ed)?|codex|skidrow|plaza|empress|tenoke|rune|flt|razor1911|goldberg|preinstalled|pre[-_ ]installed)\b/gi,
  /\b(?:incl(?:uding)?|with|com)\b.*\b(?:dlcs?|updates?)\b.*$/i,
  /\b(?:all\s+)?dlcs?\b.*$/i,
  /\(\s*(?:19|20)\d\d\s*\)/g,
  /\b(?:windows|win64|win32|linux|macos|mac|osx|x64|x86|64[-_ ]?bit|32[-_ ]?bit)\s*$/i,
];
export function cleanName(raw: string): string {
  let text = String(raw).replace(/\.(exe|lnk)$/i, "").replace(/-(?:win64|wingdk|win32)-shipping$/i, "");
  // Nome de pasta no estilo "Jogo.Nome.v1.2.Incl.DLC": os pontos separam palavras.
  if (!/\s/.test(text) && (text.match(/\./g) ?? []).length >= 2) text = text.replace(/\.(?!\d)|(?<!\d)\./g, " ");
  // Conteúdo entre colchetes/chaves é sempre etiqueta; parênteses só quando são etiqueta (ano, idioma, grupo).
  text = text.replace(/\[[^\]]*\]|\{[^}]*\}/g, " ");
  text = text.replace(/[_]+/g, " ").replace(/\.(?=[A-Za-z])/g, " ").replace(/\s+-\s+(?=\S)/g, " - ");
  for (const tag of TAGS) text = text.replace(tag, " ");
  text = text.replace(/\(\s*\)/g, " ").replace(/\s+/g, " ").replace(/[\s\-–—:,;.+]+$/g, "").replace(/^[\s\-–—:,;.+]+/g, "");
  return text.trim();
}

/** Nomes que não dizem qual é o jogo (do motor, de lançadores, de pastas comuns). */
const GENERIC = new Set([
  "game", "games", "jogo", "jogos", "launcher", "launch", "start", "play", "run", "main", "app", "application", "client", "setup", "install",
  "bin", "bin32", "bin64", "binary", "binaries", "win64", "win32", "x86_64", "amd64", "system", "exe", "build", "builds", "dist", "portable", "x64", "x86", "x86 64", "windows", "windowsnoeditor", "shipping", "release", "retail", "data", "content",
  "common", "steamapps", "steamlibrary", "program files", "program files x86", "torrent", "torrents", "downloads", "download", "desktop",
  "rpg maker", "rpg maker vx", "rpg maker vx ace", "rpg maker mv", "rpg maker mz", "rpg maker xp", "rgss", "rgss player", "game exe",
  "unity", "unity player", "unityplayer", "unrealgame", "unreal engine", "ue4game", "ue5game", "godot", "godot engine", "nw", "nw js", "nwjs",
  "electron", "java", "javaw", "python", "renpy", "ren py", "love", "gamemaker", "game maker", "runner", "yoyo runner", "mkxp", "mkxp z",
  "ruby game scripting system", "rgss player", "rgss1 player", "rgss2 player", "rgss3 player", "rpg maker player", "unity player", "unity engine",
  "bootstrappackagedgame", "bootstrap packaged game", "unreal engine 4", "unreal engine 5", "game launcher", "launcher application",
  "dosbox", "scummvm", "emulator", "default", "new folder", "nova pasta", "jogos torrent", "torrent jogos", "games torrent", "steam", "gog games",
]);
const key = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
export const isGeneric = (text: string) => {
  const k = key(text);
  return !k || k.length < 2 || GENERIC.has(k) || /^\d+$/.test(k) || /^(?:game|jogo)\s*\d*$/.test(k);
};

// ---------------------------------------------------------------------------------------------
// Fontes de pistas
// ---------------------------------------------------------------------------------------------

/** Strings de versão do .exe (VS_VERSIONINFO, UTF-16): ProductName e FileDescription. */
export function exeVersionStrings(file: string): { product: string | null; description: string | null } {
  const result = { product: null as string | null, description: null as string | null };
  let data: Buffer | null = null;
  try {
    const stat = fs.statSync(file);
    if (!stat.isFile()) return result;
    // O recurso de versão fica no fim do arquivo (.rsrc) na prática; arquivos grandes: só os últimos 8 MB.
    const fd = fs.openSync(file, "r");
    try {
      const size = Math.min(stat.size, 64 * 1024 * 1024);
      const start = stat.size > size ? stat.size - 8 * 1024 * 1024 : 0;
      data = Buffer.alloc(stat.size - start);
      fs.readSync(fd, data, 0, data.length, start);
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return result;
  }
  const value = (name: string) => {
    const needle = Buffer.from(name + "\0", "utf16le");
    let at = data!.lastIndexOf(needle);
    while (at >= 0) {
      let i = at + needle.length;
      while (i + 1 < data!.length && data!.readUInt16LE(i) === 0) i += 2;
      let end = i;
      while (end + 1 < data!.length && data!.readUInt16LE(end) !== 0 && end - i < 512) end += 2;
      const text = data!.subarray(i, end).toString("utf16le").trim();
      if (text && /\p{L}/u.test(text) && !/[\u0000-\u001f]/.test(text)) return text;
      at = at > 0 ? data!.lastIndexOf(needle, at - 1) : -1;
    }
    return null;
  };
  result.product = value("ProductName");
  result.description = value("FileDescription");
  return result;
}

/**
 * Quando o .exe foi gerado (cabeçalho PE), ou null quando não dá para confiar nessa data: motores que
 * usam um .exe padrão, igual em todos os jogos (RPG Maker, Unity, Unreal, Godot, NW.js, Ren'Py,
 * GameMaker), ou data fora de 1995..hoje (alguns compiladores gravam outra coisa no lugar).
 */
export function exeBuildTime(file: string | null | undefined): number | null {
  if (!file || !/\.exe$/i.test(file)) return null;
  const dir = path.dirname(file);
  const entries = list(dir).map((entry) => entry.toLowerCase());
  const stub =
    entries.some((entry) => entry === "game.ini" || /^rgss\d*\w*\.dll$/.test(entry) || entry.endsWith("_data") || entry === "unityplayer.dll" ||
      entry.endsWith(".pck") || entry === "nw.dll" || entry === "package.json" || entry === "renpy" || entry === "data.win" || entry === "www") ||
    /[\\/]binaries[\\/]/i.test(file) || list(path.dirname(dir)).some((entry) => entry.toLowerCase() === "engine");
  if (stub) return null;
  try {
    const fd = fs.openSync(file, "r");
    try {
      const head = Buffer.alloc(4096);
      fs.readSync(fd, head, 0, head.length, 0);
      if (head.toString("latin1", 0, 2) !== "MZ") return null;
      const pe = head.readUInt32LE(0x3c);
      if (pe + 12 > head.length || head.toString("latin1", pe, pe + 4) !== "PE\0\0") return null;
      const time = head.readUInt32LE(pe + 8) * 1000;
      return time >= Date.UTC(1995, 0, 1) && time <= Date.now() + 86400000 ? time : null;
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return null;
  }
}

/** Nome que o jogo declara nos arquivos do motor, procurando na pasta do .exe e até 2 acima. */
function engineNames(exeDir: string): { term: string; source: string }[] {
  const found: { term: string; source: string }[] = [];
  const add = (term: string | null | undefined, source: string) => {
    if (term && term.trim()) found.push({ term: term.trim(), source });
  };
  const dirs = [exeDir, path.dirname(exeDir), path.dirname(path.dirname(exeDir))].filter((dir, i, all) => all.indexOf(dir) === i);
  for (const dir of dirs) {
    // GOG
    const gog = list(dir).find((entry) => /^goggame-\d+\.info$/i.test(entry));
    if (gog) {
      try {
        add(JSON.parse(readText(path.join(dir, gog)) ?? "{}").name, "dados da GOG na pasta");
      } catch { /* arquivo quebrado */ }
    }
    // RPG Maker XP / VX / VX Ace (Game.ini → Title=)
    const ini = findFile(dir, "Game.ini");
    if (ini) add(/^\s*Title\s*=\s*(.+?)\s*$/im.exec(readText(path.join(dir, ini)) ?? "")?.[1], "Game.ini do RPG Maker");
    // RPG Maker MV / MZ (data/System.json → gameTitle; package.json → window.title)
    for (const base of [path.join(dir, "www"), dir]) {
      const system = readText(path.join(base, "data", "System.json"), 16 * 1024 * 1024);
      if (system) {
        try {
          add(JSON.parse(system).gameTitle, "System.json do RPG Maker");
        } catch { /* json inválido */ }
      }
    }
    const pkg = readText(path.join(dir, "package.json"));
    if (pkg) {
      try {
        const json = JSON.parse(pkg);
        add(json?.window?.title, "package.json do jogo");
        if (json?.productName) add(json.productName, "package.json do jogo");
      } catch { /* json inválido */ }
    }
    // Ren'Py (game/options.rpy → config.name)
    const options = readText(path.join(dir, "game", "options.rpy"));
    if (options) add(/config\.name\s*=\s*_?\(?\s*["'](.+?)["']/.exec(options)?.[1], "options.rpy do Ren'Py");
  }
  // Unity (<exe>_Data/app.info: empresa e produto)
  for (const entry of list(exeDir)) {
    if (!/_data$/i.test(entry)) continue;
    const info = readText(path.join(exeDir, entry, "app.info"));
    if (info) add(info.split(/\r?\n/)[1], "app.info da Unity");
    add(entry.replace(/_data$/i, ""), "pasta _Data da Unity");
  }
  // Unreal: <Projeto>\Binaries\Win64\<Projeto>-Win64-Shipping.exe → o projeto é a pasta acima de Binaries.
  const parts = exeDir.split(/[\\/]/);
  const binaries = parts.map((part) => part.toLowerCase()).lastIndexOf("binaries");
  if (binaries > 0) add(parts[binaries - 1], "projeto do Unreal");
  return found;
}

export const wordSet = (text: string) => new Set(key(cleanName(text)).split(" ").filter((word) => word.length > 1));
const related = (a: string, b: string) => {
  const other = wordSet(b);
  return [...wordSet(a)].some((word) => word.length >= 3 && [...other].some((w) => w.startsWith(word) || word.startsWith(w)));
};

/**
 * Pastas da instalação: a do .exe e as de cima que têm a ver com ela (uma pasta acima sem relação costuma
 * ser o estúdio ou a biblioteca, não o jogo). Unreal (<Jogo>\<Projeto>\Binaries\Win64): a pasta do jogo
 * é a de cima do projeto.
 */
function folderNames(exeDir: string, exeName: string): string[] {
  const parts = exeDir.split(/[\\/]/);
  const binaries = parts.map((part) => part.toLowerCase()).lastIndexOf("binaries");
  const libraryFolder = (name: string) => /\b(?:jogos|games|torrents?|downloads?|steamlibrary|programas|programs|tmp|temp)\b/i.test(name);
  const usable = (name: string) => !!name && !libraryFolder(name) && !isGeneric(cleanName(name));
  if (binaries > 1) {
    const root = parts[binaries - 2];
    return usable(root) ? [root] : [];
  }
  const names: string[] = [];
  let dir = exeDir;
  for (let i = 0; i < 4 && names.length < 3 && dir !== path.dirname(dir); i++) {
    const name = path.basename(dir);
    if (usable(name) && (!names.length || related(name, names[0]) || related(name, exeName))) names.push(name);
    else if (names.length && usable(name)) break;
    dir = path.dirname(dir);
  }
  return names;
}

/** Inícios do nome que terminam num número de sequência ("Resident Evil 2 Biohazard RE2" → "Resident Evil 2"). */
function sequelPrefixes(term: string): string[] {
  const words = term.split(/\s+/);
  const out: string[] = [];
  words.forEach((word, i) => {
    if (i >= 1 && i < words.length - 1 && /^(?:\d{1,2}|[ivx]{1,4})$/i.test(word)) out.push(words.slice(0, i + 1).join(" "));
  });
  return out;
}

/** Finais de edição que a loja costuma não ter ("Enhanced Edition", "Remastered", "Definitivo"). */
const EDITION_END = /^(?:edition|edição|edicao|remastered|remasterizado|remaster|definitive|definitivo|goty|deluxe|complete|completo|hd|anniversary|enhanced|ultimate|director'?s|cut)$/i;
/** O nome sem os finais de edição, palavra por palavra (nunca tira um número nem deixa menos de 2 palavras). */
function withoutEdition(term: string): string[] {
  const words = term.split(/\s+/);
  if (!EDITION_END.test(words[words.length - 1] ?? "")) return [];
  const out: string[] = [];
  for (let n = words.length - 1; n >= 2; n--) {
    if (/^(?:\d{1,4}|[ivx]{1,4})$/i.test(words[n])) break;
    out.push(words.slice(0, n).join(" "));
  }
  return out;
}

/**
 * Todos os nomes candidatos, limpos, sem repetição e na ordem de confiança. Pistas fortes: dados da loja e
 * do motor na pasta e o nome que a pessoa deu (quando não é só o nome do .exe). Fracas (pasta, .exe e
 * nome sem a edição): só com nome igual na loja e conferidas com a data do .exe.
 */
export function nameClues(game: { title: string; executablePath?: string | null }): NameClue[] {
  const raw: { term: string; source: string; strict: boolean; weak: boolean }[] = [];
  const exe = game.executablePath && path.isAbsolute(game.executablePath) ? game.executablePath : null;
  const exeDir = exe ? path.dirname(exe) : null;
  const exeName = exe ? path.basename(exe).replace(/\.(exe|lnk)$/i, "") : "";
  if (exeDir) for (const item of engineNames(exeDir)) raw.push({ ...item, strict: item.source.startsWith("pasta _Data"), weak: false });
  // Nome dado = nome do .exe: a pessoa não escolheu um nome; vale como pista fraca.
  const typed = !exeName || key(cleanName(game.title)) !== key(cleanName(exeName));
  if (typed) raw.push({ term: game.title, source: "nome do jogo na biblioteca", strict: false, weak: false });
  if (exe && /\.exe$/i.test(exe)) {
    const version = exeVersionStrings(exe);
    if (version.product) raw.push({ term: version.product, source: "dados internos do .exe", strict: true, weak: true });
    if (version.description) raw.push({ term: version.description, source: "dados internos do .exe", strict: true, weak: true });
  }
  if (exeDir) for (const folder of folderNames(exeDir, exeName)) raw.push({ term: folder, source: "pasta do jogo", strict: true, weak: true });
  if (exeName) raw.push({ term: exeName, source: "nome do .exe", strict: true, weak: true });

  const clues: NameClue[] = [];
  const seen = new Set<string>();
  const push = (term: string, source: string, strict: boolean, weak: boolean, needsDate = false) => {
    const clean = cleanName(term);
    const k = key(clean);
    if (isGeneric(clean) || seen.has(k)) return;
    // Pista fraca que é o fim de uma anterior ("downpour" × pasta "Silent Hill Downpour"): a anterior tem o
    // nome da série antes; o fim sozinho acharia outro jogo de nome curto. (O início continua valendo.)
    if (weak && !needsDate) {
      const mine = key(clean).split(" ");
      const endsWithMine = (clue: NameClue) => {
        const other = key(clue.term).split(" ");
        return other.length > mine.length && other.slice(-mine.length).join(" ") === mine.join(" ");
      };
      if (clues.some(endsWithMine)) return;
    }
    seen.add(k);
    clues.push({ term: clean, source, strict, weak, ...(needsDate ? { needsDate } : {}) });
  };
  for (const item of raw) push(item.term, item.source, item.strict, item.weak);
  for (const item of [...clues]) {
    for (const shorter of withoutEdition(item.term)) push(shorter, item.source + " (sem a edição)", true, true);
  }
  for (const item of [...clues]) {
    for (const shorter of sequelPrefixes(item.term)) push(shorter, item.source + " (início)", true, true, true);
  }
  return clues;
}
