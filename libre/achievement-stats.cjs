// Estatísticas públicas de conquistas da Steam, para a lista "Pra platinar".
// Fonte: IPlayerService/GetGameAchievements (API pública da Steam, sem chave): para cada conquista
// devolve o nome, se é oculta e a % de jogadores que a desbloquearam. Guardamos só o resumo:
//   n       quantidade de conquistas
//   rarest  % da conquista mais rara (define se a platina é viável)
//   median  % mediana (quão tranquilo é o caminho)
//   hidden  fração de conquistas ocultas
// Cache local de 30 dias; consultas lentas e em segundo plano.
const fs = require("node:fs/promises");
const path = require("node:path");

const API = "https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?language=english&appid=";
const TTL = 30 * 24 * 3600 * 1000;
const MISS_TTL = 7 * 24 * 3600 * 1000;

function summarize(list) {
  const percents = list
    .map((a) => Number.parseFloat(a?.player_percent_unlocked))
    .filter((x) => Number.isFinite(x))
    .sort((a, b) => a - b);
  if (!list.length) return { n: 0 };
  const mid = percents.length ? (percents.length % 2 ? percents[(percents.length - 1) / 2] : (percents[percents.length / 2 - 1] + percents[percents.length / 2]) / 2) : null;
  return {
    n: list.length,
    rarest: percents.length ? Math.round(percents[0] * 10) / 10 : null,
    median: mid == null ? null : Math.round(mid * 10) / 10,
    hidden: Math.round((list.filter((a) => a?.hidden).length / list.length) * 100) / 100,
  };
}

function achievementStats(file, httpFetch = fetch) {
  let map = null, timer = null, version = 0, running = null;
  async function load() {
    if (map) return;
    try { map = new Map(Object.entries(JSON.parse(await fs.readFile(file, "utf8")))); }
    catch { map = new Map(); }
  }
  function save() {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        await fs.mkdir(path.dirname(file), { recursive: true });
        const tmp = file + ".tmp";
        await fs.writeFile(tmp, JSON.stringify(Object.fromEntries(map)));
        await fs.rename(tmp, file);
      } catch { /* cache opcional */ }
    }, 2000);
  }
  const fresh = (e, now) => e && now - e.t < (e.miss ? MISS_TTL : TTL);
  async function fetchOne(appid) {
    const res = await httpFetch(API + encodeURIComponent(appid), { signal: AbortSignal.timeout(15000) });
    if (!res.ok) throw Error("Steam HTTP " + res.status);
    const list = (await res.json())?.response?.achievements;
    const entry = Array.isArray(list) ? { ...summarize(list), t: Date.now() } : { miss: true, t: Date.now() };
    map.set(String(appid), entry);
    version++;
    save();
    return entry;
  }
  /**
   * Busca (em segundo plano, poucas por vez) as estatísticas que faltam. Interrompe quando
   * shouldContinue() for falso (ex.: sem internet). Devolve quantas foram atualizadas.
   */
  function ensure(ids, { concurrency = 3, delayMs = 250, shouldContinue = () => true } = {}) {
    if (running) return running;
    running = (async () => {
      await load();
      const now = Date.now();
      const queue = [...new Set(ids.map(String))].filter((id) => /^\d+$/.test(id) && !fresh(map.get(id), now));
      let done = 0;
      const worker = async () => {
        while (queue.length && shouldContinue()) {
          const id = queue.shift();
          try { await fetchOne(id); done++; } catch { /* tenta de novo numa próxima vez */ }
          await new Promise((resolve) => setTimeout(resolve, delayMs));
        }
      };
      await Promise.all(Array.from({ length: concurrency }, worker));
      return done;
    })().finally(() => { running = null; });
    return running;
  }
  /** Resumo em cache (sem rede), ou null. */
  function peek(id) { const e = map?.get(String(id)); return e && !e.miss ? e : null; }
  return { ready: load, ensure, peek, version: () => version, fetchOne };
}

module.exports = { achievementStats, summarize };
