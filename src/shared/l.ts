import i18next from "i18next";
import en from "../locales/medusa/en.json";
import es from "../locales/medusa/es.json";
import { fill, isPortuguese, lookup, lookupMessage } from "./l-core";
import type { Dictionary, Vars } from "./l-core";

const DICTIONARIES: Record<string, Dictionary> = { en, es };

const current = (): Dictionary[] => {
  const language = i18next.language;
  if (isPortuguese(language)) return [];
  const own = DICTIONARIES[language] ?? DICTIONARIES[language.split("-")[0]];
  return own && own !== DICTIONARIES.en ? [own, DICTIONARIES.en] : [DICTIONARIES.en];
};

/** Texto da Medusa no idioma escolhido: l("Olá, {{nome}}", { nome }). */
export const l = (text: string, vars?: Vars): string => fill(lookup(text, current()), vars);

/** Singular ou plural conforme o idioma: ln(3, "{{count}} jogo", "{{count}} jogos"). */
export const ln = (count: number, one: string, other: string, vars?: Vars): string =>
  l(count === 1 ? one : other, { count: count.toLocaleString(locale()), ...vars });

/** Marca um texto que só é traduzido na hora de mostrar (constantes fora de função). */
export const msg = (text: string): string => text;

/** Traduz uma mensagem pronta vinda dos serviços. */
export const lmsg = (message: string): string => lookupMessage(message, current());

/** Idioma para datas e números. */
export const locale = (): string => {
  const language = i18next.language || "pt-BR";
  try {
    return Intl.getCanonicalLocales(language)[0] ?? "pt-BR";
  } catch {
    return "pt-BR";
  }
};

/** Número com uma casa decimal no formato do idioma (12,5 ou 12.5). */
export const decimal = (value: number): string =>
  value.toLocaleString(locale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
