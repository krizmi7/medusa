// Listas públicas da Steam para a página inicial (sem chave, sem login):
//  - "hot":    mais jogados agora (ISteamChartsService/GetMostPlayedGames)
//  - "weekly": mais vendidos (store.steampowered.com/api/featuredcategories → top_sellers)
// Substituem as listas que o Hydra original recebia do servidor central.
// Cache em memória + arquivo JSON (6 h); sem rede, usa a última lista guardada.
const fs = require("node:fs/promises");
const path = require("node:path");

const TTL = 6 * 3600 * 1000;
const SOURCES = {
  hot: {
    url: "https://api.steampowered.com/ISteamChartsService/GetMostPlayedGames/v1/",
    ids: (body) => (body?.response?.ranks ?? []).map((rank) => rank.appid),
  },
  weekly: {
    url: "https://store.steampowered.com/api/featuredcategories?cc=US&l=english",
    ids: (body) => (body?.top_sellers?.items ?? []).map((item) => item.id),
  },
};

function chartStore(file, httpFetch = fetch) {
  let cache = null;
  const pending = new Map();

  async function load() {
    if (cache) return cache;
    try { cache = JSON.parse(await fs.readFile(file, "utf8")); } catch { cache = {}; }
    return cache;
  }
  async function save() {
    try {
      await fs.mkdir(path.dirname(file), { recursive: true });
      await fs.writeFile(file + ".tmp", JSON.stringify(cache));
      await fs.rename(file + ".tmp", file);
    } catch { /* cache é opcional */ }
  }

  /** IDs (appid) da lista, em ordem. Nunca lança erro: sem rede devolve o cache (ou []). */
  async function ids(kind) {
    const source = SOURCES[kind];
    if (!source) return [];
    const stored = (await load())[kind];
    if (stored && Date.now() - stored.t < TTL) return stored.ids;
    if (pending.has(kind)) return pending.get(kind);
    const job = (async () => {
      try {
        const response = await httpFetch(source.url, { signal: AbortSignal.timeout(15000) });
        if (!response.ok) throw Error("HTTP " + response.status);
        const list = [...new Set(source.ids(await response.json()).map(String).filter((id) => /^\d+$/.test(id)))];
        if (!list.length) throw Error("lista vazia");
        cache[kind] = { ids: list, t: Date.now() };
        await save();
        return list;
      } catch {
        return stored?.ids ?? [];
      } finally {
        pending.delete(kind);
      }
    })();
    pending.set(kind, job);
    return job;
  }

  return { ids };
}

module.exports = { chartStore };
