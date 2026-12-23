/**
 * Textos próprios da Medusa em outros idiomas.
 *
 * No código, o texto é escrito em português: l("Abrir pasta"). Ele mesmo é a chave nos arquivos de
 * src/locales/medusa/en.json.
 * scripts/medusa/test-idiomas.cjs acusa texto sem tradução.
 */
export type Dictionary = Record<string, string>;
export type Vars = Record<string, string | number | null | undefined>;

export const isPortuguese = (language?: string | null) => !language || /^pt\b/i.test(language);

/** A Medusa tem português e inglês: qualquer português vira pt-BR; os demais idiomas, inglês. */
export const supportedLanguage = (language?: string | null) => (language && isPortuguese(language) ? "pt-BR" : "en");

export const fill = (text: string, vars?: Vars) =>
  vars ? text.replace(/\{\{(\w+)\}\}/g, (all, name) => (name in vars ? String(vars[name] ?? "") : all)) : text;

/** Tradução sem preencher as variáveis. "dictionaries" vai do idioma escolhido ao inglês. */
export const lookup = (text: string, dictionaries: Dictionary[]): string => {
  for (const dictionary of dictionaries) if (dictionary[text]) return dictionary[text];
  return text;
};

const patterns = new Map<Dictionary, { regex: RegExp; names: string[]; key: string }[]>();

/** Traduz uma mensagem já pronta (erros e motivos vindos dos serviços), mesmo com valores no meio. */
export const lookupMessage = (message: string, dictionaries: Dictionary[]): string => {
  const exact = lookup(message, dictionaries);
  if (exact !== message) return exact;
  for (const dictionary of dictionaries) {
    let list = patterns.get(dictionary);
    if (!list) {
      list = Object.keys(dictionary)
        // Só modelos com texto fixo suficiente para não casar com qualquer frase.
        .filter((key) => key.includes("{{") && key.replace(/\{\{\w+\}\}/g, "").trim().length >= 12)
        .sort((a, b) => b.length - a.length)
        .map((key) => {
          const names: string[] = [];
          const source = key.split(/(\{\{\w+\}\})/).map((part) => {
            const name = /^\{\{(\w+)\}\}$/.exec(part)?.[1];
            if (!name) return part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
            names.push(name);
            return "([\\s\\S]*?)";
          });
          return { regex: new RegExp(`^${source.join("")}$`), names, key };
        });
      patterns.set(dictionary, list);
    }
    for (const { regex, names, key } of list) {
      const found = regex.exec(message);
      if (found) return fill(dictionary[key], Object.fromEntries(names.map((name, i) => [name, value(found[i + 1], dictionaries)])));
    }
  }
  // Mensagem montada com mais de um texto: traduz o maior começo conhecido e segue com o resto.
  const breaks = [...message.matchAll(/[.!?”)] (?=[\p{Lu}“])/gu)].map((found) => found.index + 1).reverse();
  for (const at of breaks) {
    const start = message.slice(0, at);
    const translated = lookupMessage(start, dictionaries);
    if (translated !== start) return `${translated} ${lookupMessage(message.slice(at + 1), dictionaries)}`;
  }
  return message;
};

/** Valor no meio da mensagem: nomes ficam como estão; explicações da Medusa entre parênteses são traduzidas. */
function value(text: string, dictionaries: Dictionary[]): string {
  const whole = text.includes(" ") ? lookup(text, dictionaries) : text;
  if (whole !== text) return whole;
  return text.replace(/\(([^()]* [^()]*)\)/g, (_all, inner: string) => `(${lookupMessage(inner, dictionaries)})`);
}
