/**
 * Recomendações da página inicial (ver libre/recommend.cjs para o algoritmo).
 * Cruza o catálogo das fontes instaladas com os metadados públicos da Steam e a biblioteca.
 * O resultado fica em memória até mudar o catálogo, os metadados ou a biblioteca.
 */
import i18next from "i18next";
import { gamesSublevel } from "@main/level";
import type { Game } from "@types";
import { logger } from "./logger";
import { isLiteMode } from "./lite-mode";
import { currentlyOnline, isOnline } from "./connectivity";
import {
  achievementStats,
  activeSources,
  notifyCatalogueUpdated,
  loadLibre,
  requestSteamMeta,
  steamEntry,
  steamMetaVersion,
  steamTagNames,
  store,
  withArt,
} from "./libre-runtime";

const { buildRecommendations } = loadLibre("./recommend.cjs");

export type RecommendationKind = "foryou" | "popular" | "achievements" | "featured";

interface Recommender {
  hasProfile: boolean;
  achievementCandidates(limit?: number): string[];
  list(kind: string, options: { skip?: number; take?: number }): Array<Record<string, unknown> & { id: string }>;
}

let cache: { key: string; catalogue: unknown; recommender: Recommender; builtAt: number } | null = null;
/** Modo Lite: solta as listas montadas (refeitas quando a página inicial pedir de novo). */
export const releaseRecommendations = () => {
  cache = null;
};

const libraryAppId = (game: Game) =>
  game.shop === "steam" ? game.objectId : ((game as Game & { libreSteamAppId?: string }).libreSteamAppId ?? null);

async function recommender() {
  const catalogue = await store.catalogue(await activeSources());
  const games = (await gamesSublevel.values().all()).filter((game) => !game.isDeleted);
  const library = games
    .map((game) => ({
      id: libraryAppId(game),
      title: game.title,
      playtimeMs: game.playTimeInMilliseconds ?? 0,
      lastPlayed: game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0,
      favorite: !!game.favorite,
    }))
    .filter((game): game is typeof game & { id: string } => !!game.id);
  // Metadados da biblioteca também entram no perfil: pede os que faltarem (sem esperar).
  void requestSteamMeta(library.map((game) => game.id).filter((id) => /^\d+$/.test(id)));
  const tagNames = await steamTagNames();
  await achievementStats.ready();
  const key = [
    steamMetaVersion(),
    achievementStats.version(),
    `${i18next.language}:${tagNames.size}`,
    library.map((g) => `${g.id}:${Math.round(g.playtimeMs / 600000)}:${g.favorite ? 1 : 0}`).join(","),
  ].join("|");
  if (cache && cache.catalogue === catalogue && cache.key === key) return { catalogue, recommender: cache.recommender };
  // Metadados chegando aos poucos (pré-carregamento em lotes) mudam a chave a cada lote: refazer
  // as listas a cada pedido da página inicial pesava. Com o mesmo catálogo e a mesma biblioteca,
  // refaz no máximo a cada 90 s (o aviso de catálogo atualizado traz as listas novas depois).
  const sameBase = cache && cache.catalogue === catalogue && cache.key.split("|").slice(2).join("|") === key.split("|").slice(2).join("|");
  if (sameBase && Date.now() - cache!.builtAt < 90_000) return { catalogue, recommender: cache!.recommender };
  const built: Recommender = buildRecommendations({
    ids: catalogue.ids(),
    repacks: (id: string) => catalogue.rows(id),
    meta: (id: string) => {
      const entry = steamEntry(id);
      return entry?.v === 2 ? entry.meta : null;
    },
    achievements: (id: string) => achievementStats.peek(id),
    title: (id: string) => catalogue.title(id),
    hasArt: (id: string) => !!steamEntry(id)?.hero,
    library,
    tagNames,
  });
  cache = { key, catalogue, recommender: built, builtAt: Date.now() };
  void fetchAchievementStats(built);
  return { catalogue, recommender: built };
}

/**
 * "Pra platinar" depende de quantas conquistas cada jogo tem e de quantos jogadores têm cada uma
 * (dados públicos da Steam). Busca em segundo plano, devagar, só para os candidatos da lista.
 */
let fetchingAchievements = false;
async function fetchAchievementStats(built: Recommender) {
  if (fetchingAchievements || isLiteMode() || !(await isOnline())) return;
  fetchingAchievements = true;
  try {
    const updated = await achievementStats.ensure(built.achievementCandidates(150), { shouldContinue: () => currentlyOnline() && !isLiteMode() });
    if (updated) {
      logger.info("Estatísticas de conquistas atualizadas", updated);
      notifyCatalogueUpdated();
    }
  } catch (error) {
    logger.warn("Estatísticas de conquistas indisponíveis", error);
  } finally {
    fetchingAchievements = false;
  }
}

/** Lista pronta para os cards (itens do catálogo + imagens + gêneros/avaliação/conquistas). */
export async function getRecommendations(kind: RecommendationKind, { skip = 0, take = 12 } = {}) {
  const { catalogue, recommender: rec } = await recommender();
  const picks = rec.list(kind === "featured" ? "foryou" : kind, { skip, take: kind === "featured" ? 20 : take });
  const items = picks
    .map((pick) => {
      const item = catalogue.item(pick.id);
      return item ? { ...item, ...pick, objectId: item.objectId } : null;
    })
    .filter(Boolean) as Array<Record<string, unknown> & { objectId: string; title: string }>;
  const withImages = (await withArt(items)) as typeof items;
  if (kind !== "featured") return withImages;
  // Destaque do topo: precisa de imagem grande e descrição; o link abre a página do jogo.
  return withImages
    .filter((item) => item.libraryHeroImageUrl && steamEntry(item.objectId)?.v === 2)
    .slice(0, 5)
    .map((item) => ({
      ...item,
      description: steamEntry(item.objectId)?.meta?.desc ?? item.description ?? null,
      uri: `/game/steam/${item.objectId}?title=${encodeURIComponent(item.title)}`,
    }));
}

/** Jogo aleatório com download nas fontes (botão "Surpreenda-me"), entre os 60 melhores para o usuário. */
export async function getRandomRecommendation() {
  const { catalogue, recommender: rec } = await recommender();
  const picks = rec.list("foryou", { take: 60 });
  if (!picks.length) return null;
  const pick = picks[Math.floor(Math.random() * picks.length)];
  const item = catalogue.item(pick.id);
  return item ? { title: item.title as string, objectId: item.objectId as string } : null;
}
