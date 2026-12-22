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
      if (found) return fill(dictionary[key], Object.fromEntries(names.map((name, i) => [name, found[i + 1]])));
    }
  }
  return message;
};
