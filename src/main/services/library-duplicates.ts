/**
 * Medusa — junta sozinha as entradas repetidas da biblioteca (mesmo executável neste PC).
 *
 * Fica uma entrada só, com o maior tempo de jogo, a última sessão, o favorito, as coleções e a união das
 * conquistas. A outra sai da lista do mesmo jeito de "remover da biblioteca" e aponta para a que ficou
 * (libreUnitedInto), para o Drive e os atalhos antigos acharem o jogo. Nenhum arquivo do jogo ou save é
 * tocado: no Drive os saves são guardados pelo nome do jogo, não pelo número da entrada.
 */
import { db, downloadsSublevel, gameAchievementsSublevel, gamesShopAssetsSublevel, gamesSublevel, levelKeys } from "@main/level";
import type { Game, GameAchievement, GameShop } from "@types";
import { withAchievementLock } from "./achievements/achievement-lock";
import { uniteFromDrive } from "./achievements/unlocked-list";
import { logger } from "./logger";
import { duplicateGroups, isSameFromDrive, unitedFields } from "./same-game";
import { WindowManager } from "./window-manager";
import { settle, totalOf, uniteLedgers } from "./playtime-ledger";
import { deviceId } from "./libre-account";

const keyOf = (game: Pick<Game, "shop" | "objectId">) => levelKeys.game(game.shop, game.objectId);

/** A entrada que ficou no lugar desta, quando ela foi juntada a outra que continua na biblioteca. */
export async function unitedGame(game: Game | null | undefined): Promise<Game | null> {
  if (!game?.isDeleted || !game.libreUnitedInto) return null;
  const target = (await gamesSublevel.get(game.libreUnitedInto).catch(() => null)) as Game | null;
  return target && !target.isDeleted ? target : null;
}

/** Atalho da área de trabalho feito para uma entrada que foi juntada: abre a que ficou. */
export async function currentGameRef(shop: GameShop, objectId: string) {
  const game = (await gamesSublevel.get(levelKeys.game(shop, objectId)).catch(() => null)) as Game | null;
  const target = await unitedGame(game);
  return target ? { shop: target.shop, objectId: target.objectId } : { shop, objectId };
}

/** Tem versões ou download próprios: não dá para juntar sem mexer neles. */
async function hasOwnVersions(game: Game) {
  const state = await db
    .get<string, { versions?: unknown[]; downloads?: unknown[] }>("medusa.versions:" + keyOf(game), { valueEncoding: "json" })
    .catch(() => null);
  return (state?.versions?.length ?? 0) > 1 || !!state?.downloads?.length || !!(await downloadsSublevel.get(keyOf(game)).catch(() => null));
}

async function unite(keepRef: Game, other: Game) {
  const keepKey = keyOf(keepRef), otherKey = keyOf(other);
  const keep = (await gamesSublevel.get(keepKey)) as Game;
  other = ((await gamesSublevel.get(otherKey)) as Game) ?? other;
  const lost = (await gameAchievementsSublevel.get(otherKey).catch(() => null)) as GameAchievement | null;
  if (lost?.unlockedAchievements?.length) {
    await withAchievementLock(keepKey, async () => {
      const stored = (await gameAchievementsSublevel.get(keepKey).catch(() => null)) as GameAchievement | null;
      const united = uniteFromDrive(stored?.unlockedAchievements ?? [], lost.unlockedAchievements, stored?.resetAt);
      if (united) await gameAchievementsSublevel.put(keepKey, { ...lost, ...(stored ?? {}), unlockedAchievements: united });
    });
  }
  const assets = await gamesShopAssetsSublevel.get(otherKey).catch(() => null);
  if (assets && !(await gamesShopAssetsSublevel.get(keepKey).catch(() => null))) {
    await gamesShopAssetsSublevel.put(keepKey, { ...assets, shop: keep.shop, objectId: keep.objectId });
  }
  const { adoptUserFolder } = await import("./save-locations");
  await adoptUserFolder(other, keep).catch((error) => logger.warn("Repetidos: pasta de saves", keep.title, error));
  const profile = await db.get<string, { favoriteGame?: { key: string; title: string } | null }>("libre.profile", { valueEncoding: "json" }).catch(() => null);
  if (profile?.favoriteGame?.key === otherKey) {
    await db.put("libre.profile", { ...profile, favoriteGame: { key: keepKey, title: keep.title } }, { valueEncoding: "json" });
  }
  // A que fica é gravada antes: se a Medusa fechar no meio, sobra uma repetida, nunca falta o jogo.
  // Tempo: as sessões de cada entrada neste PC somam; o que veio de outros PCs e do Drive não duplica.
  const ledger = uniteLedgers(settle(keep, deviceId()), settle(other, deviceId()), deviceId());
  await gamesSublevel.put(keepKey, { ...keep, ...unitedFields(keep, other), libreTempo: ledger, playTimeInMilliseconds: totalOf(ledger) });
  await gamesSublevel.put(otherKey, { ...other, isDeleted: true, executablePath: null, libreUnitedInto: keepKey });
  logger.info("Repetidos: juntado", other.title, otherKey, "->", keepKey);
}

/**
 * Repetida removida à mão: o tempo e as conquistas dela passam para a cópia do mesmo jogo que ficou na
 * biblioteca (mesmo nome e mesmo AppID). Sem cópia na biblioteca, o jogo removido fica como está.
 */
async function adoptRemovedTwins(all: Game[], busy: (game: Game) => boolean): Promise<number> {
  const active = all.filter((game) => !game.isDeleted);
  let adopted = 0;
  for (const removed of all.filter((game) => game.isDeleted && !game.libreUnitedInto)) {
    const twin = active.find((game) => isSameFromDrive(game, removed, false));
    if (!twin || busy(twin)) continue;
    await unite(twin, removed);
    adopted++;
  }
  return adopted;
}

/** Devolve quantas entradas repetidas saíram da lista (ou passaram os dados para a que ficou). */
export async function uniteLibraryDuplicates(): Promise<number> {
  const all = (await gamesSublevel.values().all()) as Game[];
  const games = all.filter((game) => !game.isDeleted);
  const groups = duplicateGroups(games);
  const { gamesPlaytime } = await import("./process-watcher");
  const busy = (game: Game) => gamesPlaytime.has(keyOf(game));
  let united = await adoptRemovedTwins(all, busy);
  for (const group of groups) {
    // Jogo aberto agora: fica para a próxima abertura da Medusa.
    if (group.some(busy)) continue;
    const [keep, ...others] = group;
    for (const other of others) {
      if (await hasOwnVersions(other)) {
        logger.info("Repetidos: mantido, tem versões ou download próprios", other.title, keyOf(other));
        continue;
      }
      await unite(keep, other);
      united++;
    }
  }
  if (united) WindowManager.sendToAppWindows("on-library-batch-complete");
  return united;
}
