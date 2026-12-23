import { l, lmsg } from "@shared/l";

/** Nome da versão do jogo: os que a Medusa dá sozinha ("Versão principal", "Versão 2") seguem o idioma. */
export function versionName(name: string): string {
  const number = /^Versão (\d+)$/.exec(name)?.[1];
  return number ? l("Versão {{numero}}", { numero: number }) : lmsg(name);
}
