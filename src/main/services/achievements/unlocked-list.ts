/**
 * Contas puras sobre a lista de conquistas desbloqueadas (sem banco, rede ou janela), cobertas por
 * scripts/medusa/test-conquistas.mjs.
 */
import type { AchievementOrigin, SteamAchievement, UnlockedAchievement } from "@types";

const DAY = 24 * 60 * 60 * 1000;

/** Data de desbloqueio confiável em ms (arquivos de emulador usam segundos, ms ou lixo). */
export function sanitizeUnlockTime(value: unknown, now = Date.now()): number {
  let time = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(time) || time <= 0) return now;
  if (time < 1e11) time *= 1000; // segundos → ms
  if (time > now + DAY) return now;
  return Math.round(time);
}

const ORIGINS = new Set<string>(["medusa-local", "goldberg", "emulador", "steam-importado"]);
const originOf = (value: unknown) => (ORIGINS.has(value as string) ? { origin: value as AchievementOrigin } : {});

/**
 * Normaliza a lista lida dos arquivos: sem nomes vazios, sem duplicatas
 * (fica a data mais antiga) e com o nome exato do esquema quando existir.
 */
export function normalizeUnlocked(list: UnlockedAchievement[], schema: SteamAchievement[], now = Date.now()) {
  const canonical = new Map(schema.map((item) => [item.name.trim().toUpperCase(), item.name]));
  const result = new Map<string, UnlockedAchievement>();
  for (const item of list) {
    const raw = typeof item?.name === "string" ? item.name.trim() : "";
    if (!raw) continue;
    const key = raw.toUpperCase();
    const unlockTime = sanitizeUnlockTime(item.unlockTime, now);
    const known = result.get(key);
    if (!known || unlockTime < known.unlockTime) {
      result.set(key, {
        name: canonical.get(key) ?? known?.name ?? raw,
        unlockTime,
        ...originOf(known?.origin ?? item.origin),
      });
    } else if (!known.origin) {
      Object.assign(known, originOf(item.origin));
    }
  }
  return result;
}

/**
 * Junta o que foi lido agora ao que já estava registrado (altera `current`). A origem é a da primeira
 * prova; uma conquista antiga, sem origem guardada, recebe a da prova lida agora.
 */
export function mergeUnlocked(current: Map<string, UnlockedAchievement>, incoming: Map<string, UnlockedAchievement>) {
  const added: string[] = [];
  let changed = false;
  for (const [key, item] of incoming) {
    const known = current.get(key);
    if (!known) {
      current.set(key, item);
      added.push(item.name);
      changed = true;
      continue;
    }
    const origin = known.origin ?? item.origin;
    if (item.unlockTime < known.unlockTime || origin !== known.origin) {
      current.set(key, { ...known, unlockTime: Math.min(item.unlockTime, known.unlockTime), ...originOf(origin) });
      changed = true;
    }
  }
  return { added, changed };
}

/**
 * União com as conquistas vindas do Drive (vale a data mais antiga). As que são de antes de um
 * "Resetar conquistas" feito neste PC não voltam. Devolve null quando nada muda.
 */
export function uniteFromDrive(
  local: UnlockedAchievement[],
  remote: UnlockedAchievement[],
  resetAt = 0
): UnlockedAchievement[] | null {
  const byName = new Map(local.map((entry) => [entry.name, entry]));
  let changed = false;
  for (const entry of remote) {
    if (!entry?.name || typeof entry.unlockTime !== "number") continue;
    if (entry.unlockTime <= resetAt) continue;
    const known = byName.get(entry.name);
    if (known && entry.unlockTime >= known.unlockTime) continue;
    byName.set(entry.name, {
      name: entry.name,
      unlockTime: entry.unlockTime,
      ...originOf(known?.origin ?? entry.origin),
    });
    changed = true;
  }
  return changed ? [...byName.values()] : null;
}

/**
 * Percebe quando um jogo ganha ou troca de executável, seja quem for que o tenha escolhido (a pessoa, a busca, uma
 * instalação que terminou). O que já estava assim ao abrir a Medusa não conta: foi lido na abertura.
 */
export class InstallWatch {
  private known: Map<string, string> | null = null;

  changed<T extends { shop: string; objectId: string; executablePath?: string | null }>(games: T[]): T[] {
    const before = this.known;
    this.known = new Map(games.map((game) => [`${game.shop}:${game.objectId}`, game.executablePath ?? ""]));
    if (!before) return [];
    return games.filter(
      (game) => !!game.executablePath && before.get(`${game.shop}:${game.objectId}`) !== game.executablePath
    );
  }
}

/** Quantas vezes o mesmo arquivo é relido quando não deu para entender o conteúdo. */
const MAX_REREADS = 5;

/**
 * Data de cada arquivo já LIDO. O emulador pode estar gravando no instante da leitura: se o conteúdo
 * veio vazio ou quebrado, o arquivo é relido nas próximas verificações, mesmo sem a data mudar.
 */
export class ReadFiles {
  private readonly files = new Map<string, { time: number; rereads: number }>();

  needsRead(file: string, time: number) {
    const known = this.files.get(file);
    return !known || known.time !== time || known.rereads > 0;
  }

  /** `understood`: a leitura trouxe alguma conquista, desbloqueada ou não. */
  done(file: string, time: number, understood: boolean) {
    const known = this.files.get(file);
    const left = known?.time === time && known.rereads > 0 ? known.rereads - 1 : MAX_REREADS;
    this.files.set(file, { time, rereads: understood ? 0 : left });
  }

  forget(file: string) {
    this.files.delete(file);
  }
}
