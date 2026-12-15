import type { GameShop, SteamReviewScore, SteamReviewSummary } from "@types";
import { registerEvent } from "../register-event";
import { isOnline } from "@main/services/connectivity";
import { db, gamesSublevel, levelKeys } from "@main/level";
import { logger } from "@main/services";
import { resolveSteamAppId, steamLanguage } from "@main/services/achievements/achievement-schema";

/**
 * Avaliações públicas da Steam (endpoint appreviews da loja, sem chave e sem login).
 * Cache no LevelDB por 12 h; sem rede, usa o último resultado guardado; sem nada, devolve null
 * (a seção some da tela).
 */
const FRESH_MS = 12 * 60 * 60 * 1000;
const RETRY_MS = 15 * 60 * 1000;
const cacheKey = (appId: string) => `libre.steamReviews2:${appId}`;
const inflight = new Map<string, Promise<SteamReviewSummary | null>>();
const failedAt = new Map<string, number>();

interface QuerySummary {
  review_score?: number;
  total_positive?: number;
  total_negative?: number;
  total_reviews?: number;
}

const HEADERS = {
  Accept: "application/json",
  "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Medusa",
};

async function getJson<T>(url: string): Promise<T | null> {
  // fetch do Node: sem cookies nem agente do Chromium.
  const response = await fetch(url, { signal: AbortSignal.timeout(12_000), headers: HEADERS });
  if (!response.ok) throw Error("HTTP " + response.status);
  const text = await response.text();
  // Em algumas regiões a loja redireciona /appreviews para a página inicial (HTML).
  return text.trimStart().startsWith("{") ? (JSON.parse(text) as T) : null;
}

/**
 * Classificação da Steam a partir da porcentagem e do total (regras públicas da loja),
 * usada quando só o histograma está disponível.
 */
export function steamScore(positivePercent: number, total: number): number {
  if (total < 10) return 0;
  if (positivePercent >= 80) return total >= 500 && positivePercent >= 95 ? 9 : total >= 50 ? 8 : 7;
  if (positivePercent >= 70) return 6;
  if (positivePercent >= 40) return 5;
  if (positivePercent >= 20) return 4;
  return total >= 500 ? 1 : total >= 50 ? 2 : 3;
}

const toScore = (positive: number, negative: number, score?: number): SteamReviewScore | null => {
  const total = positive + negative;
  if (!total) return null;
  const positivePercent = Math.round((positive / total) * 100);
  return { score: score ?? steamScore(positivePercent, total), positivePercent, totalReviews: total };
};

/** Resumo das análises (endpoint appreviews). null = sem análises; undefined = endpoint indisponível. */
async function fetchSummary(appId: string, language: string): Promise<SteamReviewScore | null | undefined> {
  const body = await getJson<{ success?: number; query_summary?: QuerySummary }>(
    `https://store.steampowered.com/appreviews/${appId}?json=1&filter=all&purchase_type=all` +
      `&num_per_page=0&language=${encodeURIComponent(language)}`
  );
  if (!body || body.success !== 1 || !body.query_summary) return undefined;
  const summary = body.query_summary;
  return toScore(Number(summary.total_positive ?? 0), Number(summary.total_negative ?? 0), Number(summary.review_score ?? 0));
}

/**
 * Fonte principal: API pública da loja (IStoreBrowseService/GetItems, a mesma das capas). Traz o
 * resumo de todas as análises e o recorte no idioma do usuário, com a classificação oficial.
 */
async function fetchStoreItem(appId: string, language: string) {
  const input = {
    ids: [{ appid: Number(appId) }],
    context: { language, country_code: language === "brazilian" ? "BR" : "US" },
    data_request: { include_reviews: true },
  };
  type Summary = { review_count?: number; percent_positive?: number; review_score?: number };
  const body = await getJson<{
    response?: { store_items?: { reviews?: { summary_filtered?: Summary; summary_language_specific?: Summary } }[] };
  }>("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=" + encodeURIComponent(JSON.stringify(input)));
  const reviews = body?.response?.store_items?.[0]?.reviews;
  if (!body?.response) return undefined;
  const toResult = (summary?: Summary): SteamReviewScore | null => {
    const total = Number(summary?.review_count ?? 0);
    if (!total) return null;
    const percent = Number(summary?.percent_positive ?? 0);
    return { score: Number(summary?.review_score ?? steamScore(percent, total)), positivePercent: percent, totalReviews: total };
  };
  return { overall: toResult(reviews?.summary_filtered), local: language === "english" ? null : toResult(reviews?.summary_language_specific) };
}

/** Plano B: histograma público (recomendações por mês, todos os idiomas). */
async function fetchHistogram(appId: string): Promise<SteamReviewScore | null> {
  const body = await getJson<{
    success?: number;
    results?: { rollups?: { recommendations_up?: number; recommendations_down?: number }[] };
  }>(`https://store.steampowered.com/appreviewhistogram/${appId}?l=english&review_score_preference=0`);
  if (!body || body.success !== 1) return null;
  let up = 0;
  let down = 0;
  for (const rollup of body.results?.rollups ?? []) {
    up += Number(rollup.recommendations_up ?? 0);
    down += Number(rollup.recommendations_down ?? 0);
  }
  return toScore(up, down);
}

async function loadReviews(appId: string): Promise<SteamReviewSummary | null> {
  const cached = await db
    .get<string, SteamReviewSummary>(cacheKey(appId), { valueEncoding: "json" })
    .catch(() => null);
  if (cached && Date.now() - cached.fetchedAt < FRESH_MS) return cached;
  const failed = failedAt.get(appId);
  if (failed && Date.now() - failed < RETRY_MS) return cached ?? null;

  try {
    const languageCode = await steamLanguage();
    // 1) API da loja (GetItems)  2) /appreviews  3) histograma (algumas regiões redirecionam o 2).
    const store = await fetchStoreItem(appId, languageCode).catch(() => undefined);
    let overall: SteamReviewScore | null = store?.overall ?? null;
    let local: SteamReviewScore | null = store?.local ?? null;
    if (store === undefined) {
      const summary = await fetchSummary(appId, "all").catch(() => undefined);
      overall = summary === undefined ? await fetchHistogram(appId) : summary;
      local =
        summary !== undefined && overall && languageCode !== "english"
          ? ((await fetchSummary(appId, languageCode).catch(() => null)) ?? null)
          : null;
    }
    if (!overall) {
      // Jogo sem análises (ou fora da loja): nada a mostrar; só pergunta de novo mais tarde.
      failedAt.set(appId, Date.now());
      return null;
    }
    const result: SteamReviewSummary = {
      appId,
      overall,
      language: local ? { ...local, code: languageCode } : null,
      fetchedAt: Date.now(),
    };
    await db.put<string, SteamReviewSummary>(cacheKey(appId), result, { valueEncoding: "json" }).catch(() => {});
    failedAt.delete(appId);
    return result;
  } catch (error) {
    failedAt.set(appId, Date.now());
    logger.warn("Avaliações da Steam indisponíveis", appId, error instanceof Error ? error.message : error);
    return cached ?? null;
  }
}

const getSteamReviews = async (
  _event: Electron.IpcMainInvokeEvent,
  objectId: string,
  shop: GameShop
): Promise<SteamReviewSummary | null> => {
  const game =
    shop === "steam"
      ? null
      : await gamesSublevel.get(levelKeys.game(shop, objectId)).catch(() => null);
  const appId = resolveSteamAppId(game ?? { shop, objectId, executablePath: null });
  if (!appId) return null;
  // Sem internet a seção fica oculta (volta sozinha com a conexão).
  if (!(await isOnline())) return null;
  let job = inflight.get(appId);
  if (!job) {
    job = loadReviews(appId).finally(() => inflight.delete(appId));
    inflight.set(appId, job);
  }
  return job;
};

registerEvent("getSteamReviews", getSteamReviews);
