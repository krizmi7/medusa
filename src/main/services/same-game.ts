/**
 * Medusa — reconhecer o mesmo jogo em duas entradas da biblioteca (sem banco nem Electron: testado em
 * scripts/medusa/test-duplicados.mjs).
 *
 * Um jogo adicionado pelo .exe recebe um número aleatório em cada cópia da Medusa. Comparando só esse
 * número, a biblioteca vinda do Drive entrava ao lado da que já estava no PC e o jogo aparecia em dobro.
 */
export interface GameLike {
  shop: string;
  objectId: string;
  title: string;
  executablePath?: string | null;
  launchOptions?: string | null;
  libreSteamAppId?: string;
  playTimeInMilliseconds?: number;
  addedToLibraryAt?: Date | string | null;
}

const titleKey = (title: string) =>
  title.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
const exeKey = (file?: string | null) => (file ?? "").trim().replace(/[\\/]+/g, "\\").toLowerCase();
/** Pasta do jogo + executável: o que continua igual quando o jogo está em outro disco ou PC. */
const exeTail = (file?: string | null) => exeKey(file).split("\\").slice(-2).join("\\");
const appId = (game: GameLike) => (game.shop === "steam" ? game.objectId : game.libreSteamAppId || null);
const sameTitle = (a: GameLike, b: GameLike) => !!titleKey(a.title) && titleKey(a.title) === titleKey(b.title);
const sameOptions = (a: GameLike, b: GameLike) => (a.launchOptions ?? "").trim() === (b.launchOptions ?? "").trim();

/** Duas entradas do catálogo com números diferentes são jogos diferentes; e AppIDs diferentes também. */
function mayBeSame(a: GameLike, b: GameLike) {
  if (a.shop === b.shop && a.objectId === b.objectId) return false;
  if (a.shop !== "custom" && b.shop !== "custom") return false;
  const [idA, idB] = [appId(a), appId(b)];
  return !(idA && idB && idA !== idB);
}

/**
 * Neste PC: só o MESMO executável, aberto do mesmo jeito, conta como repetido. Um emulador usado em
 * vários jogos (mesmo .exe, nomes ou opções diferentes) e duas instalações do mesmo jogo ficam como estão.
 */
export function isDuplicate(a: GameLike, b: GameLike) {
  return mayBeSame(a, b) && !!exeKey(a.executablePath) && exeKey(a.executablePath) === exeKey(b.executablePath) &&
    sameOptions(a, b) && (sameTitle(a, b) || (!!appId(a) && appId(a) === appId(b)));
}

/**
 * Jogo do Drive que já está neste PC com outro número. O caminho pode ser de outro PC, então também vale
 * o mesmo nome com o mesmo AppID ou a mesma pasta\executável. remoteExeHere = o caminho do Drive existe
 * neste PC: se é diferente do local, são duas instalações.
 */
export function isSameFromDrive(local: GameLike, remote: GameLike, remoteExeHere: boolean) {
  if (!mayBeSame(local, remote)) return false;
  if (isDuplicate(local, remote)) return true;
  if (!sameTitle(local, remote) || !sameOptions(local, remote)) return false;
  if (remoteExeHere && local.executablePath && exeKey(local.executablePath) !== exeKey(remote.executablePath)) return false;
  const tail = exeTail(local.executablePath);
  return (!!appId(local) && appId(local) === appId(remote)) || (!!tail && tail === exeTail(remote.executablePath));
}

/** Qual fica: a do catálogo (o número dela é igual em todo PC), depois a mais jogada e a mais antiga. */
export function preferGame(a: GameLike, b: GameLike): number {
  const catalogue = Number(a.shop === "custom") - Number(b.shop === "custom");
  if (catalogue) return catalogue;
  const played = (b.playTimeInMilliseconds ?? 0) - (a.playTimeInMilliseconds ?? 0);
  if (played) return played;
  const time = (game: GameLike) => (game.addedToLibraryAt ? new Date(game.addedToLibraryAt).getTime() || Infinity : Infinity);
  const [timeA, timeB] = [time(a), time(b)];
  if (timeA !== timeB) return timeA < timeB ? -1 : 1;
  return a.objectId < b.objectId ? -1 : 1;
}

/** Grupos de entradas repetidas, com a que fica em primeiro. */
export function duplicateGroups<T extends GameLike>(games: T[]): T[][] {
  const left = [...games].sort(preferGame);
  const groups: T[][] = [];
  while (left.length) {
    const keep = left.shift()!;
    const same = left.filter((game) => isDuplicate(keep, game));
    for (const game of same) left.splice(left.indexOf(game), 1);
    if (same.length) groups.push([keep, ...same]);
  }
  return groups;
}

const later = (a?: Date | string | null, b?: Date | string | null) => {
  const [timeA, timeB] = [a ? new Date(a).getTime() || 0 : 0, b ? new Date(b).getTime() || 0 : 0];
  return Math.max(timeA, timeB) ? new Date(Math.max(timeA, timeB)) : null;
};

/**
 * O que a entrada que fica recebe da outra. O tempo é o MAIOR dos dois, como na sincronização: somar
 * poderia contar a mesma sessão duas vezes.
 */
export function unitedFields<T extends GameLike & { lastTimePlayed?: Date | string | null; favorite?: boolean;
  collectionIds?: string[]; automaticCloudSync?: boolean; libreSteamAppId?: string }>(keep: T, other: T) {
  return {
    playTimeInMilliseconds: Math.max(keep.playTimeInMilliseconds ?? 0, other.playTimeInMilliseconds ?? 0),
    lastTimePlayed: later(keep.lastTimePlayed, other.lastTimePlayed),
    favorite: !!(keep.favorite || other.favorite),
    collectionIds: [...new Set([...(keep.collectionIds ?? []), ...(other.collectionIds ?? [])])],
    ...(keep.automaticCloudSync || other.automaticCloudSync ? { automaticCloudSync: true } : {}),
    ...(keep.shop === "custom" && !keep.libreSteamAppId && other.libreSteamAppId ? { libreSteamAppId: other.libreSteamAppId } : {}),
  };
}
