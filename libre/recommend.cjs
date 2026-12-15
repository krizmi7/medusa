// Recomendações da página inicial do Hydra Livre.
//
// O Hydra original recebe as listas prontas do servidor central (mais baixados entre os usuários
// dele). Aqui não há servidor: tudo é calculado no PC cruzando
//   - o catálogo das FONTES instaladas pelo usuário (só entra jogo que tem download),
//   - metadados públicos da loja Steam (tags com peso, categorias, franquia, análises, lançamento),
//   - estatísticas públicas de conquistas da Steam (quantas são e quantos jogadores têm cada uma),
//   - a biblioteca do usuário (tempo jogado, última vez que jogou, favoritos).
//
// Cada lista tem um critério próprio — nenhuma reaproveita a ordenação de outra:
//   foryou        "Para você": semelhança de conteúdo com o que o usuário JOGA (perfil de tags
//                 TF-IDF ponderado por horas, recência e favoritos), com piso de qualidade e
//                 diversificação MMR (não repete franquia nem enche de um gênero só).
//   popular       "Populares": alcance (nº de análises, escala log) + aprovação + lançamento recente
//                 + disponibilidade nas fontes. Sem personalização.
//   achievements  "Pra platinar": jogos com conquistas Steam cuja platina é alcançável — conquista
//                 mais rara e mediana de desbloqueio altas, quantidade de conquistas razoável,
//                 jogo bem avaliado, com imagens/descrição e esquema público de conquistas
//                 (o mesmo que o sistema de conquistas local do Hydra Livre usa).
//   featured      destaque do topo: os primeiros de "Para você" com imagem grande e descrição.

const DAY = 24 * 3600 * 1000;
const YEAR = 365 * DAY;
const GAME = 0; // StoreItem.type da Steam: 0 = jogo (DLC, trilhas etc. ficam de fora)
const ACHIEVEMENTS = 22; // categoria "Conquistas Steam"
const TAG_EARLY_ACCESS = 493;
const TAG_FREE_TO_PLAY = 113;
const TAG_MMO = 128;
const SINGLE_PLAYER = 2; // categoria "Um jogador": platina que não depende de partidas online

const norm = (x) => String(x ?? "").normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().replace(/&/g, " and ").replace(/'/g, "").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
const ROMAN = { ii: "2", iii: "3", iv: "4", v: "5", vi: "6", vii: "7", viii: "8", ix: "9", x: "10" };
const EDITION = /\b(?:the\s+)?(?:digital\s+)?(?:deluxe|ultimate|complete|definitive|gold|goty|game of the year|premium|special|collectors?|enhanced|anniversary|directors cut|standard|legendary|remastered|remaster|hd|remake|redux|reloaded)(?:\s+(?:edition|version|cut|collection))?\s*$/;

/** Mesmo jogo em outra edição: "Grand Theft Auto V Enhanced" ~ "Grand Theft Auto V". */
function baseKey(name) {
  let k = norm(name).split(" ").map((w) => ROMAN[w] ?? w).join(" ");
  for (let i = 0; i < 3; i++) { const z = k.replace(EDITION, "").trim(); if (!z || z === k) break; k = z; }
  return k;
}
/** Série/franquia: a franquia informada pela Steam ou o nome sem número/subtítulo ("Resident Evil 4" → "resident evil"). */
function seriesKey(meta, name) {
  if (meta?.franchise) return "f:" + norm(meta.franchise);
  const head = String(name ?? "").split(/\s*[:–—]\s+|\s+-\s+/)[0];
  const words = norm(head).replace(/^the /, "").split(" ").filter(Boolean);
  while (words.length > 1 && /^(\d+|ii|iii|iv|v|vi|vii|viii|ix|x|zero)$/.test(words[words.length - 1])) words.pop();
  // Sem franquia informada: as duas primeiras palavras ("Resident Evil Village" ~ "Resident Evil 4").
  return "s:" + words.slice(0, 2).join(" ");
}

function latestUpload(rows) {
  let best = 0;
  for (const row of rows) {
    const t = Date.parse(row.uploadDate || row.firstSeen || "") || 0;
    if (t > best) best = t;
  }
  return best;
}

/** Aprovação 0..1 (média bayesiana da % positiva, puxada para 70%) e alcance 0..1 (log do nº de análises). */
function qualityOf(meta) {
  const r = meta?.reviews;
  if (!r || !r.count) return { quality: 0.5, popularity: 0, count: 0, percent: 0 };
  const m = 200;
  const quality = ((r.percent / 100) * r.count + 0.7 * m) / (r.count + m);
  const popularity = Math.min(1, Math.log10(r.count + 1) / 6);
  return { quality, popularity, count: r.count, percent: r.percent };
}

/** Vetor de tags: peso da tag na Steam (votos dos jogadores) × raridade da tag no catálogo (IDF). */
function vectorOf(meta, idf) {
  const v = new Map();
  const tags = meta?.tags ?? [];
  const top = Math.max(1, ...tags.map(([, w]) => w || 0));
  tags.forEach(([tag, weight], rank) => {
    const strength = weight ? weight / top : 1 / (1 + 0.25 * rank);
    const w = (idf.get(tag) ?? 0) * strength;
    if (w > 0) v.set(tag, w);
  });
  return v;
}
const length = (v) => Math.sqrt([...v.values()].reduce((sum, x) => sum + x * x, 0)) || 1;
function cosine(a, b) {
  let dot = 0;
  const [small, big] = a.size < b.size ? [a, b] : [b, a];
  for (const [k, x] of small) {
    const y = big.get(k);
    if (y) dot += x * y;
  }
  return dot / (length(a) * length(b));
}

/**
 * Seleção gulosa com MMR (Maximal Marginal Relevance): a cada passo escolhe o item que equilibra
 * pontuação e diferença em relação ao que já foi escolhido. Jogos da mesma franquia/edição são
 * barrados (no máximo `perSeries` por série, nunca duas edições do mesmo jogo).
 */
function selectDiverse(list, { lambda = 0.75, limit = 120, perSeries = 1, pool = 400 } = {}) {
  const rest = list.slice(0, pool);
  const out = [];
  const series = new Map();
  const bases = new Set();
  while (rest.length && out.length < limit) {
    let bestIndex = -1, bestValue = -Infinity;
    for (let i = 0; i < rest.length; i++) {
      const c = rest[i];
      if (bases.has(c.base) || (series.get(c.series) ?? 0) >= perSeries) continue;
      let redundancy = 0;
      for (const chosen of out.slice(-12)) redundancy = Math.max(redundancy, cosine(c.vector, chosen.vector));
      const value = lambda * c.score - (1 - lambda) * redundancy;
      if (value > bestValue) { bestValue = value; bestIndex = i; }
    }
    if (bestIndex < 0) break;
    const [c] = rest.splice(bestIndex, 1);
    out.push(c);
    bases.add(c.base);
    series.set(c.series, (series.get(c.series) ?? 0) + 1);
  }
  return out;
}

/**
 * @param {object} input
 * @param {string[]} input.ids                  IDs do catálogo que têm download nas fontes
 * @param {(id:string)=>object[]} input.repacks
 * @param {(id:string)=>any} input.meta         metadados Steam em cache (ou null)
 * @param {(id:string)=>any} [input.achievements] estatísticas de conquistas em cache (ou null)
 * @param {(id:string)=>string|null} [input.title]
 * @param {(id:string)=>boolean} [input.hasArt] o jogo tem imagem grande (hero) na loja
 * @param {{id:string,title?:string,playtimeMs?:number,lastPlayed?:number,favorite?:boolean}[]} input.library
 * @param {Map<number,string>} [input.tagNames]
 * @param {number} [input.now]
 */
function buildRecommendations({ ids, repacks, meta, achievements = () => null, title = () => null, hasArt = () => true, library, tagNames = new Map(), now = Date.now() }) {
  const owned = new Set(library.map((g) => String(g.id)));
  const candidates = [];
  for (const id of ids) {
    const rows = repacks(id);
    if (!rows.length || !/^\d+$/.test(id)) continue;
    const m = meta(id);
    if (!m) continue;
    if (m.type !== null && m.type !== undefined && m.type !== GAME) continue;
    if (m.adult) continue;
    const name = m.name ?? title(id) ?? "";
    candidates.push({
      id, meta: m, rows, name,
      latest: latestUpload(rows),
      sources: new Set(rows.map((r) => r.downloadSourceName)).size,
      base: baseKey(name), series: seriesKey(m, name),
      tagSet: new Set((m.tags ?? []).map(([tag]) => tag)),
    });
  }

  // IDF das tags dentro do catálogo do usuário: tags muito comuns ("Um jogador") pesam pouco.
  const df = new Map();
  for (const c of candidates) for (const tag of c.tagSet) df.set(tag, (df.get(tag) ?? 0) + 1);
  const total = Math.max(1, candidates.length);
  const idf = new Map([...df].map(([tag, n]) => [tag, Math.log(1 + total / (1 + n))]));

  // Perfil do usuário: tags dos jogos da biblioteca, pesadas pelo quanto ele realmente joga.
  const profile = new Map();
  const ownedBases = new Set();
  let profileGames = 0;
  for (const game of library) {
    const m = meta(String(game.id));
    const name = m?.name ?? game.title ?? "";
    if (name) ownedBases.add(baseKey(name));
    if (!m?.tags?.length) continue;
    const hours = (game.playtimeMs ?? 0) / 3600000;
    const recent = game.lastPlayed && now - game.lastPlayed < 30 * DAY;
    // Aberto por poucos minutos e abandonado pesa pouco; muito jogado, recente ou favorito pesa mais.
    let weight = hours < 0.25 && !game.favorite && !recent ? 0.3 : 1 + Math.log1p(hours);
    if (game.favorite) weight *= 1.6;
    if (recent) weight *= 1.3;
    for (const [tag, x] of vectorOf(m, idf)) profile.set(tag, (profile.get(tag) ?? 0) + x * weight);
    profileGames++;
  }
  const hasProfile = profile.size > 0;

  for (const c of candidates) {
    Object.assign(c, qualityOf(c.meta));
    const years = c.meta.release ? (now - c.meta.release * 1000) / YEAR : 10;
    c.years = years;
    c.recency = Math.exp(-Math.max(0, years) / 4);
    c.vector = vectorOf(c.meta, idf);
    c.similarity = hasProfile && c.vector.size ? cosine(profile, c.vector) : 0;
  }
  const fresh = candidates.filter((c) => !owned.has(c.id) && !ownedBases.has(c.base));

  // ---- Para você ----------------------------------------------------------------------------
  let foryou;
  if (hasProfile) {
    const best = Math.max(0, ...fresh.map((c) => c.similarity));
    // Só o que é de fato parecido (relativo ao melhor casamento) e bem recebido pelos jogadores.
    const floor = Math.max(0.12, best * 0.45);
    const pool = fresh
      .filter((c) => c.similarity >= floor && c.count >= 50 && c.percent >= 65)
      .map((c) => ({ ...c, score: c.similarity * (0.6 + 0.4 * c.quality) + 0.08 * c.popularity }))
      .sort((a, b) => b.score - a.score);
    foryou = selectDiverse(pool, { lambda: 0.72, perSeries: 1 });
  } else {
    // Sem histórico ainda: vitrine variada dos jogos mais bem avaliados, um gênero principal por vez.
    const pool = fresh
      .filter((c) => c.count >= 1000 && c.percent >= 85)
      .map((c) => ({ ...c, score: c.quality }))
      .sort((a, b) => b.score - a.score);
    foryou = selectDiverse(pool, { lambda: 0.55, perSeries: 1 });
  }

  // ---- Populares ----------------------------------------------------------------------------
  const popular = selectDiverse(
    fresh
      .filter((c) => c.count >= 500 && c.percent >= 70)
      .map((c) => ({ ...c, score: 0.5 * c.popularity + 0.3 * c.quality + 0.12 * c.recency + 0.08 * Math.min(1, c.sources / 2) }))
      .sort((a, b) => b.score - a.score),
    { lambda: 0.92, perSeries: 1 },
  );

  // ---- Pra platinar -------------------------------------------------------------------------
  const platinumEligible = (c) => (c.meta.features ?? []).includes(ACHIEVEMENTS) && c.count >= 200 && c.percent >= 75
    && (!(c.meta.players ?? []).length || c.meta.players.includes(SINGLE_PLAYER))
    && !c.tagSet.has(TAG_EARLY_ACCESS) && !c.tagSet.has(TAG_MMO) && !c.tagSet.has(TAG_FREE_TO_PLAY);
  const platinum = [];
  for (const c of fresh) {
    if (!platinumEligible(c)) continue;
    const a = achievements(c.id);
    if (!a || !a.n || a.n < 5 || a.n > 250 || a.rarest == null) continue;
    if (a.rarest < 0.5) continue; // conquista que quase ninguém tem (online morto, bug, sorte extrema)
    // Facilidade: a conquista mais rara diz se a platina é viável; a mediana, se o caminho é tranquilo.
    const ease = 0.6 * Math.min(1, a.rarest / 15) + 0.4 * Math.min(1, a.median / 50);
    // Quantidade confortável: 10 a 60 conquistas; abaixo é trivial, acima vira maratona.
    const countFit = a.n < 10 ? 0.6 + 0.04 * (a.n - 5) : a.n <= 60 ? 1 : Math.max(0.2, 1 - (a.n - 60) / 190);
    const presentation = (hasArt(c.id) ? 0.6 : 0) + (c.meta.desc ? 0.4 : 0);
    const score = 0.38 * ease + 0.24 * c.quality + 0.14 * c.popularity + 0.14 * countFit + 0.10 * presentation;
    platinum.push({ ...c, ach: a, score });
  }
  platinum.sort((a, b) => b.score - a.score);
  const achievementsList = selectDiverse(platinum, { lambda: 0.9, perSeries: 1 });

  const lists = { foryou, popular, achievements: achievementsList, featured: foryou };

  const describe = (c) => ({
    id: c.id,
    tags: (c.meta?.tags ?? []).slice().sort((a, b) => (b[1] ?? 0) - (a[1] ?? 0)).slice(0, 3).map(([tag]) => tagNames.get(tag)).filter(Boolean),
    reviewPercent: c.meta?.reviews?.count ? c.meta.reviews.percent : null,
    reviewScore: c.meta?.reviews?.score ?? null,
    reviewLabel: c.meta?.reviews?.label ?? null,
    releaseYear: c.meta?.release ? new Date(c.meta.release * 1000).getFullYear() : null,
    platinumAchievementCount: c.ach?.n ?? null,
    platinumRarestPercent: c.ach?.rarest ?? null,
  });

  return {
    hasProfile,
    profileGames,
    candidates: candidates.length,
    /** Candidatos a "Pra platinar" (para buscar as estatísticas de conquistas em segundo plano). */
    achievementCandidates(limit = 150) {
      return fresh
        .filter(platinumEligible)
        .sort((a, b) => b.quality + b.popularity - (a.quality + a.popularity))
        .slice(0, limit)
        .map((c) => c.id);
    },
    list(kind, { skip = 0, take = 12 } = {}) {
      const list = lists[kind] ?? lists.popular;
      return list.slice(skip, skip + take).map(describe);
    },
    size: (kind) => (lists[kind] ?? []).length,
  };
}

module.exports = { buildRecommendations, qualityOf, cosine, baseKey, seriesKey, selectDiverse };
