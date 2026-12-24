/** A Medusa — o que é frase e o que pode ser trocado dentro dela sem quebrar o jogo. */

const unquote = (value: string) => value.trim().replace(/^"([\s\S]*)"$/, "$1");

/** Caminhos, nomes internos e números não são frases. */
export const isPhrase = (value: string) => {
  const text = unquote(value);
  return (
    /\p{L}{2}/u.test(text) &&
    !/^(?:true|false|null|none)$/i.test(text) &&
    !/^\S*\w[._/\\:]+\w\S*$/.test(text) &&
    !/^#?[\da-f]{6,}$/i.test(text)
  );
};

/** Os códigos que o jogo troca ou lê dentro da frase: se mudarem, ele pode dar erro. */
const PRINTF = /%(?:\d+\$)?[-+0#]*\d*(?:\.\d+)?(?:hs|ls|l{0,2}[dufxsci])/g;
const CODES =
  /%\w+%|%\d+|\{[^{}\s]*\}|<\/?\w[^<>]*>|&lt;.*?&gt;|\$\w+|\[[A-Z_\d]{2,}\]|~\w+~|\\\[\w+\]|\\[a-mo-qsu-z]\[?\d*\]?/g;
const codesOf = (value: string) =>
  JSON.stringify([
    // A ordem destes é a ordem em que o jogo entrega os valores.
    value.match(PRINTF) ?? [],
    (value.replace(PRINTF, " ").match(CODES) ?? []).sort(),
  ]);
/** (Texto="Sim",Valor=3): o que não está entre aspas precisa ser igual. */
const shapeOf = (value: string) =>
  /[(=][^"]*"/.test(value)
    ? value.replace(/"(?:[^"\\]|\\.)*"/g, '""')
    : String(/^\s*"/.test(value));
/** Os mesmos códigos dentro da frase, e ela não veio vazia. */
export const sameCodes = (original: string, translated: string) =>
  !!unquote(translated).trim() && codesOf(original) === codesOf(translated);
export const fits = (original: string, translated: string) =>
  sameCodes(original, translated) && shapeOf(original) === shapeOf(translated);
