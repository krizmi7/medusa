// Hydra Livre — identificação de jogos a partir dos títulos das fontes (formato Hydra Library).
//
// Baseado na abordagem do Hydra Launcher (MIT, Copyright (c) 2024 Los Broxas — https://github.com/hydralauncher/hydra):
//   • src/shared/index.ts → formatName / removeSpecialEditionFromName (normalização de nomes);
//   • src/renderer/src/workers/download-sources.worker.ts (v3.0–v3.4) → formatRepackName e o casamento
//     título do repack × lista de jogos da Steam, feito localmente.
// O Hydra casa por "o título começa com o nome do jogo" (startsWith) e aceita TODOS os prefixos — por isso
// "Grand Theft Auto V" também virava "Grand Theft Auto". Aqui o título é decomposto (nome, apelidos,
// edição, versão, extras) e só o candidato mais completo que bate EXATAMENTE com um nome da loja vence.
// Veja libre/THIRD-PARTY-HYDRA.txt para a licença e os créditos.

// Mapa de acentos/ligaduras (equivalente ao charMap do Hydra, ampliado via NFKD).
const LIGATURES = { "æ": "ae", "œ": "oe", "ß": "ss", "ø": "o", "đ": "d", "ł": "l", "þ": "th" };
const ROMAN = { ii: "2", iii: "3", iv: "4", v: "5", vi: "6", vii: "7", viii: "8", ix: "9", xi: "11", xii: "12", xiii: "13", xiv: "14", xv: "15", xvi: "16" };

/** Uniformiza aspas, travessões e espaços (os títulos das fontes misturam tipografias). */
function tidy(raw) {
  return String(raw ?? "")
    .replace(/[  -​ ]/g, " ")
    .replace(/[‘’‛´`]/g, "'")
    .replace(/[“”„]/g, '"')
    .replace(/[‐-―−]/g, "-")
    .replace(/™|®|©/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * Chave de comparação (como o formatName do Hydra): minúsculas, sem acentos, sem símbolos, "&"→"and",
 * apóstrofo removido ("Baldur's"→"baldurs"), numerais romanos isolados → arábicos ("IV"→"4").
 */
function key(raw) {
  return keyImpl(raw);
}
function jsKey(raw) {
  let s = tidy(raw).toLowerCase().replace(/[æœßøđłþ]/g, (c) => LIGATURES[c]);
  s = s.normalize("NFKD").replace(/\p{M}/gu, "");
  s = s.replace(/&/g, " and ").replace(/'/g, "").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  return s.split(" ").map((w) => ROMAN[w] ?? w).join(" ");
}
// A chave pode vir do módulo nativo (Rust, native/hydra-native/src/titles.rs): mesmo resultado, ~2,5× mais
// rápida. useNativeKey só troca se o módulo der a mesma chave que o JS nos exemplos abaixo.
let keyImpl = jsKey;
const KEY_SAMPLES = ["Baldur's Gate III", "The Witcher® 3: Wild Hunt – GOTY", "Pokémon™ Æon & Œuvre", "ΟΔΥΣΣΕΑΣ", "İstanbul", "ﾊﾟﾗﾉｲｱ Ⅻ ½", "Straße ẞ Đorđe Łódź Þór", "Bridge Constructor", " a b​c ", "日本語 2", ""];
function useNativeKey(nativeKey) {
  if (typeof nativeKey !== "function") return false;
  try {
    if (!KEY_SAMPLES.every((sample) => nativeKey(sample) === jsKey(sample))) return false;
  } catch {
    return false;
  }
  keyImpl = (raw) => nativeKey(String(raw ?? ""));
  return true;
}
/** Variante sem espaços (pega "Half-Life" × "HalfLife", "Dragonball" × "Dragon Ball"). */
const compact = (k) => k.replace(/ /g, "");
/**
 * Formas abreviadas de um nome (chave já normalizada): "grand theft auto 4" → "gta 4",
 * "red dead redemption 2" → "rdr 2". Usadas só na busca ("gta" acha todos os Grand Theft Auto).
 */
function acronyms(k) {
  const words = k.split(" ").filter(Boolean);
  const out = [];
  for (let n = 2; n <= Math.min(4, words.length); n++) {
    const head = words.slice(0, n);
    if (head.some((w) => /^\d/.test(w))) break;
    out.push([head.map((w) => w[0]).join(""), ...words.slice(n)].join(" "));
  }
  return out;
}
/** Remove "the" inicial ("The Witcher 3" × "Witcher 3"). */
const noThe = (k) => k.replace(/^the /, "");

// Sufixos de edição/pacote (equivalente ampliado do removeSpecialEditionFromName do Hydra).
const EDITION_WORDS = "(?:digital|deluxe|ultimate|complete|definitive|gold|goty|game of the year|premium|special|collector'?s?|collectors'|enhanced|anniversary|director'?s cut|standard|legendary|royal|supporter'?s?|limited|remastered|remake|reloaded|extended|final|platinum|legacy|launch|day one|super deluxe|ultimate rumble|original soundtrack|soundtrack|supporter pack|bundle|deluxe bundle)";
const EDITION_TAIL = new RegExp(`\\s*[:,\\-]?\\s*(?:the\\s+)?(?:${EDITION_WORDS}\\s*)+(?:edition|bundle|pack|collection|version|cut)?!?$`, "i");
const PACK_TAIL = /\s*[:,\-]?\s*(?:the\s+)?(?:collection|bundle|edition|pack|trilogy pack)$/i;
const YEAR = /^(?:19|20)\d\d$/;

// Marcadores de "aqui acabou o nome": versão, build, loja. Só valem depois de um separador ("– v1.0",
// ", Build 12") ou quando parecem mesmo versão ("v1.2.3", "1.0.3725.0") — "Danganronpa V3" e
// "Kingdom Hearts HD 1.5+2.5" continuam inteiros.
// Fórmula anterior (até a 24ª rodada) — só para manter os IDs locais antigos.
const LEGACY_VERSION_START = /\s*(?:(?:\s-|,)\s+(?:(?:v|ver|version|build|update|patch|rev|revision|hotfix|dev build|season\s?\d+(?:\s(?:update|patch))?)\b[\s._#:]*[\w.\-]*\d|v[.\s]?[a-z]{0,4}[.\-]?\d|(?:ms store|gog|steam|epic|xbox|early access)\b|#?\d[\d.\-]{2,}(?:\s|$)|season\s\d)|\sv\s?\d+\.\d|\s(?:build|update|rev)[\s._#]*\d|\s\d+\.\d+\.\d+|\sxbox series\b|\srecompile)/i
// " v.1.0.1013.29" / " v.889.15" (padrão das fontes russas) também é versão.
const VERSION_START = /\s*(?:(?:\s-|,)\s+(?:(?:v|ver|version|build|update|patch|rev|revision|hotfix|dev build|season\s?\d+(?:\s(?:update|patch))?)\b[\s._#:]*[\w.\-]*\d|v[.\s]?[a-z]{0,4}[.\-]?\d|(?:ms store|gog|steam|epic|xbox|early access)\b|#?\d[\d.\-]{2,}(?:\s|$)|season\s\d)|\sv\s?\d+\.\d|\sv\.\s?\d|\s(?:build|update|rev)[\s._#]*\d|\s\d+\.\d+\.\d+|\sxbox series\b|\srecompile)/i
const STORE_WORDS = /\s+(?:free\s+down?lo?ad|direct\s+download|repack|pre-?installed|portable|multi\d+|multilanguage)(?=\s|$|[(\[,])/i;
// Segmento final que nomeia uma edição/pacote qualquer: ": Dead Man's Edition", ", Essentials Bundle", " – Complete Pack".
// O segmento não atravessa outro " - ": "GTA: The Trilogy - The Definitive Edition" perde só a edição
// (antes virava "GTA", que poderia casar com outro jogo da loja).
const ANY_EDITION = /\s*(?::|,|\s-)\s+(?:(?!\s-\s|[:,]).)*?\b(?:edition|bundle|pack|collection|remaster(?:ed)?|remake)!?$/i;
const LEGACY_ANY_EDITION = /\s*(?::|,|\s-)\s+[^:,]*?\b(?:edition|bundle|pack|collection|remaster(?:ed)?|remake)!?$/i;

/**
 * Decompõe um título de download em nomes candidatos, do mais completo ao mais curto, e devolve também
 * o nome-base (sem loja, versão, extras nem edição) usado quando o jogo não está na loja.
 * Ex.: "GTA 4 / Grand Theft Auto IV: The Complete Edition – v1.2 + Radio Downgrader"
 *   → base "GTA 4 / Grand Theft Auto IV: The Complete Edition", candidatos [..., "GTA 4", "Grand Theft Auto IV", ...]
 */
function parse(raw) {
  return parseWith(raw, false);
}
/** Nome-base pela fórmula anterior (com ano e sem o corte de " v.1.2"): IDs locais já salvos continuam valendo. */
const legacyBase = (raw) => parseWith(raw, true).base;

function parseWith(raw, legacy) {
  const versionStart = legacy ? LEGACY_VERSION_START : VERSION_START;
  const anyEdition = legacy ? LEGACY_ANY_EDITION : ANY_EDITION;
  let s = tidy(raw).replace(/^\[[^\]]*\]\s*/, "").replace(/\[DL\]/gi, "").trim();
  // "Jogo (2025) PC | RePack от xatab": tudo depois da barra vertical é da fonte.
  if (!legacy) s = s.replace(/\s+\|.*$/, "").replace(/\s+PC$/i, "").trim();
  // "Jogo Free Download (v1.0 + Co-op)" (SteamRIP): tudo depois de "Free Download" é versão/extras.
  const store = s.search(STORE_WORDS);
  if (store > 0) s = s.slice(0, store);
  // Ano entre parênteses faz parte do nome na Steam ("Resident Evil 4 (2005)"); o resto sai.
  const year = s.match(/\((?:19|20)\d\d\)/)?.[0] ?? "";
  const s0 = s.replace(/\s*[(\[][^)\]]*[)\]]?/g, (m) => (m.trim() === year ? " " + year : "")).replace(/\s+/g, " ").trim();
  // Extras: "+ 5 DLCs", "+ Bonus OST", "+ Co-op".
  const s1 = s0.replace(/\s+\+\s.*$/, "").trim();
  // Versão/build ("– v1.0", ", Build 123", " v2.0.1").
  const cut = s1.search(versionStart);
  const s2 = (cut > 0 ? s1.slice(0, cut) : s1).replace(/[\s,:\-]+$/, "").trim();
  const out = [], weak = new Set();
  // weak = candidato obtido cortando o título (subtítulo depois de " - ", apelido): uma palavra curta
  // sozinha ("Mate", "Void") não pode casar por acaso com outro jogo da loja.
  const push = (x, isWeak) => {
    x = x.replace(/[\s,:\-]+$/, "").replace(/^[\s,:\-]+/, "").trim();
    if (!x) return;
    if (!out.includes(x)) { out.push(x); if (isWeak) weak.add(x); } else if (!isWeak) weak.delete(x);
  };
  // Variações sem edição: primeiro o segmento inteiro (": Dead Man's Edition"), depois só as palavras
  // conhecidas ("Ultimate Edition"), por último o "Edition"/"Bundle" solto.
  const strips = (y) => [y.replace(anyEdition, ""), y.replace(EDITION_TAIL, ""), y.replace(PACK_TAIL, "")].map((z) => z.trim()).filter((z) => z && z !== y);
  const withEditions = (x, isWeak) => {
    push(x, isWeak);
    let level = [x];
    for (let i = 0; i < 3 && level.length; i++) {
      const next = [];
      for (const y of level) for (const z of strips(y)) if (!next.includes(z)) next.push(z);
      for (const z of next) push(z, isWeak);
      level = next;
    }
  };
  // Mais completo primeiro: o nome exato da loja às vezes contém "+", números com ponto ou "v3".
  for (const x of [s0, s1, s2]) withEditions(x, false);
  // Apelidos separados por barra: "Grand Theft Auto V / GTA 5", "GTA/Grand Theft Auto: San Andreas"
  // (sem espaços, só quando o lado esquerdo é uma sigla: "VOID/BREAKER" continua um nome só).
  const aliases = s2.split(/\s+\/\s+|(?<=^[A-Z0-9]{2,5})\/(?=[A-Z][a-z])/).map((x) => x.trim()).filter(Boolean);
  for (const a of aliases.length > 1 ? aliases : []) withEditions(a, true);
  // Cortes em " - " (subtítulo/slogan depois do travessão), do mais longo ao mais curto.
  for (const b of [s2, ...(aliases.length > 1 ? aliases : [])]) {
    const parts = b.split(/\s+-\s+/);
    for (let n = parts.length - 1; n >= 1; n--) withEditions(parts.slice(0, n).join(" - "), true);
  }
  // Sem o ano: "GTA V Enhanced (2025)" também procura "GTA V Enhanced" (depois da forma com ano,
  // que é o nome exato de jogos como "Resident Evil 4 (2005)").
  const noYear = (x) => x.replace(/\s*\((?:19|20)\d\d\)/g, "").replace(/\s+/g, " ").trim();
  if (!legacy && year) for (const x of [s0, s1, s2]) if (noYear(x) !== x) withEditions(noYear(x), false);
  // Nome-base: sem edição genérica ("Jogo: Deluxe Edition" → "Jogo"), mas com subtítulos.
  let base = legacy || !year ? s2 : noYear(s2) || s2;
  for (let i = 0; i < 3; i++) { const z = base.replace(EDITION_TAIL, "").replace(anyEdition, "").trim(); if (!z || z === base) break; base = z; }
  return { base: base || s2 || tidy(raw), year: year ? year.slice(1, 5) : null, candidates: out, weak };
}
const candidates = (raw) => parse(raw).candidates;

/** Nome exibido para um título que não casou com a loja: o candidato principal, sem edição. */
const displayName = (raw) => parse(raw).base;

/**
 * Índice de nomes da loja Steam. "lists" = listas [appid, nome] em ordem de prioridade (a primeira
 * lista ganha em empates de nome — usamos o índice dos manifestos de saves antes da lista do Hydra).
 */
function createNameIndex(lists) {
  const index = emptyIndex();
  for (const list of lists) for (const entry of list) index.add(entry);
  return index;
}
/** Igual a createNameIndex, mas cede a vez ao processo a cada lote (não trava a interface). */
async function buildNameIndex(lists, batch = 4000) {
  const index = emptyIndex();
  for (const list of lists) {
    for (let i = 0; i < list.length; i += batch) {
      for (const entry of list.slice(i, i + batch)) index.add(entry);
      await new Promise((resolve) => setImmediate(resolve));
    }
  }
  return index;
}
function emptyIndex() {
  const exact = new Map(), loose = new Map(), tight = new Map(), names = new Map();
  function add([id, name]) {
    const sid = String(id);
    if (typeof name !== "string") return;
    if (!names.has(sid)) names.set(sid, name);
    const k = key(name);
    if (!k) return;
    if (!exact.has(k)) exact.set(k, sid);
    if (!loose.has(noThe(k))) loose.set(noThe(k), sid);
    const c = compact(noThe(k));
    if (c.length >= 6 && !tight.has(c)) tight.set(c, sid);
  }
  /** appid do nome (exato → sem "the" → sem espaços), ou null. */
  function lookup(name, isWeak = false) {
    const k = key(name);
    if (!k) return null;
    const words = k.split(" ").length;
    // Candidato fraco de uma palavra só precisa ser longo; variações frouxas exigem 2+ palavras.
    if (isWeak && words < 2 && k.length < 8) return null;
    if (exact.has(k)) return exact.get(k);
    if (words < 2) return null;
    return loose.get(noThe(k)) ?? (compact(noThe(k)).length >= 8 ? tight.get(compact(noThe(k))) : null) ?? null;
  }
  return { add, lookup, match: matcher(lookup), name: (id) => names.get(String(id)) ?? null, has: (id) => names.has(String(id)), get size() { return names.size; } };
}
/** Melhor appid para um título de download: o candidato mais completo que existir na loja. */
function matcher(lookup) {
  return function match(raw, extra, parsed) {
    const { candidates: list, weak } = parsed ?? parse(raw);
    for (const c of list) {
      const id = lookup(c, weak.has(c)) ?? (weak.has(c) && key(c).split(" ").length < 2 ? null : extra?.(c)) ?? null;
      if (id) return { id, via: c };
    }
    return null;
  };
}
/**
 * Índice montado pelo módulo nativo (Rust: buildNameIndex lê as listas e monta tudo numa thread de
 * trabalho). Mesma interface e mesmas respostas do índice JS (conferido em todos os nomes das listas).
 */
function wrapNameIndex(native) {
  const lookup = (name, isWeak = false) => native.lookup(String(name ?? ""), !!isWeak) ?? null;
  return { lookup, match: matcher(lookup), name: (id) => native.name(String(id)) ?? null, has: (id) => native.has(String(id)), get size() { return native.size; } };
}

module.exports = { tidy, key, compact, acronyms, parse, legacyBase, candidates, displayName, createNameIndex, buildNameIndex, useNativeKey, wrapNameIndex };
