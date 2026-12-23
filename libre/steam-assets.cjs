// Resolve os enderecos reais das imagens dos jogos via API publica da loja Steam
// (IStoreBrowseService/GetItems, sem chave). Os caminhos antigos da CDN
// (/steam/apps/ID/library_600x900.jpg) nao existem para muitos jogos novos.
// Resultado fica em cache num arquivo JSON local.
const fs = require("node:fs/promises");
const path = require("node:path");
const CDN = "https://shared.fastly.steamstatic.com/store_item_assets/";
const API = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=";
const SEARCH = "https://store.steampowered.com/api/storesearch/?cc=US&l=english&term=";
const MISS_TTL = 7 * 24 * 3600 * 1000;
const norm = (x) => String(x).normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
// Numeros romanos e arabicos valem o mesmo: "Black Souls 2" == "BLACK SOULS II" (ate 20).
const ROMAN = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix", "xx"];
const numeral = (w) => (/^\d+$/.test(w) ? String(Number(w)) : ROMAN.indexOf(w) > 0 ? String(ROMAN.indexOf(w)) : null);
// "i" sozinho so conta como numero no fim do nome ("Rocky I"), nunca no meio de uma frase.
const canon = (words) => words.map((w, i) => (w === "i" && i < words.length - 1 ? w : numeral(w) ?? w));
const words = (x) => canon(norm(x).split(" ").filter(Boolean));
// Escolhe os resultados da busca da loja cujo nome bate com o titulo, do mais certo ao menos certo:
// nome igual (o ano entre parenteses na loja, "Resident Evil 4 (2005)", e opcional), igual sem espacos e,
// fora do modo strict, parecido (2+ palavras iguais alem dos numeros, e os numeros iguais).
function pickApps(title, items, { strict = false } = {}) {
  const q = words(title).join(" ");
  const list = (items || []).filter((it) => it && it.id && it.name);
  const out = [];
  const add = (it) => { if (it && !out.includes(String(it.id))) out.push(String(it.id)); };
  const noYear = (name) => words(String(name).replace(/\(\s*(?:19|20)\d\d\s*\)\s*$/, ""));
  list.filter((it) => words(it.name).join(" ") === q).forEach(add);
  list.filter((it) => noYear(it.name).join(" ") === q).forEach(add);
  // "AnotherCrabsTreasure" == "Another Crab's Treasure": compara sem espacos e pontuacao.
  list.filter((it) => words(it.name).join("") === q.replace(/ /g, "") || noYear(it.name).join("") === q.replace(/ /g, "")).forEach(add);
  if (strict) return out;
  // Numeros (inclusive romanos) precisam bater: "Portal" != "Portal 2", "Hades" != "Hades II".
  const isNum = (w) => /^\d+$/.test(w);
  const nums = (ws) => ws.filter(isNum).sort().join(",");
  const qw = q.split(" ").filter(Boolean), qs = new Set(qw.filter((w) => !isNum(w)));
  for (const it of list) {
    const nw = words(it.name);
    if (!nw.length || nums(nw) !== nums(qw)) continue;
    const named = nw.filter((w) => !isNum(w));
    const shared = named.filter((w) => qs.has(w)).length;
    if (shared >= 2 && shared / Math.min(qs.size, named.length) >= 0.9) add(it);
  }
  return out;
}
const pickApp = (title, items, options) => pickApps(title, items, options)[0] ?? null;
const CHUNK = 50;

const ICON_CDN = "https://shared.fastly.steamstatic.com/community_assets/images/apps/";
// Versão do formato de cada entrada do cache. v2 = imagens + metadados (gêneros, análises, ícone).
const META_VERSION = 2;
const META_TTL = 21 * 24 * 3600 * 1000;
// Campos dos metadados (sem mudar o formato da entrada): entradas antigas continuam valendo e são
// atualizadas em segundo plano. 2 = + franquia. 3 = capa vertical em 600x900 (_2x) quando existe.
const META_FIELDS = 3;

function toArt(appid, assets) {
  if (!assets || typeof assets.asset_url_format !== "string") return null;
  const url = (file) => (file ? CDN + assets.asset_url_format.replace("${FILENAME}", file) : null);
  const cover = url(assets.header) || url(assets.main_capsule) || url(assets.small_capsule);
  return {
    // library_600x900.jpg tem só 300x450 (borrado nas capas grandes); o _2x é o 600x900 de verdade.
    library: url(assets.library_capsule_2x) || url(assets.library_capsule) || cover,
    hero: url(assets.library_hero) || url(assets.library_hero_2x) || url(assets.page_background) || cover,
    cover,
    // Cápsula principal 616x353: bem mais nítida que o cabeçalho (460x215) nos cards grandes.
    capsule: url(assets.main_capsule) || cover,
    // Ícone quadrado da comunidade (o mesmo da biblioteca da Steam); antes era a cápsula pequena (esticada).
    icon: assets.community_icon && /^[a-f0-9]{40}$/.test(assets.community_icon)
      ? ICON_CDN + appid + "/" + assets.community_icon + ".jpg"
      : null,
    logo: url("logo.png"),
  };
}

// Metadados públicos usados nas recomendações (tipo, gêneros/tags, categorias, análises, lançamento).
function toMeta(item) {
  const reviews = item.reviews?.summary_filtered;
  return {
    type: typeof item.type === "number" ? item.type : null,
    name: item.name ?? null,
    tags: Array.isArray(item.tags) ? item.tags.map((tag) => [tag.tagid, tag.weight ?? 0]) : (item.tagids ?? []).map((id, i) => [id, 100 - i]),
    features: item.categories?.feature_categoryids ?? [],
    players: item.categories?.supported_player_categoryids ?? [],
    reviews: reviews ? { count: reviews.review_count ?? 0, percent: reviews.percent_positive ?? 0, score: reviews.review_score ?? 0, label: reviews.review_score_label ?? null } : null,
    release: item.release?.steam_release_date ?? item.release?.original_release_date ?? null,
    adult: (item.content_descriptorids ?? []).some((id) => id === 3 || id === 4),
    desc: item.basic_info?.short_description ?? null,
    // Franquia (Steam): evita recomendar vários jogos da mesma série lado a lado.
    franchise: item.basic_info?.franchises?.[0]?.name ?? null,
    fv: META_FIELDS,
  };
}

function assetStore(file, httpFetch = fetch, getContext = async () => ({ language: "english", country_code: "US" })) {
  let map = null, timer = null, aliasVersion = 0, aliasCache = null, metaVersion = 0;
  const pending = new Map();
  async function load() {
    if (map) return;
    try { map = new Map(Object.entries(JSON.parse(await fs.readFile(file, "utf8")))); }
    catch { map = new Map(); }
    aliasVersion++; aliasCache = null;
  }
  // Titulo normalizado -> appid (casamentos feitos pela busca da loja), para o catalogo.
  function aliases() {
    if (!map) return { version: 0, map: new Map() };
    if (!aliasCache) {
      aliasCache = new Map();
      for (const [k, v] of map) if ((k.startsWith("n2:") || k.startsWith("n3:") || k.startsWith("n5:")) && v && v.appid) aliasCache.set(k.slice(3), String(v.appid));
    }
    return { version: aliasVersion, map: aliasCache };
  }
  async function writeNow() {
    if (!map) return;
    try {
      await fs.mkdir(path.dirname(file), { recursive: true });
      const tmp = file + ".tmp";
      await fs.writeFile(tmp, JSON.stringify(Object.fromEntries(map)));
      await fs.rename(tmp, file);
    } catch { /* cache e opcional */ }
  }
  // Grava agrupado: durante o pré-carregamento chegam centenas de lotes seguidos, e cada gravação
  // serializa o cache inteiro (dezenas de MB). Espera 15 s de calma (no máximo 60 s).
  let firstPending = 0;
  function save() {
    clearTimeout(timer);
    const now = Date.now();
    if (!firstPending) firstPending = now;
    const delay = Math.max(0, Math.min(15000, firstPending + 60000 - now));
    timer = setTimeout(() => { timer = null; firstPending = 0; void writeNow(); }, delay);
  }
  // Ao fechar o app: grava na hora (síncrono) o que ainda esperava a gravação agrupada.
  function flushSync() {
    if (!timer || !map) return;
    clearTimeout(timer); timer = null; firstPending = 0;
    try {
      const fsSync = require("node:fs");
      fsSync.mkdirSync(path.dirname(file), { recursive: true });
      fsSync.writeFileSync(file + ".tmp", JSON.stringify(Object.fromEntries(map)));
      fsSync.renameSync(file + ".tmp", file);
    } catch { /* cache e opcional */ }
  }
  // Modo leve: grava o que estiver pendente e solta o mapa da memoria (recarrega do disco depois).
  async function release() {
    if (pending.size) return false;
    if (timer) { clearTimeout(timer); timer = null; await writeNow(); }
    map = null; aliasCache = null; aliasVersion++;
    return true;
  }
  async function fetchChunk(ids) {
    const context = await getContext();
    const input = { ids: ids.map((appid) => ({ appid: Number(appid) })), context,
      data_request: { include_assets: true, include_tag_count: 12, include_reviews: true, include_release: true, include_basic_info: true } };
    const res = await httpFetch(API + encodeURIComponent(JSON.stringify(input)), { signal: AbortSignal.timeout(20000) });
    if (!res.ok) throw Error("Steam HTTP " + res.status);
    const items = (await res.json())?.response?.store_items ?? [];
    const now = Date.now();
    const found = new Set();
    for (const it of items) {
      if (!it.appid) continue;
      const art = toArt(it.appid, it.assets);
      found.add(String(it.appid));
      map.set(String(it.appid), art ? { ...art, meta: toMeta(it), v: META_VERSION, lang: context.language, t: now } : { miss: true, t: now });
    }
    for (const id of ids) if (!found.has(id)) map.set(id, { miss: true, t: now });
    metaVersion++;
    save();
  }
  // Titulo (sem ID da Steam) -> appid, via busca publica da loja. Cache "n:<titulo normalizado>".
  async function searchTitle(title, { strict = false } = {}) {
    const ids = await searchTitleAll(title, { strict });
    return ids === undefined ? undefined : ids[0] ?? null;
  }
  // Todos os jogos da loja com esse nome (remakes e relançamentos têm o mesmo nome), do mais certo ao
  // menos certo. [] = a loja respondeu e não achou; undefined = sem resposta (não grava "não achou").
  async function searchTitleAll(title, { strict = false } = {}) {
    await load();
    const key = (strict ? "n5s:" : "n5:") + norm(title);
    const e = map.get(key);
    if (e && (!e.miss || Date.now() - e.t < MISS_TTL)) return e.miss ? [] : e.ids ?? [e.appid];
    if (pending.has(key)) return pending.get(key);
    const job = (async () => {
      try {
        // Tenta o nome original e versoes limpas (sem prefixos entre ()/[], sem "+ extras", sem subtitulo).
        const base = String(title).replace(/[\s,;:.-]+$/, "").replace(/[_.]+/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2").replace(/([A-Za-z])(\d)/g, "$1 $2");
        const variants = [...new Set([
          base,
          base.replace(/^(\s*[([][^)\]]*[)\]]\s*:?\s*)+/, ""),
          base.split(/\s+\+\s+/)[0],
          base.replace(/^(\s*[([][^)\]]*[)\]]\s*:?\s*)+/, "").split(/\s+\+\s+/)[0].split(/\s*[:\u2013\u2014-]\s+/)[0],
        ].map((v) => v.trim()).filter((v) => v.length >= 2))];
        let ids = [];
        for (const term of variants) {
          const res = await httpFetch(SEARCH + encodeURIComponent(term), { signal: AbortSignal.timeout(15000) });
          // Erro da loja (limite, fora do ar): nao grava "nao achou"; tenta de novo depois.
          if (!res.ok) throw Error("Steam " + res.status);
          ids = pickApps(term, (await res.json())?.items, { strict });
          if (ids.length) break;
        }
        map.set(key, ids.length ? { appid: ids[0], ids, t: Date.now() } : { miss: true, t: Date.now() });
        if (ids.length) { aliasVersion++; aliasCache = null; }
        save();
        return ids;
      } catch { return undefined; }
      finally { pending.delete(key); }
    })();
    pending.set(key, job);
    return job;
  }
  /**
   * Busca na loja, um por vez e com pausa entre as consultas, os títulos ainda sem appid.
   * O resultado (inclusive "não achou") fica em cache; pode ser interrompido e retomado.
   */
  async function searchSlowly(titles, { delayMs = 1500, shouldContinue = () => true, onFound } = {}) {
    await load();
    let found = 0, searched = 0;
    for (const title of titles) {
      if (!shouldContinue()) break;
      const key = "n5:" + norm(title);
      const cachedEntry = map.get(key);
      if (cachedEntry && (!cachedEntry.miss || Date.now() - cachedEntry.t < MISS_TTL)) continue;
      const appid = await searchTitle(title);
      searched++;
      if (appid) { found++; onFound?.(found); }
      await new Promise((resolve) => setTimeout(resolve, delayMs));
    }
    return { searched, found };
  }
  async function resolveTitles(titles) {
    await load();
    const out = {};
    const list = [...new Set(titles.filter(Boolean))].slice(0, 60);
    for (let i = 0; i < list.length; i += 4) {
      await Promise.all(list.slice(i, i + 4).map(async (title) => { const id = await searchTitle(title); if (id) out[title] = id; }));
    }
    return out;
  }
  let gate = Promise.resolve();
  function schedule(list) {
    const fresh = list.filter((id) => !pending.has(id));
    for (let i = 0; i < fresh.length; i += CHUNK) {
      const chunk = fresh.slice(i, i + CHUNK);
      // Lotes de 50 em sequência (evita rajadas na API da Steam em listas grandes).
      const job = (gate = gate.then(() => fetchChunk(chunk)).catch(() => { /* offline: tenta de novo depois */ }))
        .finally(() => chunk.forEach((id) => pending.delete(id)));
      chunk.forEach((id) => pending.set(id, job));
    }
  }
  const isStale = (e, now, language) => !e.miss && ((language && e.lang && e.lang !== language) || e.v !== META_VERSION || e.meta?.fv !== META_FIELDS || now - e.t > META_TTL);
  /**
   * Imagens + metadados dos appids. Os que faltam são buscados (e esperados); os desatualizados
   * (formato antigo, outro idioma ou mais velhos que 21 dias) são devolvidos já e atualizados em segundo plano.
   */
  async function resolve(ids, { wait = true } = {}) {
    await load();
    const { language } = await getContext();
    const now = Date.now();
    const wanted = [...new Set(ids.map(String).filter((id) => /^\d+$/.test(id)))];
    const missing = wanted.filter((id) => { const e = map.get(id); return !e || (e.miss && now - e.t > MISS_TTL); });
    const stale = wanted.filter((id) => { const e = map.get(id); return e && isStale(e, now, language); });
    schedule(missing);
    schedule(stale);
    if (wait) await Promise.all(missing.map((id) => pending.get(id)).filter(Boolean));
    const out = {};
    for (const id of wanted) { const e = map.get(id); if (e && !e.miss) out[id] = e; }
    return out;
  }
  /** Entrada já em cache (sem rede). */
  function peek(id) { const e = map?.get(String(id)); return e && !e.miss ? e : null; }
  /** A loja já respondeu que este ID não é um app (pode ser pacote, bundle ou ID retirado). */
  function isMiss(id) { return !!map?.get(String(id))?.miss; }
  /** Espera os lotes pendentes terminarem (para recalcular recomendações depois). */
  const idle = () => gate;
  return { resolve, resolveTitles, searchTitle, searchTitleAll, searchSlowly, aliases, ready: load, peek, isMiss, idle, release, flushSync, version: () => metaVersion };
}

// Substitui as URLs de imagem dos itens do catalogo pelas resolvidas.
// searchTitles=false: não consulta a busca da loja para itens sem appid (listas grandes do catálogo;
// esses títulos já são casados devagar em segundo plano).
async function withArt(store, items, { searchTitles = true } = {}) {
  const list = items.filter(Boolean);
  if (!list.length) return items;
  let arts = {}, byTitle = {};
  try {
    const idOf = (i) => String(i.objectId ?? i.id);
    const unknown = list.filter((i) => !/^\d+$/.test(idOf(i)) && i.title).map((i) => i.title);
    byTitle = searchTitles && unknown.length && store.resolveTitles ? await store.resolveTitles(unknown) : {};
    arts = await store.resolve([...list.map(idOf), ...Object.values(byTitle)]);
  } catch { return items; }
  return items.map((item) => {
    const id = item && String(item.objectId ?? item.id);
    const art = item && (arts[id] || arts[byTitle[item.title]]);
    if (!art) return item;
    // Mesmo significado do Hydra: libraryImageUrl = imagem horizontal (cabeçalho da loja, usada nos
    // cards do catálogo); coverImageUrl = capa vertical 600x900 (biblioteca e janela de abertura).
    return { ...item, libraryImageUrl: art.cover ?? item.libraryImageUrl, libraryHeroImageUrl: art.hero ?? item.libraryHeroImageUrl,
      coverImageUrl: art.library ?? item.coverImageUrl, iconUrl: (art.v === META_VERSION ? art.icon : null) ?? item.iconUrl, logoImageUrl: art.logo ?? item.logoImageUrl,
      capsuleImageUrl: art.capsule ?? art.cover ?? item.capsuleImageUrl ?? null,
      description: item.description ?? art.meta?.desc ?? null };
  });
}

module.exports = { assetStore, withArt, toArt, pickApp, pickApps };
