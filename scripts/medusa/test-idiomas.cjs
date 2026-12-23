/** Textos próprios da Medusa: nada preso em português e o inglês completo. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const ts = require("typescript");
const { root, markedTexts, serviceMessages, looseTexts, FIXED } = require("./idiomas-textos.cjs");

const dir = path.join(root, "src/locales/medusa");
const languages = Object.fromEntries(
  fs.readdirSync(dir).filter((file) => file.endsWith(".json")).map((file) => [file.slice(0, -5), JSON.parse(fs.readFileSync(path.join(dir, file), "utf8"))])
);
assert.deepEqual(Object.keys(languages), ["en"]);
assert.deepEqual(fs.readdirSync(path.join(root, "src/locales")).sort(), ["en", "index.ts", "medusa", "pt-BR"], "só português e inglês");

const loose = looseTexts();
assert.deepEqual(loose, [], "texto em português fora de l():\n" + loose.join("\n"));

const wanted = new Set([...markedTexts().keys(), ...serviceMessages().keys(), ...FIXED]);
const variables = (text) => [...new Set(text.match(/\{\{\w+\}\}/g) ?? [])].sort().join(" ");
for (const [language, texts] of Object.entries(languages)) {
  const missing = [...wanted].filter((text) => !texts[text]);
  assert.deepEqual(missing, [], `${language}: sem tradução`);
  const extra = Object.keys(texts).filter((text) => !wanted.has(text));
  assert.deepEqual(extra, [], `${language}: tradução de texto que não existe mais`);
  for (const [text, translated] of Object.entries(texts)) assert.equal(variables(translated), variables(text), `${language}: variáveis de "${text}"`);
  // Os três tipos de conquista nunca se confundem, em nenhum idioma.
  const origins = [texts["Local da Medusa"], "Goldberg", texts["Emulador"], "Steam"];
  assert.equal(new Set(origins).size, origins.length, `${language}: origens das conquistas`);
}

// Busca e preenchimento.
const core = { exports: {} };
new Function("exports", "module", ts.transpileModule(fs.readFileSync(path.join(root, "src/shared/l-core.ts"), "utf8"), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText)(core.exports, core);
const { fill, isPortuguese, supportedLanguage, lookup, lookupMessage } = core.exports;
const { en } = languages;
assert.ok(isPortuguese("pt-BR") && isPortuguese("pt-PT") && isPortuguese(null) && !isPortuguese("en") && !isPortuguese("fr"));
for (const [from, to] of [["pt-BR", "pt-BR"], ["pt-PT", "pt-BR"], ["pt", "pt-BR"], ["en-US", "en"], ["es", "en"], ["fr-FR", "en"], ["", "en"], [undefined, "en"]]) assert.equal(supportedLanguage(from), to);
assert.equal(fill(lookup("Nível {{level}}", [en]), { level: 5 }), "Level 5");
assert.equal(lookup("Voltar", []), "Voltar");
assert.equal(lookup("Voltar", [{}, en]), "Back", "sem o texto no idioma: inglês");
assert.equal(lookupMessage("Feche o jogo antes de sincronizar o save.", [en]), en["Feche o jogo antes de sincronizar o save."]);
assert.equal(lookupMessage("steam_appid.txt criado (620) em D:\\Jogos\\P2", [en]), "steam_appid.txt created (620) in D:\\Jogos\\P2");
assert.equal(lookupMessage("Não foi possível escrever em C:\\a: EPERM: x", [en]), "Could not write to C:\\a: EPERM: x");
assert.equal(lookupMessage("ETIMEDOUT 1.2.3.4", [en]), "ETIMEDOUT 1.2.3.4", "mensagem desconhecida fica como veio");
const composed = lookupMessage(
  "A Medusa não achou este jogo na Steam. Procurou por “Meu Jogo” (nome do jogo na biblioteca), “abc” (nome do .exe). Ele pode não estar à venda na Steam ou ter outro nome lá. Se você renomear o jogo com o nome da loja, a Medusa procura de novo sozinha. Jogos de mesmo nome na Steam foram descartados por serem bem mais novos que o executável: 10 (lançado em 2013, o .exe é de 2001).",
  [en]
);
assert.ok(composed.includes("“Meu Jogo” (game name in the library), “abc” (.exe name)") && composed.endsWith("10 (released in 2013, the .exe is from 2001)."), composed);
assert.equal(lookupMessage("Hollow Knight", [en]), "Hollow Knight");
console.log(`OK: ${wanted.size} textos da Medusa em português e inglês`);

// Arquivos herdados do Hydra: português sem nada caindo no inglês.
const inherited = (language) => JSON.parse(fs.readFileSync(path.join(root, "src/locales", language, "translation.json"), "utf8"));
const base = inherited("en");
for (const language of ["pt-BR"]) {
  const own = inherited(language);
  const missing = Object.keys(base).filter((section) => typeof base[section] === "object").flatMap((section) => Object.keys(base[section]).filter((key) => !own[section]?.[key]).map((key) => `${section}.${key}`));
  assert.deepEqual(missing, [], `${language}: textos que apareceriam em inglês`);
}
console.log("OK: português completo nos textos herdados");
