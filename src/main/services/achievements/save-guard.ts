/**
 * Medusa — percebe quando um jogo da GOG deixou de abrir o progresso que já existia.
 *
 * Para receber as conquistas, a Medusa se apresenta como um usuário local, sempre com o mesmo número. Alguns jogos usam
 * o número do usuário no nome da pasta de saves: quem já jogava sem usuário nenhum veria o progresso sumir (ele continua
 * no PC, só que em outra pasta). O sinal é exato: algo novo com esse número no nome, ao lado de saves mais antigos.
 * Só lê. Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs";
import path from "node:path";
import { LOCAL_USER_NAMES } from "./galaxy-messages";

const isOurs = (name: string) =>
  LOCAL_USER_NAMES.some((user) => name.toLowerCase().includes(user));

/** Relógio do disco e da Medusa podem diferir um pouco. */
const SLACK = 5_000;

/** `files`: os saves conhecidos do jogo. `since`: quando a Medusa começou a atender este jogo (ms). */
export function hasMovedSaves(files: string[], since: number) {
  const hasOlder = files.some((file) => {
    if (isOurs(file)) return false;
    try {
      return fs.statSync(file).mtimeMs < since;
    } catch {
      return false;
    }
  });
  if (!hasOlder) return false;
  // Ao lado dos saves, e uma pasta acima: é onde nasceria a pasta do novo usuário.
  const folders = new Set(
    files.flatMap((file) => {
      const folder = path.dirname(file);
      return [folder, path.dirname(folder)];
    })
  );
  return [...folders].some((folder) => {
    try {
      return fs
        .readdirSync(folder)
        .some(
          (name) =>
            isOurs(name) &&
            fs.statSync(path.join(folder, name)).birthtimeMs >= since - SLACK
        );
    } catch {
      return false;
    }
  });
}
