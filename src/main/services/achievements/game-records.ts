/**
 * Medusa — conquistas que o PRÓPRIO JOGO grava no PC, em qualquer jogo, sem lista por jogo.
 *
 * Sem a Steam (ou o GOG Galaxy) rodando, a maioria dos jogos não guarda conquista nenhuma. Mas muitos
 * têm um registro próprio (para funcionar sem a loja): Ren'Py grava no arquivo "persistent", Unity
 * costuma gravar no registro do Windows (PlayerPrefs), e muitos jogos gravam em JSON/INI/XML no save.
 * Aqui a Medusa procura, nesses lugares, os NOMES INTERNOS EXATOS das conquistas da Steam do jogo.
 *
 * Regras para nunca marcar por suposição:
 *  - só vale o nome interno exato da Steam (sem diferença de maiúsculas, "_" ou "-");
 *  - o lugar onde ele aparece precisa citar pelo menos DOIS nomes de conquista do jogo (ou seja, é um
 *    registro de conquistas, não uma variável qualquer com o mesmo nome);
 *  - o valor precisa dizer "feita" (true, 1, data de desbloqueio, ou estar numa lista de desbloqueadas).
 * Arquivos binários/criptografados são ignorados. Sem Electron: testado em scripts/medusa/test-registros.mjs.
 */
import zlib from "node:zlib";

export interface RecordScan {
  /** Conquistas marcadas como feitas, com onde foi visto. */
  unlocked: Map<string, string>;
  /** Conquistas citadas (feitas ou não) em registros válidos. */
  seen: Set<string>;
}

const keyOf = (text: string) => text.normalize("NFKD").toLowerCase().replace(/[^a-z0-9]/g, "");
const UNLOCK_WORDS = /unlock|achiev|earned|trophy|trophies|complete|obtained|got|granted|desbloq/i;
const STATE_KEYS = /^(unlocked|achieved|isunlocked|isachieved|earned|granted|completed|done|state|value|status)$/i;

/** Data entre 2000 e daqui a um ano, em segundos ou milissegundos. */
function isTimestamp(n: number) {
  const ms = n < 1e11 ? n * 1000 : n;
  return ms >= Date.UTC(2000, 0, 1) && ms <= Date.now() + 365 * 24 * 3600 * 1000;
}
/** Nome que não aparece por acaso num save: tem separador, maiúsculas no meio ou é comprido. */
const distinctive = (api: string) => /[_\-.]/.test(api) || /[a-z][A-Z]/.test(api) || keyOf(api).length >= 10;

function truthy(value: unknown): boolean | null {
  if (value === true) return true;
  if (value === false || value === null) return false;
  // Contador (ex.: "KILLS_100": 57) não é "feita": só 1 ou uma data de desbloqueio contam.
  if (typeof value === "number") return value === 1 ? true : value === 0 ? false : isTimestamp(value) ? true : null;
  if (typeof value === "string") {
    const v = value.trim().toLowerCase();
    if (/^(1|true|yes|unlocked|achieved|done)$/.test(v)) return true;
    if (/^(0|false|no|locked|)$/.test(v)) return false;
    if (/^\d{9,13}$/.test(v)) return isTimestamp(Number(v)) ? true : null; // data de desbloqueio
    return null;
  }
  if (value && typeof value === "object" && !Array.isArray(value)) {
    for (const [k, v] of Object.entries(value)) if (STATE_KEYS.test(k)) return truthy(v);
    return null;
  }
  return null;
}

class Collector {
  unlocked = new Map<string, string>();
  seen = new Set<string>();
  constructor(private readonly names: Map<string, string>) {}
  get total() {
    return new Set(this.names.values()).size;
  }
  match(text: string) {
    return this.names.get(keyOf(text)) ?? null;
  }
  /**
   * Um "registro" com as entradas achadas. Conta se citar dois ou mais nomes de conquista; ou se for
   * claramente um lugar de conquistas (chave "achievements", "unlocked"...); ou um nome só, mas que
   * não aparece por acaso (ACH_BOSS_1, KilledTheKing). Um "win": true solto não conta.
   */
  commit(entries: { api: string; done: boolean | null }[], where: string, container = false) {
    const distinct = new Set(entries.map((e) => e.api));
    if (!distinct.size) return;
    if (distinct.size < 2 && !container && !distinctive([...distinct][0])) return;
    for (const { api, done } of entries) {
      this.seen.add(api);
      if (done && !this.unlocked.has(api)) this.unlocked.set(api, where);
    }
  }
}

function walkJson(value: unknown, c: Collector, where: string, keyPath: string, depth = 0) {
  if (depth > 40 || !value || typeof value !== "object") return;
  const entries: { api: string; done: boolean | null; plain?: boolean }[] = [];
  if (Array.isArray(value)) {
    const own = keyPath.split(".").pop() ?? "";
    for (const item of value) {
      if (typeof item === "string") {
        const api = c.match(item);
        if (api) entries.push({ api, done: null, plain: true });
      } else if (item && typeof item === "object" && !Array.isArray(item)) {
        const record = item as Record<string, unknown>;
        const idKey = Object.keys(record).find((k) => /^(name|id|apiname|api_name|key|achievement|achievementid|achievement_id)$/i.test(k));
        const api = idKey && typeof record[idKey] === "string" ? c.match(record[idKey] as string) : null;
        if (api) {
          const state = truthy(record);
          entries.push({ api, done: state, plain: state === null });
        }
      }
    }
    // Lista de nomes: é a lista de FEITAS se a chave diz isso ("unlocked", "earned"...). Se a chave só
    // diz "achievements", vale também, a não ser que traga quase todas as conquistas do jogo (aí é a
    // lista de definições, não o progresso).
    const explicit = /unlock|earned|obtained|granted|achieved|completed|desbloq|^got/i.test(own);
    const generic = /achiev|trophy|trophies|conquist/i.test(own) && new Set(entries.map((e) => e.api)).size < c.total * 0.9;
    for (const entry of entries) if (entry.plain) entry.done = explicit || generic ? true : null;
  } else {
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      const api = c.match(k);
      if (api) entries.push({ api, done: truthy(v) });
    }
  }
  c.commit(entries, where, UNLOCK_WORDS.test(keyPath.split(".").pop() ?? ""));
  for (const [k, v] of Array.isArray(value) ? value.map((v, i) => [String(i), v] as const) : Object.entries(value)) {
    walkJson(v, c, where, `${keyPath}.${k}`, depth + 1);
  }
}

/** INI / "nome = valor" / XML simples. */
function scanText(text: string, c: Collector, where: string) {
  const entries: { api: string; done: boolean | null }[] = [];
  // nome = 1 / nome: true
  for (const m of text.matchAll(/^[ \t]*"?([A-Za-z0-9_.\- ]{3,80})"?[ \t]*[=:][ \t]*"?([^\r\n",;]*)/gm)) {
    const api = c.match(m[1]);
    if (api) entries.push({ api, done: truthy(m[2]) });
  }
  // [nome] seguido de Achieved=1 / unlocked=true (estilo dos emuladores)
  for (const m of text.matchAll(/^\[([^\]\r\n]{3,80})\]\s*([\s\S]*?)(?=^\[|$(?![\s\S]))/gm)) {
    const api = c.match(m[1]);
    if (!api) continue;
    const state = /^\s*(achieved|unlocked|earned|state)\s*=\s*(\S+)/im.exec(m[2]);
    entries.push({ api, done: state ? truthy(state[2]) : null });
  }
  // <nome>true</nome> ou <x name="nome" unlocked="true">
  for (const m of text.matchAll(/<([A-Za-z_][\w.\-]{2,80})>\s*([^<]{0,40})<\/\1>/g)) {
    const api = c.match(m[1]);
    if (api) entries.push({ api, done: truthy(m[2]) });
  }
  for (const m of text.matchAll(/<\w+[^>]*?\b(?:name|id|key)="([^"]{3,80})"([^>]*)>/g)) {
    const api = c.match(m[1]);
    if (!api) continue;
    const state = /\b(?:unlocked|achieved|value|state)="([^"]*)"/i.exec(m[2]);
    entries.push({ api, done: state ? truthy(state[1]) : null });
  }
  c.commit(entries, where);
}

function decodeText(data: Buffer): string | null {
  if (data.length >= 2 && data[0] === 0xff && data[1] === 0xfe) return data.subarray(2).toString("utf16le");
  const sample = data.subarray(0, 4096);
  let bad = 0;
  for (const byte of sample) if (byte === 0 || (byte < 9) || (byte > 13 && byte < 32)) bad++;
  if (bad > sample.length * 0.02) {
    // UTF-16 sem BOM: metade dos bytes zero, a outra metade texto
    let zeros = 0;
    for (let i = 1; i < sample.length; i += 2) if (sample[i] === 0) zeros++;
    return zeros > sample.length * 0.4 ? data.toString("utf16le") : null;
  }
  return data.toString("utf8").replace(/^\uFEFF/, "");
}

// ---------------------------------------------------------------------------------------------
// Ren'Py: o arquivo "persistent" é um pickle do Python comprimido com zlib.
// ---------------------------------------------------------------------------------------------

type Py = unknown;
interface PyObject { __class: string; args?: Py[]; state?: Py }

/** Leitor mínimo de pickle (protocolos 0 a 5): só monta dados, nunca executa nada. */
export function readPickle(buf: Buffer): Py {
  const stack: Py[] = [];
  const marks: number[] = [];
  const memo = new Map<number, Py>();
  let i = 0;
  const u8 = () => buf[i++];
  const u16 = () => { const v = buf.readUInt16LE(i); i += 2; return v; };
  const u32 = () => { const v = buf.readUInt32LE(i); i += 4; return v; };
  const i32 = () => { const v = buf.readInt32LE(i); i += 4; return v; };
  const bytes = (n: number) => { const v = buf.subarray(i, i + n); i += n; return v; };
  const line = () => { const end = buf.indexOf(0x0a, i); const v = buf.subarray(i, end).toString("latin1"); i = end + 1; return v; };
  const popMark = () => { const m = marks.pop()!; return stack.splice(m); };
  const setItem = (obj: Py, k: Py, v: Py) => {
    if (obj instanceof Map) obj.set(k, v);
    else if (obj && typeof obj === "object" && "__class" in obj) {
      const o = obj as PyObject;
      if (!(o.state instanceof Map)) o.state = new Map();
      (o.state as Map<Py, Py>).set(k, v);
    }
  };
  const add = (obj: Py, items: Py[]) => {
    if (Array.isArray(obj)) obj.push(...items);
    else if (obj instanceof Set) items.forEach((x) => obj.add(x));
    else if (obj && typeof obj === "object" && "__class" in obj) {
      const o = obj as PyObject;
      o.args = [...(o.args ?? []), ...items];
    }
  };
  const call = (cls: Py, args: Py): Py => {
    const name = cls && typeof cls === "object" && "__class" in cls ? (cls as PyObject).__class : String(cls);
    const list = Array.isArray(args) ? args : [];
    if (/(^|\.)(set|frozenset)$/.test(name)) return new Set(Array.isArray(list[0]) ? list[0] : list[0] instanceof Set ? [...list[0]] : []);
    return { __class: name, args: list } as PyObject;
  };
  for (let steps = 0; i < buf.length && steps < 5_000_000; steps++) {
    const op = String.fromCharCode(u8());
    switch (op) {
      case "\x80": u8(); break; // PROTO
      case "\x95": i += 8; break; // FRAME
      case ".": return stack.pop();
      case "(": marks.push(stack.length); break;
      case "0": stack.pop(); break;
      case "1": popMark(); break;
      case "2": stack.push(stack[stack.length - 1]); break;
      case "N": stack.push(null); break;
      case "\x88": stack.push(true); break;
      case "\x89": stack.push(false); break;
      case "J": stack.push(i32()); break;
      case "K": stack.push(u8()); break;
      case "M": stack.push(u16()); break;
      case "\x8a": { const n = u8(); stack.push(n ? Number(bytes(n).readIntLE(0, Math.min(n, 6))) : 0); break; }
      case "\x8b": { const n = u32(); bytes(n); stack.push(0); break; }
      case "G": { const v = buf.readDoubleBE(i); i += 8; stack.push(v); break; }
      case "I": { const t = line(); stack.push(t === "01" ? true : t === "00" ? false : Number(t)); break; }
      case "L": stack.push(Number(line().replace(/L$/, ""))); break;
      case "F": stack.push(Number(line())); break;
      case "S": stack.push(line().replace(/^['"]|['"]$/g, "")); break;
      case "V": stack.push(line()); break;
      case "U": stack.push(bytes(u8()).toString("latin1")); break;
      case "T": stack.push(bytes(u32()).toString("latin1")); break;
      case "\x8c": stack.push(bytes(u8()).toString("utf8")); break;
      case "X": stack.push(bytes(u32()).toString("utf8")); break;
      case "\x8d": { const n = Number(buf.readBigUInt64LE(i)); i += 8; stack.push(bytes(n).toString("utf8")); break; }
      case "C": stack.push(Buffer.from(bytes(u8()))); break;
      case "B": stack.push(Buffer.from(bytes(u32()))); break;
      case "\x8e": { const n = Number(buf.readBigUInt64LE(i)); i += 8; stack.push(Buffer.from(bytes(n))); break; }
      case "\x96": { const n = Number(buf.readBigUInt64LE(i)); i += 8; stack.push(Buffer.from(bytes(n))); break; }
      case "}": stack.push(new Map()); break;
      case "]": stack.push([]); break;
      case ")": stack.push([]); break;
      case "\x8f": stack.push(new Set()); break;
      case "d": { const items = popMark(); const m = new Map(); for (let k = 0; k < items.length; k += 2) m.set(items[k], items[k + 1]); stack.push(m); break; }
      case "l": stack.push(popMark()); break;
      case "t": stack.push(popMark()); break;
      case "\x85": stack.push([stack.pop()]); break;
      case "\x86": { const b = stack.pop(); const a = stack.pop(); stack.push([a, b]); break; }
      case "\x87": { const c3 = stack.pop(); const b = stack.pop(); const a = stack.pop(); stack.push([a, b, c3]); break; }
      case "\x91": stack.push(new Set(popMark())); break;
      case "\x90": { const items = popMark(); add(stack[stack.length - 1], items); break; }
      case "a": { const v = stack.pop(); add(stack[stack.length - 1], [v]); break; }
      case "e": { const items = popMark(); add(stack[stack.length - 1], items); break; }
      case "s": { const v = stack.pop(); const k = stack.pop(); setItem(stack[stack.length - 1], k, v); break; }
      case "u": { const items = popMark(); for (let k = 0; k < items.length; k += 2) setItem(stack[stack.length - 1], items[k], items[k + 1]); break; }
      case "c": { const mod = line(); const name = line(); stack.push({ __class: `${mod}.${name}` } as PyObject); break; }
      case "\x93": { const name = stack.pop(); const mod = stack.pop(); stack.push({ __class: `${mod}.${name}` } as PyObject); break; }
      case "R": { const args = stack.pop(); const cls = stack.pop(); stack.push(call(cls, args)); break; }
      case "\x81": { const args = stack.pop(); const cls = stack.pop(); stack.push(call(cls, args)); break; }
      case "\x92": { stack.pop(); const args = stack.pop(); const cls = stack.pop(); stack.push(call(cls, args)); break; }
      case "o": { const items = popMark(); stack.push(call(items[0], items.slice(1))); break; }
      case "i": { const mod = line(); const name = line(); const items = popMark(); stack.push(call({ __class: `${mod}.${name}` }, items)); break; }
      case "b": {
        const state = stack.pop();
        const obj = stack[stack.length - 1];
        if (obj instanceof Set && Array.isArray(state)) state.forEach((x) => obj.add(x));
        else if (obj && typeof obj === "object" && "__class" in obj) {
          const o = obj as PyObject;
          const parts = Array.isArray(state) ? state : [state];
          for (const part of parts) {
            if (part instanceof Map) {
              if (!(o.state instanceof Map)) o.state = new Map();
              for (const [k, v] of part) (o.state as Map<Py, Py>).set(k, v);
            }
          }
        }
        break;
      }
      case "q": memo.set(u8(), stack[stack.length - 1]); break;
      case "r": memo.set(u32(), stack[stack.length - 1]); break;
      case "\x94": memo.set(memo.size, stack[stack.length - 1]); break;
      case "p": memo.set(Number(line()), stack[stack.length - 1]); break;
      case "h": stack.push(memo.get(u8())); break;
      case "j": stack.push(memo.get(u32())); break;
      case "g": stack.push(memo.get(Number(line()))); break;
      default: throw Error(`pickle: opcode desconhecido 0x${op.charCodeAt(0).toString(16)}`);
    }
  }
  throw Error("pickle sem fim");
}

/** Todos os textos dentro de um valor do pickle (conjuntos, listas, objetos, chaves de dicionário). */
function stringsIn(value: Py, out: string[] = [], depth = 0): string[] {
  if (depth > 20) return out;
  if (typeof value === "string") out.push(value);
  else if (Array.isArray(value) || value instanceof Set) for (const x of value) stringsIn(x, out, depth + 1);
  else if (value instanceof Map) for (const [k, v] of value) { stringsIn(k, out, depth + 1); if (typeof v !== "string") stringsIn(v, out, depth + 1); }
  else if (value && typeof value === "object") { const o = value as PyObject; stringsIn(o.args, out, depth + 1); stringsIn(o.state, out, depth + 1); }
  return out;
}
function findKey(value: Py, key: string, depth = 0): Py | undefined {
  if (depth > 8 || !value || typeof value !== "object") return undefined;
  if (value instanceof Map) {
    if (value.has(key)) return value.get(key);
    for (const v of value.values()) { const found = findKey(v, key, depth + 1); if (found !== undefined) return found; }
    return undefined;
  }
  if (Array.isArray(value)) { for (const v of value) { const found = findKey(v, key, depth + 1); if (found !== undefined) return found; } return undefined; }
  const o = value as PyObject;
  return findKey(o.state, key, depth + 1) ?? findKey(o.args, key, depth + 1);
}

/** Conquistas concedidas no arquivo "persistent" do Ren'Py (achievement.grant grava em persistent._achievements). */
export function renpyAchievements(data: Buffer): string[] | null {
  let raw: Buffer;
  try {
    raw = zlib.inflateSync(data);
  } catch {
    return null;
  }
  const root = readPickle(raw);
  const granted = findKey(root, "_achievements");
  return granted === undefined ? [] : stringsIn(granted);
}

// ---------------------------------------------------------------------------------------------

/** Lê um arquivo do jogo procurando o registro de conquistas dele. */
export function scanFile(name: string, data: Buffer, apiNames: string[], into?: RecordScan): RecordScan {
  const names = new Map(apiNames.filter((n) => keyOf(n).length >= 3).map((n) => [keyOf(n), n] as [string, string]));
  const c = new Collector(names);
  const base = name.split(/[\\/]/).pop() ?? name;
  if (data.length <= 16 * 1024 * 1024) {
    if (/^persistent$/i.test(base)) {
      // Ren'Py: o próprio motor registra as conquistas concedidas.
      try {
        const granted = renpyAchievements(data);
        if (granted) {
          for (const item of granted) {
            const api = c.match(item);
            if (api) {
              c.seen.add(api);
              if (!c.unlocked.has(api)) c.unlocked.set(api, `${base} (Ren'Py)`);
            }
          }
        }
      } catch { /* pickle diferente: ignora */ }
    } else {
      const text = decodeText(data);
      if (text) {
        const trimmed = text.trim();
        if (/^[{[]/.test(trimmed)) {
          try {
            walkJson(JSON.parse(trimmed), c, base, "");
          } catch {
            scanText(text, c, base);
          }
        } else scanText(text, c, base);
      }
    }
  }
  const result = into ?? { unlocked: new Map(), seen: new Set() };
  for (const [k, v] of c.unlocked) if (!result.unlocked.has(k)) result.unlocked.set(k, v);
  for (const k of c.seen) result.seen.add(k);
  return result;
}

// ---------------------------------------------------------------------------------------------
// Unity PlayerPrefs no registro: HKCU\Software\<Empresa>\<Produto>, nomes "Chave_h<hash djb2>".
// ---------------------------------------------------------------------------------------------

export function playerPrefsHash(name: string) {
  let hash = 5381;
  for (const ch of name) hash = ((Math.imul(hash, 33) >>> 0) ^ ch.charCodeAt(0)) >>> 0;
  return `${name}_h${hash}`;
}

/** Saída do "reg query" (REG_DWORD 0x1 / REG_BINARY com texto UTF-8) → conquistas. */
export function scanPlayerPrefs(regOutput: string, apiNames: string[], where: string, into?: RecordScan): RecordScan {
  const names = new Map(apiNames.filter((n) => keyOf(n).length >= 3).map((n) => [keyOf(n), n] as [string, string]));
  const c = new Collector(names);
  const entries: { api: string; done: boolean | null }[] = [];
  for (const m of regOutput.matchAll(/^\s+(.+?)_h(\d+)\s+(REG_DWORD|REG_BINARY|REG_SZ|REG_QWORD)\s+(\S*)\s*$/gm)) {
    const [, key, hash, type, value] = m;
    if (playerPrefsHash(key) !== `${key}_h${hash}`) continue;
    const api = c.match(key);
    let text: string | null = null;
    if (type === "REG_BINARY") {
      text = Buffer.from(value.replace(/[^0-9a-f]/gi, ""), "hex").toString("utf8").replace(/\0+$/, "");
    }
    if (api) {
      entries.push({ api, done: type === "REG_DWORD" || type === "REG_QWORD" ? truthy(parseInt(value, 16)) : truthy(text ?? value) });
    } else if (text && /^[{[]/.test(text.trim())) {
      // Um valor com o registro de conquistas inteiro em JSON.
      try {
        walkJson(JSON.parse(text.trim()), c, `${where}\\${key}`, key);
      } catch { /* não é JSON */ }
    }
  }
  c.commit(entries, where);
  const result = into ?? { unlocked: new Map(), seen: new Set() };
  for (const [k, v] of c.unlocked) if (!result.unlocked.has(k)) result.unlocked.set(k, v);
  for (const k of c.seen) result.seen.add(k);
  return result;
}
