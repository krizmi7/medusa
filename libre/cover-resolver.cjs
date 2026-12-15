"use strict";
// ---------------------------------------------------------------------------------------------
// A Medusa — localizador de capas: identifica o que é cada jogo do catálogo e acha a capa certa.
//
// A lista de jogos do Hydra mistura IDs de tipos diferentes da Steam: além de apps, há pacotes
// ("sub") e bundles — por exemplo, "Grand Theft Auto: The Trilogy – The Definitive Edition" é o
// pacote 817628, não um app. Montar a URL de app para esses IDs dá imagem quebrada, e a página do
// jogo fica sem foto. Há também jogos que não estão na Steam (ex.: GTA VI).
//
// Ordem da busca (para os jogos que a loja Steam não resolveu como app):
//   1. ID numérico: pacote da Steam e depois bundle (IStoreBrowseService/GetItems, API pública,
//      sem chave). O nome devolvido precisa bater com o título do catálogo.
//   2. Página do jogo na Wikipédia (inglês e português): a imagem da ficha técnica é a capa
//      oficial do jogo. Só vale página de jogo (descrição "video game"/"jogo eletrônico"…) com
//      nome equivalente ao título — números precisam bater ("GTA VI" ≠ "GTA"; "GTA VI" ≠ "GTA V").
//   3. Pacotes ganham também a capa vertical da Wikipédia e o fundo de um dos jogos incluídos.
// Tudo fica em cache (acertos por 30 dias, falhas por 3). Só lê dados públicos, não usa conta nem
// chave e respeita as APIs (um pedido por vez à Wikipédia, com identificação do app).
// ---------------------------------------------------------------------------------------------
const fs = require("node:fs/promises");
const fsSync = require("node:fs");
const path = require("node:path");

const STEAM_CDN = "https://shared.fastly.steamstatic.com/store_item_assets/";
const ITEMS = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=";
const PACKAGE_DETAILS = "https://store.steampowered.com/api/packagedetails?packageids=";
const HIT_TTL = 30 * 24 * 3600 * 1000;
const MISS_TTL = 3 * 24 * 3600 * 1000;
const FORMAT = 1;
const HEADERS = { "Api-User-Agent": "Medusa/4.0 (launcher open source; capas de jogos)" };

// ---------------------------------------------------------------------------------------------
// Comparação de nomes
// ---------------------------------------------------------------------------------------------
const ROMAN = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix", "xx"];
const IS_NUMBER = /^(?:\d+|i|ii|iii|iv|v|vi|vii|viii|ix|x|xi|xii|xiii|xiv|xv|xvi|xvii|xviii|xix|xx)$/;
const STOP = new Set(["the", "a", "an", "of", "and", "e", "o", "os", "as", "da", "do", "das", "dos", "de"]);
/** Palavras do nome, sem acentos/pontuação, com números como romanos ("6" → "vi"). */
function words(title) {
  return String(title ?? "")
    .normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase()
    // "(video game)", "(2013 video game)", "(jogo eletrônico)" — sufixos de desambiguação da Wikipédia.
    .replace(/\((?:\d{4}\s+)?(?:video ?game|videojogo|jogo eletronico|jogo|game)\)/g, " ")
    .replace(/&/g, " and ")
    .replace(/[^\p{L}\p{N}]+/gu, " ").trim().split(" ").filter(Boolean)
    .map((w) => (/^\d+$/.test(w) && Number(w) > 0 && Number(w) < ROMAN.length ? ROMAN[Number(w)] : w))
    .filter((w) => !STOP.has(w));
}
/** 0..1: quanto dois nomes de jogo são o mesmo jogo. Números diferentes → 0. */
function similarity(a, b) {
  const A = words(a), B = words(b);
  if (!A.length || !B.length) return 0;
  if (A.join(" ") === B.join(" ")) return 1;
  if (A.join("") === B.join("")) return 0.98;
  const numbers = (list) => list.filter((w) => IS_NUMBER.test(w)).sort().join(",");
  if (numbers(A) !== numbers(B)) return 0;
  const SA = new Set(A), SB = new Set(B);
  let shared = 0;
  for (const w of SA) if (SB.has(w)) shared++;
  return (2 * shared) / (SA.size + SB.size);
}
const keyOf = (title) => words(title).join(" ");

// Descrição curta da Wikipédia: tem de ser um jogo (ou coletânea/remasterização de jogos).
const GAME_PAGE = /video ?game|videojogo|jogo eletr[oô]nico|jogo de |visual novel|compila|remaster|expansion pack|pacote de expans/i;
const NOT_GAME = /series|s[eé]rie|franchise|franquia|character|personagem|\bfilm|filme|trailer|soundtrack|trilha sonora|\balbum|[aá]lbum|television|televis|engine|motor de jogo|company|empresa|developer|desenvolvedora/i;

function createCoverResolver(options = {}) {
  const { file, fetch: httpFetch = fetch, context = async () => ({ language: "english", country_code: "US" }), appArt = async () => ({}), onUpdate = () => {}, log = () => {} } = options;
  let map = null, timer = null, firstPending = 0, version = 0;
  const running = new Map();

  async function load() {
    if (map) return;
    try { map = new Map(Object.entries(JSON.parse(await fs.readFile(file, "utf8")))); }
    catch { map = new Map(); }
  }
  async function writeNow() {
    if (!map || !file) return;
    try {
      await fs.mkdir(path.dirname(file), { recursive: true });
      await fs.writeFile(file + ".tmp", JSON.stringify(Object.fromEntries(map)));
      await fs.rename(file + ".tmp", file);
    } catch { /* cache é opcional */ }
  }
  function save() {
    clearTimeout(timer);
    const now = Date.now();
    if (!firstPending) firstPending = now;
    timer = setTimeout(() => { timer = null; firstPending = 0; void writeNow(); }, Math.max(0, Math.min(10000, firstPending + 45000 - now)));
  }
  function flushSync() {
    if (!timer || !map || !file) return;
    clearTimeout(timer); timer = null; firstPending = 0;
    try {
      fsSync.mkdirSync(path.dirname(file), { recursive: true });
      fsSync.writeFileSync(file + ".tmp", JSON.stringify(Object.fromEntries(map)));
      fsSync.renameSync(file + ".tmp", file);
    } catch { /* cache é opcional */ }
  }

  async function getJson(url) {
    const response = await httpFetch(url, { headers: HEADERS, signal: AbortSignal.timeout(15000) });
    if (!response.ok) throw Error("HTTP " + response.status);
    return response.json();
  }

  // ---- Steam: pacote ou bundle --------------------------------------------------------------
  async function steamItem(kind, id) {
    const ctx = await context();
    const input = { ids: [{ [kind]: Number(id) }], context: ctx, data_request: { include_assets: true, include_basic_info: true, include_release: true } };
    const item = (await getJson(ITEMS + encodeURIComponent(JSON.stringify(input))))?.response?.store_items?.[0];
    if (!item || item.success !== 1 || !item.name) return null;
    const assets = item.assets ?? {};
    const url = (name) => (name && typeof assets.asset_url_format === "string" ? STEAM_CDN + assets.asset_url_format.replace("${FILENAME}", name) : null);
    const header = url(assets.header) || url(assets.package_header);
    const capsule = url(assets.main_capsule) || header;
    if (!header && !capsule) return null;
    return {
      kind: kind === "packageid" ? "package" : "bundle",
      id: String(id),
      name: item.name,
      appids: (item.included_appids ?? []).map(String),
      release: item.release?.steam_release_date ?? null,
      developers: (item.basic_info?.developers ?? []).map((d) => d.name).filter(Boolean),
      publishers: (item.basic_info?.publishers ?? []).map((d) => d.name).filter(Boolean),
      header, capsule,
    };
  }

  // ---- Wikipédia -----------------------------------------------------------------------------
  // Um pedido por vez (a Wikimedia pede uso comedido) e com pausa curta entre eles.
  let wikiGate = Promise.resolve();
  const wikiTurn = (job) => {
    const next = wikiGate.then(job, job);
    wikiGate = next.then(() => new Promise((r) => setTimeout(r, 250)), () => new Promise((r) => setTimeout(r, 250)));
    return next;
  };
  async function wikipedia(title, lang) {
    const query = new URLSearchParams({
      action: "query", format: "json", formatversion: "2", redirects: "1",
      generator: "search", gsrsearch: title, gsrlimit: "6", gsrnamespace: "0",
      prop: "pageimages|description", piprop: "thumbnail|original", pithumbsize: "640", pilicense: "any",
    });
    const pages = (await wikiTurn(() => getJson(`https://${lang}.wikipedia.org/w/api.php?` + query)))?.query?.pages ?? [];
    let best = null;
    for (const page of pages) {
      const description = page.description ?? "";
      if (!GAME_PAGE.test(description) || NOT_GAME.test(description)) continue;
      const image = page.thumbnail ?? page.original;
      if (!image?.source || /\.svg(?:[?#]|$)/i.test(page.original?.source ?? "")) continue;
      const score = similarity(page.title, title);
      if (score < 0.86) continue;
      if (!best || score > best.score || (score === best.score && (page.index ?? 99) < best.index)) {
        best = { score, index: page.index ?? 99, title: page.title, lang, image: image.source, width: image.width ?? 0, height: image.height ?? 0, description };
      }
    }
    return best;
  }
  async function wikiCover(title) {
    for (const lang of ["en", "pt"]) {
      try { const hit = await wikipedia(title, lang); if (hit) return hit; }
      catch (error) { log("Wikipédia indisponível", String(error)); throw error; }
    }
    return null;
  }

  // ---- Identificação + capa ------------------------------------------------------------------
  const entryKey = (id, title) => (/^\d+$/.test(String(id ?? "")) ? "id:" + id : "t:" + keyOf(title));
  const fresh = (e, now = Date.now()) => e && e.f === FORMAT && now - e.t < (e.miss ? MISS_TTL : HIT_TTL);

  async function identify(id, title) {
    const now = Date.now();
    let steam = null;
    if (/^\d+$/.test(String(id ?? ""))) {
      for (const kind of ["packageid", "bundleid"]) {
        const found = await steamItem(kind, id).catch(() => null);
        // O ID veio de uma lista de terceiros: só aceita se o nome da loja for o do jogo.
        if (found && (!title || similarity(found.name, title) >= 0.5)) { steam = found; break; }
      }
    }
    const name = steam?.name ?? title;
    let wiki = null;
    if (name) wiki = await wikiCover(name);
    if (!steam && !wiki) return { f: FORMAT, t: now, miss: true };
    const portrait = wiki && wiki.height >= wiki.width * 1.05 ? wiki.image : null;
    if (steam) {
      // Fundo da página: o de um dos jogos incluídos (mesma série, imagem grande); senão a cápsula.
      let hero = null;
      if (steam.appids.length) {
        try {
          const arts = await appArt(steam.appids.slice(0, 4));
          for (const appid of steam.appids) { const a = arts?.[appid]; if (a?.hero && a.hero !== a.cover) { hero = a.hero; break; } }
        } catch { /* sem fundo dos incluídos */ }
      }
      return {
        f: FORMAT, t: now, source: "steam-" + steam.kind, name: steam.name, steam: { kind: steam.kind, id: steam.id, appids: steam.appids, release: steam.release, developers: steam.developers, publishers: steam.publishers },
        wiki: wiki ? { title: wiki.title, lang: wiki.lang } : null,
        art: { cover: steam.header, capsule: steam.capsule, library: portrait ?? steam.capsule, hero: hero ?? steam.capsule, poster: false },
      };
    }
    return {
      f: FORMAT, t: now, source: "wikipedia", name: wiki.title, wiki: { title: wiki.title, lang: wiki.lang },
      // Só existe a capa (vertical): a interface mostra como pôster, sem esticar.
      art: { cover: wiki.image, capsule: wiki.image, library: wiki.image, hero: wiki.image, poster: !!portrait },
    };
  }

  /** Resultado em cache (sem rede); null se não houver ou se a busca não achou nada. */
  function peek(id, title) {
    const e = map?.get(entryKey(id, title));
    return fresh(e) && !e.miss ? e : null;
  }
  /** Já foi procurado (achando ou não) e ainda vale? */
  function known(id, title) { return fresh(map?.get(entryKey(id, title))); }

  /** Identifica e busca a capa (com cache). Falha de rede não fica gravada como "não achou". */
  async function find(id, title) {
    await load();
    const key = entryKey(id, title);
    const cached = map.get(key);
    if (fresh(cached)) return cached.miss ? null : cached;
    if (running.has(key)) return running.get(key);
    const job = (async () => {
      try {
        const entry = await identify(id, title);
        map.set(key, entry);
        version++;
        save();
        if (!entry.miss) log("Capa encontrada", title || id, entry.source);
        return entry.miss ? null : entry;
      } catch (error) {
        log("Busca de capa adiada (sem rede?)", title || id, String(error));
        return null;
      } finally { running.delete(key); }
    })();
    running.set(key, job);
    return job;
  }

  // Fila de segundo plano (listas do catálogo): poucos por vez, avisa a interface quando acha.
  const queue = [];
  const queued = new Set();
  let pumping = false;
  function prefetch(list) {
    for (const { id, title } of list) {
      const key = entryKey(id, title);
      if (queued.has(key) || known(id, title)) continue;
      queued.add(key);
      queue.push({ id, title, key });
    }
    if (!pumping) void pump();
  }
  async function pump() {
    pumping = true;
    let found = 0;
    try {
      await load();
      while (queue.length) {
        const next = queue.shift();
        const entry = await find(next.id, next.title);
        queued.delete(next.key);
        if (entry) { found++; if (found % 4 === 1) onUpdate(); }
      }
    } finally {
      pumping = false;
      if (found) onUpdate();
    }
  }

  /**
   * Aplica as capas encontradas nos itens do catálogo que a loja Steam não resolveu.
   * needsArt(item) diz quais precisam; wait=true espera a busca (página de um jogo, até 8 s).
   */
  async function apply(items, { needsArt, wait = false, waitMs = 8000 } = {}) {
    await load();
    const list = (items ?? []).filter((item) => item && needsArt(item));
    if (!list.length) return items;
    const idOf = (item) => String(item.objectId ?? item.id ?? "");
    if (wait) {
      const pending = list.filter((item) => !known(idOf(item), item.title)).slice(0, 4);
      if (pending.length) {
        await Promise.race([Promise.all(pending.map((item) => find(idOf(item), item.title))), new Promise((r) => setTimeout(r, waitMs))]);
      }
    } else {
      prefetch(list.slice(0, 48).map((item) => ({ id: idOf(item), title: item.title })));
    }
    return items.map((item) => {
      if (!item || !needsArt(item)) return item;
      const entry = peek(idOf(item), item.title);
      if (!entry) {
        // A loja já disse que este ID não é um app: as URLs de app montadas no catálogo só quebrariam.
        return /^\d+$/.test(idOf(item)) ? { ...item, libraryImageUrl: null, libraryHeroImageUrl: null, coverImageUrl: null, capsuleImageUrl: null, logoImageUrl: null } : item;
      }
      const art = entry.art;
      return {
        ...item,
        libraryImageUrl: art.cover, capsuleImageUrl: art.capsule, coverImageUrl: art.library, libraryHeroImageUrl: art.hero,
        logoImageUrl: null, artSource: entry.source, artPoster: !!art.poster,
        releaseYear: item.releaseYear ?? (entry.steam?.release ? new Date(entry.steam.release * 1000).getUTCFullYear() : null),
      };
    });
  }

  // ---- Detalhes para a página do jogo (pacote/bundle da Steam ou só Wikipédia) ----------------
  const detailCache = new Map();
  /**
   * Texto e ficha para a página do jogo quando a loja não tem "appdetails" (pacote, bundle,
   * jogo fora da Steam). language = idioma da Steam ("brazilian", "english"…).
   */
  async function details(id, title, language = "english") {
    const entry = await find(id, title);
    if (!entry) return null;
    const cacheKey = entry.source + ":" + (entry.steam?.id ?? entry.wiki?.title) + ":" + language;
    if (detailCache.has(cacheKey)) return detailCache.get(cacheKey);
    const portuguese = language === "brazilian" || language === "portuguese";
    let description = null, apps = [], releaseDate = null;
    if (entry.steam?.kind === "package") {
      try {
        const cc = portuguese ? "BR" : "US";
        const data = (await getJson(PACKAGE_DETAILS + entry.steam.id + "&cc=" + cc + "&l=" + encodeURIComponent(language)))?.[entry.steam.id]?.data;
        description = typeof data?.page_content === "string" && data.page_content.trim() ? data.page_content.trim() : null;
        apps = (data?.apps ?? []).map((a) => ({ id: String(a.id), name: a.name }));
        releaseDate = data?.release_date?.date || null;
      } catch { /* sem texto da loja */ }
    }
    if (!description) description = await wikiExtract(entry.wiki ?? { title: entry.name, lang: "en" }, portuguese).catch(() => null);
    const result = { source: entry.source, name: entry.name, description, apps: apps.length ? apps : (entry.steam?.appids ?? []).map((appid) => ({ id: appid, name: null })),
      developers: entry.steam?.developers ?? [], publishers: entry.steam?.publishers ?? [], release: entry.steam?.release ?? null, releaseDate, art: entry.art, wiki: entry.wiki ?? null };
    detailCache.set(cacheKey, result);
    return result;
  }
  async function wikiExtract(wiki, portuguese) {
    const extract = async (lang, pageTitle) => {
      const query = new URLSearchParams({ action: "query", format: "json", formatversion: "2", redirects: "1", prop: "extracts|langlinks", exintro: "1", explaintext: "1", lllang: "pt", titles: pageTitle });
      const page = (await wikiTurn(() => getJson(`https://${lang}.wikipedia.org/w/api.php?` + query)))?.query?.pages?.[0];
      return { text: page?.extract?.trim() || null, pt: page?.langlinks?.[0]?.title ?? null };
    };
    if (!wiki?.title) return null;
    if (wiki.lang === "pt") return (await extract("pt", wiki.title)).text;
    const en = await extract("en", wiki.title);
    if (portuguese && en.pt) {
      const pt = await extract("pt", en.pt).catch(() => null);
      if (pt?.text) return pt.text;
    }
    return en.text;
  }

  return { ready: load, find, peek, known, prefetch, apply, details, flushSync, version: () => version };
}

module.exports = { createCoverResolver, similarity, words };
