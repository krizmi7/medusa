/**
 * Medusa — conquistas pelo save em QUALQUER jogo do RPG Maker (XP, VX, VX Ace, MV, MZ), sem lista por jogo.
 *
 * As conquistas vêm da Steam do próprio jogo (identificado pela Medusa). Cada uma é ligada aos dados
 * instalados pela DESCRIÇÃO em inglês da Steam:
 *  - "Defeat <chefe>": os grupos de inimigos (Troops) com esse nome; a prova é um interruptor que o jogo
 *    liga SÓ no ramo de vitória dessas batalhas (o mesmo núcleo do BLACK SOULS: winEvidence);
 *  - "Obtain/Get/Acquire/Find <item>": o item, arma ou armadura com esse nome; a prova é ter o item
 *    no inventário salvo.
 * Nada é marcado por suposição: conquista sem ligação segura fica de fora, com o motivo.
 * O save é lido nos dois formatos do motor: Marshal do Ruby (XP/VX/VX Ace) e JSON (MV/MZ),
 * procurando os objetos pelo nome da classe (Game_Switches, Game_SelfSwitches, Game_Party).
 * Sem Electron nem banco: testado em scripts/medusa/test-rpgmaker.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { RubyHash, readMarshal, readMarshalSequence, type RubyObject } from "./ruby-marshal";
import { winEvidence, NO_MARK_REASON, SHARED_REASON, type Command, type CommandList, type Evidence } from "./black-souls";
import { lzDecompressBase64 } from "../save-playtime";

export type Engine = "xp" | "vx" | "vxace" | "mv" | "mz";
export type ItemKind = "item" | "weapon" | "armor";
export type AutoEvidence = Evidence | { item: [ItemKind, number] };

export interface SchemaEntry {
  name: string;
  displayName?: string;
  description?: string;
}

export interface GameData {
  engine: Engine;
  lists: CommandList[];
  troops: { id: number; name: string }[];
  items: { kind: ItemKind; id: number; name: string }[];
  fingerprint: string;
}

export interface AutoAnalysis {
  engine: Engine | null;
  evidence: Record<string, AutoEvidence[]>;
  excluded: Record<string, string>;
  details: Record<string, string>;
  fingerprint: string;
  problems: string[];
}

const EXT: Record<"xp" | "vx" | "vxace", string> = { xp: ".rxdata", vx: ".rvdata", vxace: ".rvdata2" };
const list = (dir: string) => {
  try {
    return fs.readdirSync(dir);
  } catch {
    return [];
  }
};

/** Motor e pasta de dados; encrypted = dados empacotados num arquivo criptografado (.rgss3a etc.). */
export function detectEngine(gameDir: string): { engine: Engine | null; dataDir: string | null; encrypted: boolean } {
  const files = list(gameDir).map((name) => name.toLowerCase());
  for (const engine of ["vxace", "vx", "xp"] as const) {
    if (fs.existsSync(path.join(gameDir, "Data", "Troops" + EXT[engine]))) return { engine, dataDir: path.join(gameDir, "Data"), encrypted: false };
  }
  if (files.some((name) => /\.(rgss3a|rgss2a|rgssad)$/.test(name))) return { engine: null, dataDir: null, encrypted: true };
  for (const base of [path.join(gameDir, "www"), gameDir]) {
    if (!fs.existsSync(path.join(base, "data", "Troops.json"))) continue;
    const mz = fs.existsSync(path.join(base, "js", "rmmz_core.js"));
    return { engine: mz ? "mz" : "mv", dataDir: path.join(base, "data"), encrypted: false };
  }
  return { engine: null, dataDir: null, encrypted: false };
}

const readRuby = (file: string) => readMarshal(fs.readFileSync(file));
const readJson = (file: string) => JSON.parse(fs.readFileSync(file, "utf8").replace(/^\uFEFF/, ""));

/** Interruptores exigidos pela condição da página (Ruby: switch1_valid; JSON: switch1Valid). */
function guardsOf(condition: Record<string, unknown> | undefined | null): number[] {
  if (!condition) return [];
  const out: number[] = [];
  if (condition.switch1_valid === true || condition.switch1Valid === true) out.push(Number(condition.switch1_id ?? condition.switch1Id));
  if (condition.switch2_valid === true || condition.switch2Valid === true) out.push(Number(condition.switch2_id ?? condition.switch2Id));
  return out.filter((id) => id > 0);
}

const asCommands = (value: unknown): Command[] =>
  (Array.isArray(value) ? value : []).filter((cmd) => cmd && typeof cmd === "object").map((cmd) => {
    const c = cmd as { code?: unknown; indent?: unknown; parameters?: unknown };
    return { code: Number(c.code), indent: Number(c.indent), parameters: Array.isArray(c.parameters) ? c.parameters : [] };
  });

export function loadGameData(gameDir: string): GameData | { problem: string } {
  const { engine, dataDir, encrypted } = detectEngine(gameDir);
  if (encrypted) return { problem: "Os dados deste jogo estão criptografados, então a Medusa não consegue ligar as conquistas aos eventos dele." };
  if (!engine || !dataDir) return { problem: "Não é um jogo do RPG Maker com dados legíveis." };
  const ruby = engine === "xp" || engine === "vx" || engine === "vxace";
  const ext = ruby ? EXT[engine] : ".json";
  const read = (name: string) => (ruby ? readRuby(path.join(dataDir, name + ext)) : readJson(path.join(dataDir, name + ext)));
  const lists: CommandList[] = [];
  const names = list(dataDir).filter((name) => new RegExp(`^Map\\d{3}\\${ext}$`, "i").test(name)).sort();
  for (const name of names) {
    const map = Number(/\d+/.exec(name)![0]);
    const data = (ruby ? readRuby(path.join(dataDir, name)) : readJson(path.join(dataDir, name))) as Record<string, unknown>;
    const events: [unknown, unknown][] = data.events instanceof RubyHash ? data.events.entries
      : Array.isArray(data.events) ? data.events.map((event, i) => [i, event]) : [];
    for (const [id, event] of events) {
      if (!event) continue;
      for (const page of ((event as RubyObject).pages as Record<string, unknown>[]) ?? []) {
        const condition = (page.condition ?? page.conditions) as Record<string, unknown> | undefined;
        lists.push({ map, event: Number(id), list: asCommands(page.list), guards: guardsOf(condition) });
      }
    }
  }
  const common = read("CommonEvents") as ({ id?: unknown; list?: unknown } | null)[];
  for (const event of common ?? []) if (event) lists.push({ map: 0, event: Number(event.id), list: asCommands(event.list), guards: null });
  const troops: GameData["troops"] = [];
  for (const troop of (read("Troops") as ({ id?: unknown; name?: unknown; pages?: unknown } | null)[]) ?? []) {
    if (!troop) continue;
    troops.push({ id: Number(troop.id), name: String(troop.name ?? "") });
    for (const page of (troop.pages as { list?: unknown }[]) ?? []) lists.push({ map: -1, event: Number(troop.id), list: asCommands(page.list), guards: null });
  }
  const items: GameData["items"] = [];
  for (const [kind, file] of [["item", "Items"], ["weapon", "Weapons"], ["armor", "Armors"]] as const) {
    try {
      for (const entry of (read(file) as ({ id?: unknown; name?: unknown } | null)[]) ?? []) {
        if (entry && String(entry.name ?? "").trim()) items.push({ kind, id: Number(entry.id), name: String(entry.name) });
      }
    } catch { /* sem o arquivo */ }
  }
  const fingerprint = list(dataDir).filter((name) => name.toLowerCase().endsWith(ext)).sort().map((name) => {
    const stat = fs.statSync(path.join(dataDir, name));
    return `${name}:${stat.size}:${Math.round(stat.mtimeMs)}`;
  }).join("|");
  return { engine, lists, troops, items, fingerprint };
}

// ---------------------------------------------------------------------------------------------
// Ligação conquista ↔ dados do jogo (pela descrição em inglês da Steam)
// ---------------------------------------------------------------------------------------------

const norm = (text: string) => text.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
  .replace(/\*\s*\d+/g, " ").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
/** "Corpse Thief Hare, Corpse Carrier Burke" e "Hansel and Gretel" viram conjuntos de nomes. */
const members = (text: string) => new Set(text.split(/,|、|&|\band\b|\be\b/i).map(norm).filter(Boolean));
const sameSet = (a: Set<string>, b: Set<string>) => a.size === b.size && [...a].every((x) => b.has(x));
const bracket = (text: string) => /[[【「『(]\s*([^\]】」』)]+?)\s*[\]】」』)]/.exec(text)?.[1] ?? null;

const DEFEAT = /^\s*(?:defeat|kill|beat|slay|destroy|vanquish|overcome)\s+(?:the\s+)?(.+?)[.!]?\s*$/i;
const OBTAIN = /^\s*(?:obtain|get|acquire|find|collect|receive|earn)\s+(?:the\s+|a\s+|an\s+)?(.+?)[.!]?\s*$/i;

/** Conquista → grupos de inimigos ("Defeat X", ou o nome da conquista igual ao do grupo). */
export function bossMapping(schema: SchemaEntry[], troops: GameData["troops"]) {
  const mapping: Record<string, number[]> = {};
  const named = troops.filter((troop) => norm(troop.name));
  for (const entry of schema) {
    const target = DEFEAT.exec(entry.description ?? "")?.[1];
    // Pelo nome da conquista só quando a Steam não dá descrição (conquista escondida): "Slime" com uma
    // descrição como "Ganhe 100 moedas" não é derrotar o grupo "Slime".
    const byName = !target && !norm(entry.description ?? "") ? entry.displayName : null;
    const wanted = [target, byName].filter((x): x is string => !!x && !!norm(x));
    for (const text of wanted) {
      const set = members(text);
      const ids = named.filter((troop) => sameSet(members(troop.name), set) || norm(troop.name) === norm(text)).map((troop) => troop.id);
      if (ids.length) {
        mapping[entry.name] = ids;
        break;
      }
    }
  }
  return mapping;
}

/** Conquista → itens ("Obtain X": nome igual, ou o mesmo nome entre colchetes: "Fairy Tale [Bluebeard]"). */
export function itemMapping(schema: SchemaEntry[], items: GameData["items"]) {
  const mapping: Record<string, { kind: ItemKind; id: number }[]> = {};
  for (const entry of schema) {
    const target = OBTAIN.exec(entry.description ?? "")?.[1];
    if (!target) continue;
    const raw = bracket(target);
    const inner = raw && norm(raw) ? raw : null; // "[      ]" (nome escondido) não identifica nada
    const found = items.filter((item) => norm(item.name) === norm(target) ||
      (!!inner && !!bracket(item.name) && norm(bracket(item.name)!) === norm(inner)));
    // Muitos itens com o mesmo nome (genérico demais): não é prova.
    if (found.length && found.length <= 3) mapping[entry.name] = found.map(({ kind, id }) => ({ kind, id }));
  }
  return mapping;
}

/** Data e tamanho dos arquivos de dados (barato): se mudar, o jogo foi atualizado e a análise é refeita. */
export function dataFingerprintOf(gameDir: string): string {
  const { engine, dataDir } = detectEngine(gameDir);
  if (!engine || !dataDir) return "";
  const ext = engine === "mv" || engine === "mz" ? ".json" : EXT[engine];
  return list(dataDir).filter((name) => name.toLowerCase().endsWith(ext)).sort().map((name) => {
    try {
      const stat = fs.statSync(path.join(dataDir, name));
      return `${name}:${stat.size}:${Math.round(stat.mtimeMs)}`;
    } catch {
      return name;
    }
  }).join("|");
}

export function analyzeRpgMaker(gameDir: string, schema: SchemaEntry[]): AutoAnalysis {
  const result: AutoAnalysis = { engine: null, evidence: {}, excluded: {}, details: {}, fingerprint: "", problems: [] };
  let data: GameData | { problem: string };
  try {
    data = loadGameData(gameDir);
  } catch (error) {
    result.problems.push(`Não foi possível ler os dados do jogo: ${error instanceof Error ? error.message : String(error)}`);
    return result;
  }
  if ("problem" in data) {
    result.problems.push(data.problem);
    return result;
  }
  result.engine = data.engine;
  result.fingerprint = data.fingerprint;
  const troopName = new Map(data.troops.map((troop) => [troop.id, troop.name]));
  const bosses = winEvidence(data.lists, bossMapping(schema, data.troops), troopName);
  Object.assign(result.evidence, bosses.evidence);
  Object.assign(result.excluded, bosses.excluded);
  Object.assign(result.details, bosses.details);
  for (const [api, found] of Object.entries(itemMapping(schema, data.items))) {
    if (result.evidence[api]) continue;
    result.evidence[api] = found.map(({ kind, id }) => ({ item: [kind, id] as [ItemKind, number] }));
    delete result.excluded[api];
  }
  for (const entry of schema) {
    if (result.evidence[entry.name] || result.excluded[entry.name]) continue;
    result.excluded[entry.name] = "A Medusa não achou nos dados do jogo o que essa conquista pede, então o save não pode comprovar.";
  }
  return result;
}

// ---------------------------------------------------------------------------------------------
// Save (Ruby ou JSON): interruptores, interruptores locais e inventário
// ---------------------------------------------------------------------------------------------

export interface SaveState {
  switchOn(id: number): boolean;
  selfOn(map: number, event: number, letter: string): boolean;
  has(kind: ItemKind, id: number): boolean;
}

function findByClass(root: unknown, classes: string[], classOf: (value: Record<string, unknown>) => string | undefined) {
  const found: Record<string, Record<string, unknown>> = {};
  const seen = new Set<unknown>();
  const visit = (value: unknown, depth: number) => {
    if (depth > 12 || !value || typeof value !== "object" || seen.has(value) || value instanceof Uint8Array) return;
    seen.add(value);
    const cls = classOf(value as Record<string, unknown>);
    if (cls && classes.includes(cls) && !found[cls]) found[cls] = value as Record<string, unknown>;
    if (value instanceof RubyHash) for (const [, v] of value.entries) visit(v, depth + 1);
    else for (const v of Array.isArray(value) ? value : Object.values(value)) visit(v, depth + 1);
  };
  visit(root, 0);
  return found;
}

const count = (container: unknown, id: number): number => {
  if (container instanceof RubyHash) return Number(container.get(id) ?? 0);
  if (container && typeof container === "object") return Number((container as Record<string, unknown>)[String(id)] ?? 0);
  return 0;
};

/** Estado do save, ou erro se o arquivo não é um save legível do RPG Maker. */
export function readSave(name: string, data: Buffer): SaveState {
  const lower = name.toLowerCase();
  const classes = ["Game_Switches", "Game_SelfSwitches", "Game_Party"];
  let found: Record<string, Record<string, unknown>>;
  let json = false;
  if (/\.(rvdata2|rvdata|rxdata)$/.test(lower)) {
    found = findByClass(readMarshalSequence(data, 16), classes, (value) => (value as RubyObject).__class);
  } else if (/\.(rpgsave|rmmzsave)$/.test(lower)) {
    const text = lower.endsWith(".rmmzsave") ? zlib.inflateSync(data).toString("utf8") : lzDecompressBase64(data.toString("latin1"));
    if (!text) throw Error("save vazio");
    found = findByClass(JSON.parse(text), classes, (value) => (typeof value["@"] === "string" ? (value["@"] as string) : undefined));
    json = true;
  } else throw Error("formato desconhecido");
  const switches = found.Game_Switches?.[json ? "_data" : "data"];
  const selfs = found.Game_SelfSwitches?.[json ? "_data" : "data"];
  const party = found.Game_Party;
  if (!Array.isArray(switches)) throw Error("save sem interruptores");
  return {
    switchOn: (id) => switches[id] === true,
    selfOn: (map, event, letter) =>
      selfs instanceof RubyHash ? selfs.get([map, event, letter]) === true
        : !!selfs && typeof selfs === "object" && (selfs as Record<string, unknown>)[`${map},${event},${letter}`] === true,
    has: (kind, id) => !!party && count(party[(json ? "_" : "") + (kind + "s")], id) > 0,
  };
}

/** Conquistas comprovadas por um save. */
export function provenBy(state: SaveState, evidence: Record<string, AutoEvidence[]>) {
  const proven: string[] = [];
  for (const [api, proofs] of Object.entries(evidence)) {
    const ok = proofs.some((proof) => {
      if ("item" in proof) return state.has(proof.item[0], proof.item[1]);
      if ("self" in proof) return state.selfOn(proof.self[0], proof.self[1], proof.self[2]);
      if (!state.switchOn(proof.switch)) return false;
      return (proof.unless ?? []).every((group) => group.some((id) => !state.switchOn(id)));
    });
    if (ok) proven.push(api);
  }
  return proven;
}

export { NO_MARK_REASON, SHARED_REASON };
