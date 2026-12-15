import { app } from "electron";
import fs from "node:fs/promises";
import path from "node:path";
import type { AchievementOrigin, Game, GameAchievement, SteamAchievement, UnlockedAchievement, UserPreferences } from "@types";
import { db, gameAchievementsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { createRequire } from "node:module";
import { logger } from "./logger";

/**
 * Medusa — nível e XP locais. As regras ficam em libre/progression.cjs (puras e testáveis);
 * aqui ficam o arquivo do livro de registros, a varredura das conquistas já desbloqueadas e a
 * integração com as notificações e com o PERFIL.json do Google Drive.
 */

interface Tier {
  id: string;
  label: string;
}

export interface ProgressAward {
  name: string;
  xp: number;
  tier: Tier;
  percent: number | null;
  unlockTime: number;
}

export interface ProgressResult {
  awards: ProgressAward[];
  platinum: { xp: number; count: number } | null;
  levelBefore: number;
  levelAfter: number;
}

export interface ProgressionSummary {
  level: number;
  xpInLevel: number;
  xpForNext: number;
  total: number;
  /** XP total em que o nível atual começa e em que o próximo nível chega. */
  levelStart: number;
  nextLevelAt: number;
  /** total = achievementXp + platinumXp (conquistas repetidas do mesmo jogo não contam). */
  achievementXp: number;
  platinumXp: number;
  duplicatesIgnored: number;
  achievements: number;
  platinums: number;
  platinumGames: { key: string; title: string; xp: number; count: number; at: number }[];
  tiers: Record<string, number>;
}

type Ledger = Record<string, unknown> & { updatedAt: number };

interface ProgressionModule {
  emptyLedger(): Ledger;
  normalizeLedger(value: unknown): Ledger;
  evaluateGame(
    ledger: Ledger,
    gameKey: string,
    title: string,
    schema: Pick<SteamAchievement, "name" | "percent">[],
    unlocked: UnlockedAchievement[],
    now?: number
  ): { awards: ProgressAward[]; platinum: { xp: number; count: number } | null };
  summarize(ledger: Ledger): ProgressionSummary;
  mergeLedgers(local: unknown, remote: unknown): { ledger: Ledger; gained: boolean; remoteMissing: boolean };
  tierFor(percent: unknown): Tier;
  xpForPercent(percent: unknown): number | null;
  grantedAward(ledger: Ledger, gameKey: string, name: string): { x: number } | null;
  projectedXp(schema: Pick<SteamAchievement, "name" | "percent">[], name: string): { xp: number; estimated: boolean };
}

// Mesmo carregamento da pasta libre que libre-runtime.ts usa (sem importá-lo: evita ciclo).
const libreDir = path.join(app.isPackaged ? process.resourcesPath : path.resolve(__dirname, "../.."), "libre");
const rules = createRequire(path.join(libreDir, "loader.cjs"))("./progression.cjs") as ProgressionModule;
const file = () => path.join(app.getPath("userData"), "libre", "progressao.json");

let ledger: Ledger | null = null;
let queue: Promise<unknown> = Promise.resolve();
let profileTimer: NodeJS.Timeout | null = null;

/** Executa em fila: nunca duas atualizações do livro ao mesmo tempo. */
function serialize<T>(task: () => Promise<T>): Promise<T> {
  const run = queue.then(task, task);
  queue = run.catch(() => undefined);
  return run;
}

async function load(): Promise<Ledger> {
  if (ledger) return ledger;
  try {
    ledger = rules.normalizeLedger(JSON.parse(await fs.readFile(file(), "utf8")));
  } catch {
    ledger = rules.emptyLedger();
  }
  return ledger;
}

async function save() {
  if (!ledger) return;
  const target = file();
  await fs.mkdir(path.dirname(target), { recursive: true });
  const temp = `${target}.${process.pid}.tmp`;
  await fs.writeFile(temp, JSON.stringify(ledger));
  await fs.rename(temp, target);
}

/** XP novo: marca o perfil como alterado e envia ao Drive em segundo plano (com folga). */
function scheduleProfileSync() {
  if (profileTimer) clearTimeout(profileTimer);
  profileTimer = setTimeout(() => {
    profileTimer = null;
    void import("./libre-profile")
      .then((profile) => profile.markProfileChanged(true))
      .catch((error) => logger.warn("Progressão: perfil não sincronizado", error));
  }, 20_000);
}

/** Concede o XP das conquistas novas de um jogo (chamado ao registrar conquistas). */
export function awardProgression(
  game: Pick<Game, "shop" | "objectId" | "title">,
  schema: SteamAchievement[],
  unlocked: UnlockedAchievement[]
): Promise<ProgressResult> {
  return serialize(async () => {
    const current = await load();
    const levelBefore = rules.summarize(current).level;
    const result = rules.evaluateGame(current, `${game.shop}:${game.objectId}`, game.title, schema, unlocked);
    const levelAfter = rules.summarize(current).level;
    if (result.awards.length || result.platinum) {
      await save();
      scheduleProfileSync();
    }
    return { ...result, levelBefore, levelAfter };
  });
}

/**
 * Considera todas as conquistas já desbloqueadas (inclusive de antes da progressão existir).
 * Silenciosa: não notifica. Idempotente.
 */
export function syncAllProgression(): Promise<number> {
  return serialize(async () => {
    const current = await load();
    let granted = 0;
    const entries = (await gameAchievementsSublevel.iterator().all()) as [string, GameAchievement][];
    for (const [key, entry] of entries) {
      const unlocked = entry?.unlockedAchievements ?? [];
      if (!unlocked.length) continue;
      const game = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
      const result = rules.evaluateGame(current, key, game?.title ?? "", entry.achievements ?? [], unlocked);
      granted += result.awards.length + (result.platinum ? 1 : 0);
    }
    if (granted) {
      await save();
      scheduleProfileSync();
      logger.info(`Progressão: ${granted} registro(s) novo(s) de XP`);
    }
    return granted;
  });
}

export async function getProgressionSummary(): Promise<ProgressionSummary> {
  return rules.summarize(await load());
}

/** Livro de registros para o PERFIL.json. */
export async function exportProgression(): Promise<Ledger> {
  return serialize(async () => JSON.parse(JSON.stringify(await load())) as Ledger);
}

/**
 * Junta o livro vindo do Drive com o local. Devolve se o local ganhou registros e se o Drive
 * está sem algo que o PC tem (então o perfil precisa ser enviado).
 */
export function mergeRemoteProgression(remote: unknown): Promise<{ gained: boolean; remoteMissing: boolean }> {
  return serialize(async () => {
    const current = await load();
    const merged = rules.mergeLedgers(current, remote);
    ledger = merged.ledger;
    if (merged.gained) await save();
    return { gained: merged.gained, remoteMissing: merged.remoteMissing };
  });
}

export interface OverviewAchievement {
  name: string;
  displayName: string;
  description: string;
  icon: string;
  hidden: boolean;
  percent: number | null;
  tier: string;
  /** XP desta conquista: o concedido (desbloqueada) ou o que ela vai render (bloqueada). */
  xp: number | null;
  /** "concedido" = do livro de XP; "raridade" = pela % global; "estimado" = sem %, pela mediana do jogo. */
  xpSource: "concedido" | "raridade" | "estimado";
  unlockTime: number | null;
}

export interface OverviewGame {
  key: string;
  shop: Game["shop"];
  objectId: string;
  title: string;
  iconUrl: string | null;
  total: number;
  unlocked: number;
  /** XP que este jogo já deu ao perfil (conquistas concedidas + platina). */
  xp: number;
  /** De onde vêm as conquistas: local do Medusa (save), Goldberg, outro emulador ou Steam. */
  origin: AchievementOrigin | null;
  /** Origens das conquistas já desbloqueadas; mais de uma quando o jogo mistura tipos. */
  origins: AchievementOrigin[];
  achievements: OverviewAchievement[];
}

/**
 * Todas as conquistas da biblioteca, por jogo, com raridade (faixa da % global) e XP — para a
 * página de Conquistas separar por jogo, raridade, recentes e o que falta. Tudo vem do PC.
 */
export async function achievementOverview(): Promise<OverviewGame[]> {
  const games: OverviewGame[] = [];
  const current = await load();
  // Import tardio: achievement-tracking → merge-achievements → progression (evita ciclo na carga).
  const { achievementOrigin } = await import("./achievements/achievement-tracking");
  const preferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, { valueEncoding: "json" })
    .catch(() => null);
  const steamEnabled = preferences?.enableSteamAchievements === true;
  for (const [key, entry] of (await gameAchievementsSublevel.iterator().all()) as [string, GameAchievement][]) {
    const schema = entry?.achievements ?? [];
    if (!schema.length && !entry?.unlockedAchievements?.length) continue;
    const game = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
    if (!game || game.isDeleted) continue;
    const unlockedAt = new Map(
      (entry.unlockedAchievements ?? []).map((item) => [item.name.toUpperCase(), item.unlockTime] as const)
    );
    const achievements = schema.map((item) => {
      const percent = typeof item.percent === "number" && Number.isFinite(item.percent) ? item.percent : null;
      const time = unlockedAt.get(item.name.toUpperCase());
      // Mesmo número que entra no total do perfil: o XP concedido; bloqueada, o que vai render.
      const granted = time ? rules.grantedAward(current, key, item.name) : null;
      const projected = rules.projectedXp(schema, item.name);
      return {
        name: item.name,
        displayName: item.displayName ?? item.name,
        description: item.description ?? "",
        icon: (time ? item.icon : item.icongray || item.icon) ?? "",
        hidden: !!item.hidden,
        percent,
        tier: rules.tierFor(percent).id,
        xp: granted ? granted.x : projected.xp,
        xpSource: (granted ? "concedido" : projected.estimated ? "estimado" : "raridade") as OverviewAchievement["xpSource"],
        unlockTime: time ? (time > 1e12 ? time : time * 1000) : null,
      };
    });
    const origin = achievementOrigin(game, steamEnabled);
    const proven = [...new Set((entry.unlockedAchievements ?? []).flatMap((item) => item.origin ?? []))];
    games.push({
      key,
      shop: game.shop,
      objectId: game.objectId,
      title: game.title,
      iconUrl: game.customIconUrl || game.iconUrl || null,
      total: achievements.length,
      unlocked: achievements.filter((item) => item.unlockTime).length,
      xp:
        achievements.reduce((acc, item) => acc + (item.xpSource === "concedido" ? item.xp ?? 0 : 0), 0) +
        (((current as { plat?: Record<string, { x: number }> }).plat ?? {})[key]?.x ?? 0),
      origin,
      origins: proven.length ? proven : origin ? [origin] : [],
      achievements,
    });
  }
  return games.sort((a, b) => b.unlocked - a.unlocked || a.title.localeCompare(b.title));
}
