// Medusa — testes do leitor Marshal e das conquistas locais do BLACK SOULS.
//   node scripts/medusa/test-black-souls.mjs
//   node scripts/medusa/test-black-souls.mjs "E:\Torrent jogos\Black Souls Remastered V 0.6.7h PT-BR"   (também confere a instalação real)
// Usa o esbuild do projeto (ou ESBUILD_PATH) para carregar os módulos TypeScript.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const require = createRequire(path.join(root, "package.json"));
const esbuild = require(process.env.ESBUILD_PATH || "esbuild");

const outfile = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "medusa-bs-")), "bs.mjs");
await esbuild.build({
  stdin: {
    contents: `export * from "./src/main/services/achievements/black-souls";
               export * from "./src/main/services/achievements/ruby-marshal";`,
    resolveDir: root,
    loader: "ts",
  },
  bundle: true,
  platform: "node",
  format: "esm",
  outfile,
  logLevel: "error",
});
const bs = await import(pathToFileURL(outfile).href);

let passed = 0;
const test = (name, fn) => {
  fn();
  passed++;
  console.log(`ok - ${name}`);
};
const fixture = path.join(root, "scripts", "medusa", "fixtures", "black-souls-mini");

test("Marshal: save sintético (cabeçalho + conteúdo, _dump, marshal_dump, Bignum, Float, negativos)", () => {
  const [header, contents] = bs.readMarshalSequence(fs.readFileSync(path.join(fixture, "Save01.rvdata2")), 2);
  assert.ok(header instanceof bs.RubyHash);
  assert.equal(bs.symbolKey(contents, "name"), "Jogador");
  assert.equal(bs.symbolKey(contents, "ratio"), 1.5);
  assert.equal(bs.symbolKey(contents, "big"), 2 ** 40);
  assert.equal(bs.symbolKey(contents, "neg"), -300);
  assert.equal(bs.symbolKey(contents, "map").__class, "Table");
  assert.equal(bs.symbolKey(contents, "interp").__class, "Game_Interpreter");
});

test("Black Souls sintético: só conquista com interruptor EXCLUSIVO da vitória", () => {
  const analysis = bs.analyzeBlackSouls(fixture);
  assert.equal(analysis.engine, true);
  assert.equal(analysis.versionMatches, true, analysis.mismatches.join("\n"));
  assert.deepEqual(analysis.evidence.HIENA, [{ switch: 47 }]); // batalha sem ramos → depois é vitória
  assert.deepEqual(analysis.evidence.HADAKA, [{ self: [1, 2, "D"] }]); // interruptor local no ramo "Se vencer"
  assert.equal(analysis.evidence.HAMERUN, undefined); // também ligado por uma cena → fora
  assert.match(analysis.details.HAMERUN, /fora de batalha/);
  assert.equal(analysis.evidence.BUMEREN, undefined); // ligado ao PERDER → nunca é prova
  assert.match(analysis.excluded.A_END, /final/i);
  const state = bs.readSaveState(fs.readFileSync(path.join(fixture, "Save01.rvdata2")));
  assert.deepEqual(bs.provenAchievements(state, analysis.evidence).sort(), ["HADAKA", "HIENA", "SHIRAYUKI"]);
});

test("Black Souls sintético: trava pela condição da página só vale se for zerada junto com a prova", () => {
  const analysis = bs.analyzeBlackSouls(fixture);
  // S176 também é ligado por uma cena que exige S502; o reinício zera 176 e 502 juntos → serve.
  assert.deepEqual(analysis.evidence.SHIRAYUKI, [{ switch: 176, unless: [[502]] }]);
  // S178 também é ligado por cena que exige S503, mas 503 é desligado sozinho → não serve.
  assert.equal(analysis.evidence.RAPUN, undefined);
  // Save02: a cena alternativa pode ter rodado (502 ligado) → Branca de Neve não é marcada.
  const other = bs.readSaveState(fs.readFileSync(path.join(fixture, "Save02.rvdata2")));
  assert.deepEqual(bs.provenAchievements(other, analysis.evidence).sort(), ["HADAKA", "HIENA"]);
  // Motivos em linguagem simples para a interface; detalhe técnico separado.
  assert.ok(!/sw:|interruptor/i.test(analysis.excluded.RAPUN));
  assert.match(analysis.details.RAPUN, /sw:178/);
});

test("Black Souls: outra versão (nome de chefe diferente) não é habilitada", () => {
  const copy = fs.mkdtempSync(path.join(os.tmpdir(), "medusa-bs-v-"));
  fs.cpSync(fixture, copy, { recursive: true });
  // Corrompe o nome de um grupo: a análise tem de recusar a versão.
  const troops = path.join(copy, "Data", "Troops.rvdata2");
  const raw = fs.readFileSync(troops);
  const at = raw.indexOf(Buffer.from("Hyena of Hunger"));
  raw.write("Hyena of Hungry", at, "latin1");
  fs.writeFileSync(troops, raw);
  const analysis = bs.analyzeBlackSouls(copy);
  assert.equal(analysis.versionMatches, false);
  assert.deepEqual(analysis.evidence, {});
});

const real = process.argv[2];
if (real) {
  test(`instalação real: ${real}`, () => {
    const started = Date.now();
    const analysis = bs.analyzeBlackSouls(real);
    assert.equal(analysis.versionMatches, true, analysis.mismatches.join("\n") + analysis.problems.join("\n"));
    console.log(`   análise em ${Date.now() - started} ms; ${analysis.dataFiles} arquivos de dados`);
    console.log(`   detectáveis (${Object.keys(analysis.evidence).length}): ${Object.keys(analysis.evidence).join(", ")}`);
    console.log(`   não detectáveis (${Object.keys(analysis.excluded).length}): ${Object.keys(analysis.excluded).join(", ")}`);
    for (const slot of bs.saveSlots(real)) {
      if (!fs.existsSync(slot)) continue;
      const state = bs.readSaveState(fs.readFileSync(slot));
      const proven = bs.provenAchievements(state, analysis.evidence);
      const hours = state.frames ? (state.frames / 60 / 3600).toFixed(2) : "?";
      console.log(`   ${path.basename(slot)} (${hours} h de jogo): ${proven.length} comprovadas`);
    }
  });
}

fs.rmSync(path.dirname(outfile), { recursive: true, force: true });
console.log(`\n${passed} testes passaram`);
