// Medusa — progressão local (nível e XP), sem contas nem serviços externos.
//
// Regras:
//  - Cada conquista desbloqueada vale XP pela RARIDADE: a % pública de jogadores da Steam que a
//    desbloquearam (vem do esquema de conquistas já guardado no PC, então funciona offline).
//    A curva é contínua: interpolação no logaritmo da % entre pontos de referência, então duas
//    conquistas com 26% e 24% valem quase o mesmo (sem degraus bruscos entre as faixas).
//  - Conquista sem dado público: vale a mediana das conquistas conhecidas do mesmo jogo; sem
//    nenhum dado no jogo, um valor neutro (equivalente a "Incomum").
//  - Platinar (todas as conquistas do jogo) dá um bônus que cresce com a quantidade e com a
//    raridade das conquistas do jogo.
//  - O XP fica gravado no livro de registros no momento em que é concedido: mudanças futuras na
//    % global não alteram o que já foi ganho. A chave de cada registro é jogo + conquista, então
//    reinstalar, restaurar saves ou sincronizar nunca concede XP duas vezes.
//  - Nível: curva progressiva (cada nível pede um pouco mais que o anterior).

/** Pontos de referência da curva: [% de jogadores, XP]. */
const ANCHORS = [
  [100, 8],
  [50, 10],
  [25, 25],
  [10, 50],
  [3, 100],
  [1, 200],
  [0.1, 350],
];

const TIERS = [
  { id: "comum", label: "Comum", min: 50 },
  { id: "incomum", label: "Incomum", min: 25 },
  { id: "rara", label: "Rara", min: 10 },
  { id: "epica", label: "Épica", min: 3 },
  { id: "lendaria", label: "Lendária", min: 1 },
  { id: "mitica", label: "Mítica", min: 0 },
];
const UNKNOWN_TIER = { id: "desconhecida", label: "Sem dados públicos" };
/** XP de uma conquista sem nenhum dado público no jogo (equivale a "Incomum"). */
const NEUTRAL_XP = 25;
const PLATINUM_CAP = 4000;

const clamp = (value, min, max) => Math.min(max, Math.max(min, value));

/** XP de uma conquista pela % global de desbloqueio (null se a % não for um número). */
function xpForPercent(percent) {
  const p = Number(percent);
  if (!Number.isFinite(p) || p < 0) return null;
  const value = clamp(p, ANCHORS[ANCHORS.length - 1][0], 100);
  for (let i = 0; i < ANCHORS.length - 1; i++) {
    const [p1, x1] = ANCHORS[i];
    const [p2, x2] = ANCHORS[i + 1];
    if (value <= p1 && value >= p2) {
      const t = (Math.log(p1) - Math.log(value)) / (Math.log(p1) - Math.log(p2));
      return Math.round(x1 + t * (x2 - x1));
    }
  }
  return ANCHORS[ANCHORS.length - 1][1];
}

/** Faixa de raridade para exibição. */
function tierFor(percent) {
  const p = Number(percent);
  if (percent === null || percent === undefined || !Number.isFinite(p)) return UNKNOWN_TIER;
  return TIERS.find((tier) => p >= tier.min) ?? TIERS[TIERS.length - 1];
}

/** XP necessário para ir do nível `level` ao seguinte. */
function xpToNext(level) {
  return Math.round(100 + 75 * Math.pow(Math.max(0, level - 1), 1.4));
}

/** Nível, XP dentro do nível e XP do próximo nível para um total acumulado. */
function levelInfo(total) {
  let level = 1;
  let rest = Math.max(0, Math.floor(total || 0));
  while (level < 999 && rest >= xpToNext(level)) {
    rest -= xpToNext(level);
    level++;
  }
  const sum = Math.max(0, Math.floor(total || 0));
  // Tudo também em XP TOTAL, para a interface não misturar "XP dentro do nível" com o total:
  // levelStart = XP total em que o nível atual começa; nextLevelAt = XP total do próximo nível.
  const levelStart = sum - rest;
  return { level, xpInLevel: rest, xpForNext: xpToNext(level), total: sum, levelStart, nextLevelAt: levelStart + xpToNext(level) };
}

/** Bônus de platina: base + parte do XP das conquistas do jogo + um tanto por conquista. */
function platinumBonus(achievementXps, count) {
  const sum = achievementXps.reduce((acc, x) => acc + (Number(x) || 0), 0);
  return Math.min(PLATINUM_CAP, Math.round(100 + 0.4 * sum + 3 * Math.max(0, count)));
}

const median = (values) => {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
};

function emptyLedger() {
  return { v: 1, awards: {}, plat: {}, games: {}, updatedAt: 0 };
}

function normalizeLedger(value) {
  const ledger = emptyLedger();
  if (!value || typeof value !== "object") return ledger;
  for (const [key, award] of Object.entries(value.awards ?? {})) {
    if (award && Number.isFinite(award.x) && typeof award.g === "string") ledger.awards[key] = award;
  }
  for (const [key, plat] of Object.entries(value.plat ?? {})) {
    if (plat && Number.isFinite(plat.x)) ledger.plat[key] = plat;
  }
  for (const [key, title] of Object.entries(value.games ?? {})) {
    if (typeof title === "string") ledger.games[key] = title.slice(0, 200);
  }
  ledger.updatedAt = Number(value.updatedAt) || 0;
  return ledger;
}

const awardKey = (gameKey, name) => `${gameKey}|${String(name).trim().toUpperCase()}`;
const achievementId = (name) => String(name ?? "").trim().toUpperCase();

/**
 * Identidade do JOGO para o XP. O mesmo jogo pode aparecer com chaves diferentes no livro: foi
 * removido e adicionado de novo (novo objectId de jogo personalizado) ou entrou pela loja e também
 * como personalizado ("custom:…" e "steam:1388880" do mesmo Doki Doki). Antes, cada chave ganhava o
 * XP de novo — o total do perfil somava conquistas repetidas e não batia com a página de
 * conquistas. A identidade é o título normalizado (sem acentos, pontuação e maiúsculas); sem
 * título conhecido, a própria chave. Letras de qualquer alfabeto contam: só com a-z, "Готика 2" e
 * "Сталкер 2" viravam ambos "2" e o segundo jogo ficava sem XP e sem platina.
 */
function normalizeTitle(title) {
  return String(title ?? "")
    .replace(/[™®©]/g, "")
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "");
}

function gameIdentity(ledger, gameKey) {
  const title = normalizeTitle(ledger?.games?.[gameKey]);
  return title ? `t:${title}` : `k:${gameKey}`;
}

/** Registros únicos por (jogo, conquista): o primeiro concedido vale; repetições são ignoradas. */
function uniqueAwards(ledger) {
  const unique = new Map();
  const entries = Object.entries(ledger.awards).sort((a, b) => (a[1].t || 0) - (b[1].t || 0) || a[0].localeCompare(b[0]));
  for (const [key, award] of entries) {
    const name = key.slice(key.indexOf("|") + 1);
    const id = `${gameIdentity(ledger, award.g)}|${achievementId(name)}`;
    if (!unique.has(id)) unique.set(id, { key, award });
  }
  return [...unique.values()];
}

/** Platinas únicas por jogo. */
function uniquePlatinums(ledger) {
  const unique = new Map();
  for (const [key, plat] of Object.entries(ledger.plat).sort((a, b) => (a[1].t || 0) - (b[1].t || 0))) {
    const id = gameIdentity(ledger, key);
    if (!unique.has(id)) unique.set(id, [key, plat]);
  }
  return [...unique.values()];
}

/** XP já concedido para esta conquista deste jogo (por qualquer chave do mesmo jogo), ou null. */
function grantedAward(ledger, gameKey, name) {
  const own = ledger.awards[awardKey(gameKey, name)];
  if (own) return own;
  const identity = gameIdentity(ledger, gameKey);
  const id = achievementId(name);
  for (const [key, award] of Object.entries(ledger.awards)) {
    if (achievementId(key.slice(key.indexOf("|") + 1)) === id && gameIdentity(ledger, award.g) === identity) return award;
  }
  return null;
}

/**
 * XP que uma conquista vale para este jogo, pela mesma regra da concessão: a % dela; sem %, a
 * mediana das % conhecidas do jogo; sem nenhuma, o valor neutro. Usado para mostrar o XP das
 * conquistas ainda bloqueadas com o mesmo número que elas vão render.
 */
function projectedXp(schema, name) {
  const definition = (schema ?? []).find((item) => achievementId(item?.name) === achievementId(name));
  const own = Number(definition?.percent);
  if (definition && Number.isFinite(own) && own >= 0) return { xp: xpForPercent(own), estimated: false };
  const known = (schema ?? []).map((item) => Number(item?.percent)).filter((p) => Number.isFinite(p) && p >= 0);
  const fallback = median(known);
  return { xp: fallback === null ? NEUTRAL_XP : xpForPercent(fallback), estimated: true };
}

/**
 * Concede o XP que falta para um jogo. Muta o livro e devolve o que foi concedido agora:
 * { awards: [{ name, xp, tier, percent, unlockTime }], platinum: { xp, count } | null }.
 * schema: [{ name, displayName, percent }]; unlocked: [{ name, unlockTime }].
 */
function evaluateGame(ledger, gameKey, title, schema, unlocked, now = Date.now()) {
  const definitions = new Map((schema ?? []).map((item) => [String(item.name).trim().toUpperCase(), item]));
  const known = (schema ?? []).map((item) => Number(item.percent)).filter((p) => Number.isFinite(p) && p >= 0);
  const fallbackPercent = median(known);
  const awards = [];

  if (title) ledger.games[gameKey] = String(title).slice(0, 200);

  for (const item of unlocked ?? []) {
    const name = typeof item?.name === "string" ? item.name.trim() : "";
    if (!name) continue;
    const key = awardKey(gameKey, name);
    // Já concedida (por esta chave ou por outra do mesmo jogo): não concede XP de novo.
    if (grantedAward(ledger, gameKey, name)) continue;
    const definition = definitions.get(name.toUpperCase());
    const ownPercent = Number(definition?.percent);
    const hasOwn = Number.isFinite(ownPercent) && ownPercent >= 0;
    const percent = hasOwn ? ownPercent : fallbackPercent;
    const xp = percent === null ? NEUTRAL_XP : xpForPercent(percent);
    const tier = hasOwn ? tierFor(ownPercent) : UNKNOWN_TIER;
    ledger.awards[key] = {
      x: xp,
      r: tier.id,
      p: hasOwn ? Math.round(ownPercent * 10) / 10 : null,
      t: Number(item.unlockTime) || now,
      g: gameKey,
    };
    awards.push({ name, xp, tier, percent: hasOwn ? ownPercent : null, unlockTime: Number(item.unlockTime) || now });
  }

  let platinum = null;
  const total = definitions.size;
  const identity = gameIdentity(ledger, gameKey);
  const alreadyPlatinum = Object.keys(ledger.plat).some((key) => key === gameKey || gameIdentity(ledger, key) === identity);
  if (total > 0 && !alreadyPlatinum) {
    const unlockedNames = new Set((unlocked ?? []).map((item) => String(item?.name ?? "").trim().toUpperCase()));
    const complete = [...definitions.keys()].every((name) => unlockedNames.has(name));
    if (complete) {
      const xps = [...definitions.keys()].map((name) => grantedAward(ledger, gameKey, name)?.x ?? 0);
      const xp = platinumBonus(xps, total);
      ledger.plat[gameKey] = { x: xp, n: total, t: now };
      platinum = { xp, count: total };
    }
  }

  if (awards.length || platinum) ledger.updatedAt = now;
  return { awards, platinum };
}

/** Resumo para o perfil. */
function summarize(ledger) {
  const unique = uniqueAwards(ledger);
  const awards = unique.map((entry) => entry.award);
  const plats = uniquePlatinums(ledger);
  const achievementXp = awards.reduce((acc, a) => acc + a.x, 0);
  const platinumXp = plats.reduce((acc, [, p]) => acc + p.x, 0);
  const total = achievementXp + platinumXp;
  const tiers = Object.fromEntries([...TIERS, UNKNOWN_TIER].map((tier) => [tier.id, 0]));
  for (const award of awards) tiers[award.r] = (tiers[award.r] ?? 0) + 1;
  return {
    ...levelInfo(total),
    // Composição do total (para a interface explicar o número): XP das conquistas + bônus de platina.
    achievementXp,
    platinumXp,
    duplicatesIgnored: Object.keys(ledger.awards).length - awards.length,
    achievements: awards.length,
    platinums: plats.length,
    platinumGames: plats
      .sort((a, b) => b[1].t - a[1].t)
      .map(([key, p]) => ({ key, title: ledger.games[key] ?? key, xp: p.x, count: p.n, at: p.t })),
    tiers,
  };
}

/**
 * Junta dois livros (PC + Google Drive). União por chave; numa chave presente nos dois, vale o
 * registro local (o XP de um registro nunca muda depois de concedido).
 * Devolve { ledger, gained, remoteMissing }: gained = o local ganhou registros;
 * remoteMissing = o remoto não tem tudo o que o local tem (precisa enviar).
 */
function mergeLedgers(localValue, remoteValue) {
  const local = normalizeLedger(localValue);
  const remote = normalizeLedger(remoteValue);
  let gained = false;
  let remoteMissing = false;
  for (const [key, award] of Object.entries(remote.awards)) {
    if (!local.awards[key]) {
      local.awards[key] = award;
      gained = true;
    }
  }
  for (const [key, plat] of Object.entries(remote.plat)) {
    if (!local.plat[key]) {
      local.plat[key] = plat;
      gained = true;
    }
  }
  for (const [key, title] of Object.entries(remote.games)) if (!local.games[key]) local.games[key] = title;
  for (const key of Object.keys(local.awards)) if (!remote.awards[key]) remoteMissing = true;
  for (const key of Object.keys(local.plat)) if (!remote.plat[key]) remoteMissing = true;
  if (gained) local.updatedAt = Math.max(local.updatedAt, remote.updatedAt, Date.now());
  return { ledger: local, gained, remoteMissing };
}

module.exports = {
  ANCHORS,
  TIERS,
  UNKNOWN_TIER,
  NEUTRAL_XP,
  xpForPercent,
  tierFor,
  xpToNext,
  levelInfo,
  platinumBonus,
  emptyLedger,
  normalizeLedger,
  awardKey,
  normalizeTitle,
  gameIdentity,
  grantedAward,
  projectedXp,
  evaluateGame,
  summarize,
  mergeLedgers,
};
