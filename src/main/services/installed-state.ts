/**
 * A Medusa — o jogo ainda está no PC? (sem Electron nem banco: testado em scripts/medusa/test-instalado.mjs)
 *
 * Arquivos removidos por aqui, pelo desinstalador do jogo ou à mão: a página volta a oferecer o download.
 * O caminho antigo fica anotado: se os arquivos voltarem (restaurados pelo antivírus, por exemplo), o botão
 * Jogar volta sozinho.
 */
import fs from "node:fs/promises";
import path from "node:path";
import type { Game } from "@types";

const isMissing = (file: string) =>
  fs.access(file).then(
    () => false,
    (error: NodeJS.ErrnoException) => error.code === "ENOENT"
  );

export type InstallChange = Partial<
  Pick<
    Game,
    "executablePath" | "missingExecutablePath" | "installedSizeInBytes"
  >
>;

/** O que muda no registro do jogo; null = nada. `otherVersions`: executáveis das outras versões dele. */
export async function installChange(
  game: Pick<Game, "shop" | "executablePath" | "missingExecutablePath">,
  otherVersions: () => Promise<string[]>
): Promise<InstallChange | null> {
  // Jogo adicionado pelo .exe não tem download para oferecer no lugar.
  if (game.shop === "custom") return null;

  const { executablePath: current, missingExecutablePath: old } = game;
  if (!current) {
    if (!old || (await isMissing(old))) return null;
    return { executablePath: old, missingExecutablePath: null };
  }
  if (!(await isMissing(current))) return null;
  // Disco externo desligado: o jogo continua lá.
  if (await isMissing(path.parse(current).root)) return null;

  for (const other of await otherVersions()) {
    if (
      path.normalize(other) !== path.normalize(current) &&
      !(await isMissing(other))
    ) {
      return { executablePath: other };
    }
  }
  return {
    executablePath: null,
    missingExecutablePath: current,
    installedSizeInBytes: null,
  };
}
