/**
 * Medusa — jogos que rodam sem a Steam, visto na prática: a partida durou alguns minutos com a Steam fechada o tempo
 * todo. Vale para qualquer loja. Um jogo que precisa dela fecha, ou abre a Steam, antes disso.
 * Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import { app } from "electron";

/** Mais que uma mensagem de erro esquecida na tela, menos que uma partida. */
export const ALONE_MINUTES = 5;

const file = () =>
  path.join(app.getPath("userData"), "libre", "dll-mod", "sem-steam.json");
const sessions = new Map<
  string,
  { since: number; hasSteam: boolean; isDone: boolean }
>();
let proofs: Record<string, string> | null = null;

function read() {
  try {
    proofs ??= JSON.parse(fs.readFileSync(file(), "utf8")) as Record<
      string,
      string
    >;
  } catch {
    proofs = {};
  }
  return proofs;
}

/** Atualizado, o jogo pode ter mudado: a prova vale para aquele programa. */
function stampOf(executable: string | null | undefined) {
  try {
    const { size, mtimeMs } = fs.statSync(executable!);
    return `${size}|${Math.trunc(mtimeMs)}`;
  } catch {
    return null;
  }
}

/** A cada conferência dos programas abertos, com o jogo rodando. Devolve true quando a prova acaba de aparecer. */
export function watchAlone(
  game: string,
  executable: string | null | undefined,
  isSteamOpen: boolean,
  now: number
) {
  const session = sessions.get(game) ?? {
    since: now,
    hasSteam: false,
    isDone: false,
  };
  sessions.set(game, session);
  session.hasSteam ||= isSteamOpen;
  if (
    session.hasSteam ||
    session.isDone ||
    now - session.since < ALONE_MINUTES * 60_000
  )
    return false;
  session.isDone = true;
  const stamp = stampOf(executable);
  if (!stamp || read()[game] === stamp) return false;
  proofs = { ...read(), [game]: stamp };
  fs.mkdirSync(path.dirname(file()), { recursive: true });
  fs.writeFileSync(file(), JSON.stringify(proofs, null, 2));
  return true;
}

export const stopWatchingAlone = (game: string) => void sessions.delete(game);

export function hasRunAlone(
  game: string,
  executable: string | null | undefined
) {
  const stamp = stampOf(executable);
  return !!stamp && read()[game] === stamp;
}

/** Instalado pela Steam: as conquistas vão para a conta da pessoa, e nada é trocado. */
export const isInSteamLibrary = (executable: string) =>
  /[\\/]steamapps[\\/]/i.test(executable);
