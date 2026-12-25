import type {
  AchievementNotificationInfo,
  Game,
  GameAchievement,
  SteamAchievement,
  UnlockedAchievement,
  UserPreferences,
} from "@types";
import { Notification } from "electron";
import { WindowManager } from "../window-manager";
import { getUnlockedAchievements } from "@main/events/user/get-unlocked-achievements";
import { publishNewAchievementNotification } from "../notifications";
import { achievementsLogger } from "../logger";
import { db, gameAchievementsSublevel, levelKeys } from "@main/level";
import { getAchievementSchema, prettifyAchievementName } from "./achievement-schema";
import { withAchievementLock } from "./achievement-lock";
import { awardProgression, type ProgressResult } from "../progression";
import { BRAND_ICON_DATA_URL } from "@shared";
import { mergeUnlocked, normalizeUnlocked } from "./unlocked-list";
import { namesFromCodes, type FileAchievement } from "./achievement-formats";
import { l, lmsg, locale } from "@shared/l";

/** Conquista rara: desbloqueada por menos de 10% dos jogadores na Steam. */
const RARE_PERCENT = 10;

/** Atualiza as telas abertas do jogo com a lista de conquistas de agora. */
export const notifyRenderer = (game: Pick<Game, "shop" | "objectId">) =>
  getUnlockedAchievements(game.objectId, game.shop, true)
    .then((achievements) => {
      WindowManager.sendToAppWindows(
        `on-update-achievements-${game.objectId}-${game.shop}`,
        achievements
      );
    })
    .catch(() => {});

const formatPercent = (value: number) =>
  value < 0.1 ? "<" + (0.1).toLocaleString(locale()) : value.toLocaleString(locale(), { maximumFractionDigits: value < 10 ? 1 : 0 });

function toNotification(
  name: string,
  schema: SteamAchievement[],
  game: Game,
  progress?: ProgressResult
): AchievementNotificationInfo {
  const definition = schema.find((item) => item.name.toUpperCase() === name.toUpperCase());
  const award = progress?.awards.find((item) => item.name.toUpperCase() === name.toUpperCase());
  return {
    title: definition?.displayName ?? prettifyAchievementName(name),
    description: definition?.description,
    // Medusa: XP desta conquista e a raridade (faixa + % pública da Steam).
    points: award?.xp ?? definition?.points,
    xp: award?.xp,
    rarity: award
      ? {
          id: award.tier.id,
          label:
            award.percent !== null
              ? `${lmsg(award.tier.label)} · ${l("{{percent}}% dos jogadores", { percent: formatPercent(award.percent) })}`
              : lmsg(award.tier.label),
        }
      : undefined,
    isHidden: definition?.hidden ?? false,
    isRare: definition?.percent !== undefined && definition.percent < RARE_PERCENT,
    isPlatinum: false,
    iconUrl: definition?.icon || game.iconUrl || "",
  };
}

/** Avisos extras da progressão: platina e subida de nível. */
function progressNotifications(game: Game, progress?: ProgressResult): AchievementNotificationInfo[] {
  if (!progress) return [];
  const extra: AchievementNotificationInfo[] = [];
  if (progress.platinum) {
    extra.push({
      kind: "platinum",
      title: l("{{jogo}} platinado", { jogo: game.title }),
      description: l("Todas as {{count}} conquistas · bônus de {{xp}} XP", { count: progress.platinum.count, xp: progress.platinum.xp }),
      points: progress.platinum.xp,
      xp: progress.platinum.xp,
      isHidden: false,
      isRare: false,
      isPlatinum: true,
      iconUrl: game.iconUrl || BRAND_ICON_DATA_URL,
    });
  }
  if (progress.levelAfter > progress.levelBefore) {
    extra.push({
      kind: "level",
      title: l("Nível {{level}}", { level: progress.levelAfter }),
      description: l("Você subiu de nível na Medusa"),
      isHidden: false,
      isRare: true,
      isPlatinum: false,
      iconUrl: BRAND_ICON_DATA_URL,
    });
  }
  return extra;
}

async function publishNotification(
  game: Game,
  names: string[],
  schema: SteamAchievement[],
  unlockedCount: number,
  progress?: ProgressResult
) {
  const userPreferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, { valueEncoding: "json" })
    .catch(() => null);
  if (userPreferences?.achievementNotificationsEnabled === false) return;

  const achievementsInfo: AchievementNotificationInfo[] = [
    ...names.map((name) => toNotification(name, schema, game, progress)),
    ...progressNotifications(game, progress),
  ];
  achievementsLogger.log("Publishing achievement notification", game.objectId, game.title, names);

  const customEnabled =
    userPreferences?.achievementCustomNotificationsEnabled !== false && process.platform !== "darwin";
  const position = userPreferences?.achievementCustomNotificationPosition ?? "top-left";
  const publishOsNotification = () =>
    publishNewAchievementNotification({
      achievements: achievementsInfo,
      unlockedAchievementCount: unlockedCount,
      totalAchievementCount: Math.max(schema.length, unlockedCount),
      gameTitle: game.title,
      gameIcon: game.iconUrl,
    });

  if (process.platform === "linux") {
    const shownInApp = customEnabled && WindowManager.sendAchievementToFocusedWindow(position, achievementsInfo);
    if (!shownInApp) publishOsNotification();
    return;
  }
  // A janela das notificações abre sob demanda; sem ela (desligada), notificação do sistema.
  const shown =
    customEnabled &&
    (await WindowManager.sendToNotificationWindow("on-achievement-unlocked", achievementsInfo.length, position, achievementsInfo));
  if (!shown) publishOsNotification();
}

/** O jogo aberto só passa a registrar conquistas depois de reaberto: avisa por cima dele, como as conquistas. */
export async function askToRestart(game: Game) {
  const preferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, { valueEncoding: "json" })
    .catch(() => null);
  const info: AchievementNotificationInfo = {
    kind: "restart",
    title: l("Para ativar as conquistas"),
    description: l("Feche e abra de novo pela Medusa"),
    iconUrl: game.iconUrl || "",
    isHidden: false,
    isRare: false,
    isPlatinum: false,
  };
  const position = preferences?.achievementCustomNotificationPosition ?? "top-left";
  const isShown =
    preferences?.achievementCustomNotificationsEnabled !== false &&
    (await WindowManager.sendToNotificationWindow("on-achievement-unlocked", 1, position, [info]));
  if (!isShown)
    new Notification({
      title: l("Reinicie o jogo — {{jogo}}", { jogo: game.title }),
      body: l("Feche e abra de novo pela Medusa para ativar as conquistas."),
    }).show();
}

/** O jogo trocou de pasta de saves por causa das conquistas: a Medusa já voltou atrás, e a pessoa precisa saber. */
export function tellProgressIsBack(game: Game) {
  new Notification({
    title: l("Seu progresso em {{jogo}} está seguro", { jogo: game.title }),
    body: l("Com as conquistas ligadas, ele abria outra pasta de saves. A Medusa as desligou neste jogo: abra de novo e continue de onde parou."),
  }).show();
}

/** Guarda o progresso das conquistas de contagem. Só mostra: progresso completo não desbloqueia nada. */
export const recordProgress = async (game: Game, list: FileAchievement[]) => {
  if (!list.some((item) => item.progress)) return;
  const schema = await getAchievementSchema(game.objectId, game.shop);
  const names = new Map(schema.map((item) => [item.name.trim().toUpperCase(), item.name]));
  const gameKey = levelKeys.game(game.shop, game.objectId);
  const isChanged = await withAchievementLock(gameKey, async () => {
    const stored = (await gameAchievementsSublevel.get(gameKey).catch(() => null)) as GameAchievement | null;
    if (!stored) return false;
    const progress = { ...stored.progress };
    let changed = false;
    for (const item of namesFromCodes(list, [...names.values()])) {
      const name = names.get(item.name.trim().toUpperCase());
      if (!name || !item.progress) continue;
      const before = progress[name];
      if (before?.value === item.progress.value && before.max === item.progress.max) continue;
      progress[name] = item.progress;
      changed = true;
    }
    if (changed) await gameAchievementsSublevel.put(gameKey, { ...stored, progress });
    return changed;
  });
  if (isChanged) await notifyRenderer(game);
};

/**
 * Registra conquistas lidas dos arquivos do jogo. Idempotente: chamar de novo com a
 * mesma lista não cria duplicatas nem notifica outra vez. Retorna quantas são novas.
 */
export const mergeAchievements = async (
  game: Game,
  achievements: UnlockedAchievement[],
  publish: boolean
): Promise<number> => {
  const gameKey = levelKeys.game(game.shop, game.objectId);
  // Rede fora da fila: o esquema pode ser baixado agora (ou vem do cache).
  const schema = await getAchievementSchema(game.objectId, game.shop);
  const incoming = normalizeUnlocked(namesFromCodes(achievements, schema.map((item) => item.name)), schema);
  if (!incoming.size) return 0;

  const result = await withAchievementLock(gameKey, async () => {
    const stored = (await gameAchievementsSublevel.get(gameKey).catch(() => null)) as GameAchievement | null;
    // Limpa também duplicatas antigas que versões anteriores possam ter gravado.
    const current = normalizeUnlocked(stored?.unlockedAchievements ?? [], schema);
    const merged = mergeUnlocked(current, incoming);
    const { added } = merged;
    const changed = merged.changed || current.size !== (stored?.unlockedAchievements?.length ?? 0);
    if (changed) {
      await gameAchievementsSublevel.put(gameKey, {
        ...(stored ?? { updatedAt: undefined, language: undefined }),
        // Definições vêm só do esquema; conquistas sem definição são exibidas pelo nome.
        achievements: stored?.achievements ?? schema,
        unlockedAchievements: [...current.values()].sort((a, b) => a.unlockTime - b.unlockTime),
      } as GameAchievement);
    }
    return { added, total: current.size, changed };
  });

  // Medusa: XP das conquistas novas (e bônus de platina). Nunca impede o registro das conquistas.
  let progress: ProgressResult | undefined;
  if (result.added.length || result.changed) {
    const stored = (await gameAchievementsSublevel.get(gameKey).catch(() => null)) as GameAchievement | null;
    progress = await awardProgression(game, stored?.achievements?.length ? stored.achievements : schema, stored?.unlockedAchievements ?? [])
      .catch((error) => {
        achievementsLogger.warn("Progressão: XP não concedido agora", error);
        return undefined;
      });
  }

  if (result.added.length) {
    achievementsLogger.log("Novas conquistas", game.title, result.added);
    if (publish) {
      const ordered = [...result.added].sort(
        (a, b) => (incoming.get(a.toUpperCase())?.unlockTime ?? 0) - (incoming.get(b.toUpperCase())?.unlockTime ?? 0)
      );
      await publishNotification(game, ordered, schema, result.total, progress);
    }
  }
  if (result.changed) await notifyRenderer(game);
  return result.added.length;
};
