/**
 * Medusa — há quanto tempo um jogo roda, com tudo no lugar, sem avisar nenhuma conquista.
 * Atualizado ou trocado o programa, a conta recomeça.
 */
import fs from "node:fs";
import path from "node:path";
import { app } from "electron";

interface Quiet {
  stamp: string;
  minutes: number;
}

const file = () =>
  path.join(app.getPath("userData"), "libre", "conquistas-espera.json");
let known: Record<string, Quiet> | null = null;

function read() {
  try {
    known ??= JSON.parse(fs.readFileSync(file(), "utf8")) as Record<
      string,
      Quiet
    >;
  } catch {
    known = {};
  }
  return known;
}

function stampOf(executable: string | null, receiver: string) {
  try {
    const { size, mtimeMs } = fs.statSync(executable!);
    return `${size}|${Math.trunc(mtimeMs)}|${receiver}`;
  } catch {
    return null;
  }
}

export function quietMinutes(
  game: string,
  executable: string | null,
  receiver: string
) {
  const seen = read()[game];
  return seen && seen.stamp === stampOf(executable, receiver)
    ? seen.minutes
    : 0;
}

export function addQuietTime(
  game: string,
  executable: string | null,
  receiver: string,
  ms: number
) {
  const stamp = stampOf(executable, receiver);
  if (!stamp || !(ms > 0)) return;
  const minutes = quietMinutes(game, executable, receiver) + ms / 60_000;
  known = { ...read(), [game]: { stamp, minutes } };
  fs.mkdirSync(path.dirname(file()), { recursive: true });
  fs.writeFileSync(`${file()}.novo`, JSON.stringify(known, null, 2));
  fs.renameSync(`${file()}.novo`, file());
}
