// Medusa — testes das conquistas pelo save em qualquer RPG Maker. node scripts/medusa/test-rpgmaker.mjs
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "medusa-rpgmaker-"));
await esbuild.build({
  stdin: { contents: `export * from "./achievements/rpgmaker-auto"; export * from "./achievements/black-souls";`, resolveDir: path.join(root, "src", "main", "services"), loader: "ts" },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const R = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
let passed = 0;
const test = (name, fn) => { fn(); passed++; console.log(`ok - ${name}`); };

// LZString.compressToBase64 (só para o teste gerar um save do MV como o jogo grava).
function lzCompressBase64(input) {
  const keys = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";
  const bits = 6, out = [];
  const dict = {}, created = {};
  let c, wc, w = "", enlargeIn = 2, dictSize = 3, numBits = 2, val = 0, pos = 0;
  const write = (value, count) => {
    for (let i = 0; i < count; i++) {
      val = (val << 1) | (value & 1);
      if (pos === bits - 1) { pos = 0; out.push(keys.charAt(val)); val = 0; } else pos++;
      value >>= 1;
    }
  };
  const writeBit = (bit) => { val = (val << 1) | bit; if (pos === bits - 1) { pos = 0; out.push(keys.charAt(val)); val = 0; } else pos++; };
  const emit = () => {
    if (Object.prototype.hasOwnProperty.call(created, w)) {
      if (w.charCodeAt(0) < 256) { for (let i = 0; i < numBits; i++) writeBit(0); write(w.charCodeAt(0), 8); }
      else { let v = 1; for (let i = 0; i < numBits; i++) { writeBit(v & 1); v = 0; } write(w.charCodeAt(0), 16); }
      enlargeIn--; if (enlargeIn === 0) { enlargeIn = Math.pow(2, numBits); numBits++; }
      delete created[w];
    } else write(dict[w], numBits);
    enlargeIn--; if (enlargeIn === 0) { enlargeIn = Math.pow(2, numBits); numBits++; }
  };
  for (let i = 0; i < input.length; i++) {
    c = input.charAt(i);
    if (!Object.prototype.hasOwnProperty.call(dict, c)) { dict[c] = dictSize++; created[c] = true; }
    wc = w + c;
    if (Object.prototype.hasOwnProperty.call(dict, wc)) w = wc;
    else { emit(); dict[wc] = dictSize++; w = String(c); }
  }
  if (w !== "") emit();
  write(2, numBits);
  for (;;) { val <<= 1; if (pos === bits - 1) { out.push(keys.charAt(val)); break; } pos++; }
  const text = out.join("");
  return text + "===".slice(0, (4 - (text.length % 4)) % 4);
}


test("descrição \"Defeat X\" liga a conquista ao grupo de inimigos de mesmo nome (nomes em qualquer ordem)", () => {
  const troops = [{ id: 1, name: "Corpse Thief Hare, Corpse Carrier Burke" }, { id: 2, name: "Hyena of Hunger" }, { id: 3, name: "Hollow*3" },
    { id: 4, name: "Hansel and Gretel" }, { id: 5, name: "Hyena of Hunger" }, { id: 6, name: "ヘンゼル, グレーテル" }];
  const mapping = R.bossMapping([
    { name: "hea", description: "Defeat Corpse Carrier Burke, Corpse Thief Hare." },
    { name: "HIENA", description: "Defeat Hyena of Hunger" },
    { name: "HENZERU", description: "Defeat Gretel and Hansel" },
    { name: "Mystery", description: "Defeat Mabel and choose the mystery reward." },
    { name: "fall", description: "Die from falling." },
    { name: "BYNAME", displayName: "Hollow" },
    { name: "COINS", displayName: "Slime", description: "Earn 100 coins with the Slime." },
  ], troops);
  assert.deepEqual(mapping, { hea: [1], HIENA: [2, 5], HENZERU: [4], BYNAME: [3] });
});

test("descrição \"Obtain X\" liga ao item de mesmo nome, inclusive só pelo nome entre colchetes", () => {
  const items = [{ kind: "item", id: 7, name: "Conto de fadas 【Rapunzel】" }, { kind: "weapon", id: 2, name: "Moonlight Greatsword" },
    { kind: "item", id: 9, name: "Potion" }, { kind: "item", id: 10, name: "Conto de fadas [    ]" }];
  assert.deepEqual(R.itemMapping([
    { name: "rapun", description: "Obtain Fairy Tale [Rapunzel]." },
    { name: "sword", description: "Get the Moonlight Greatsword" },
    { name: "bluebeard", description: "Obtain Fairy Tale [Bluebeard]." },
    { name: "blank", description: "Obtain Fairy Tale [      ]." },
  ], items), { rapun: [{ kind: "item", id: 7 }], sword: [{ kind: "weapon", id: 2 }] });
});

test("VX Ace (Ruby): mesma prova do BLACK SOULS, mas ligada pela descrição e sem lista à mão", () => {
  const game = path.join(root, "scripts", "medusa", "fixtures", "black-souls-mini");
  const analysis = R.analyzeRpgMaker(game, [
    { name: "HIENA", description: "Defeat Hyena of Hunger" },
    { name: "HAMERUN", description: "Defeat Pied Piper of Elixir" },
    { name: "A_END", description: "Ending A" },
  ]);
  assert.equal(analysis.engine, "vxace");
  assert.deepEqual(analysis.evidence.HIENA, [{ switch: 47 }]);
  assert.equal(analysis.evidence.HAMERUN, undefined);
  assert.match(analysis.excluded.A_END, /não achou/);
  const save = R.readSave("Save01.rvdata2", fs.readFileSync(path.join(game, "Save01.rvdata2")));
  assert.deepEqual(R.provenBy(save, analysis.evidence), ["HIENA"]);
  // O resultado bate com o analisador feito à mão para o BLACK SOULS.
  assert.deepEqual(R.analyzeBlackSouls(game).evidence.HIENA, analysis.evidence.HIENA);
});

test("MV (JSON): chefe pelo ramo de vitória, interruptor local e item no inventário", () => {
  const game = path.join(dir, "mv");
  const data = path.join(game, "www", "data");
  fs.mkdirSync(data, { recursive: true });
  const cmd = (code, indent, parameters = []) => ({ code, indent, parameters });
  fs.writeFileSync(path.join(data, "Troops.json"), JSON.stringify([null, { id: 1, name: "Slime", pages: [] }, { id: 2, name: "Dragon King", pages: [] }]));
  fs.writeFileSync(path.join(data, "CommonEvents.json"), JSON.stringify([null, { id: 1, list: [cmd(121, 0, [9, 9, 0]), cmd(0, 0)] }]));
  fs.writeFileSync(path.join(data, "Map001.json"), JSON.stringify({ events: [null, { id: 1, pages: [{ conditions: { switch1Valid: false }, list: [
    cmd(301, 0, [0, 2, true, true]), cmd(601, 0), cmd(121, 1, [5, 5, 0]), cmd(123, 1, ["A", 0]), cmd(602, 0), cmd(121, 1, [6, 6, 0]), cmd(604, 0),
    cmd(301, 0, [0, 1, false, false]), cmd(121, 0, [9, 9, 0]), cmd(0, 0),
  ] }] }] }));
  fs.writeFileSync(path.join(data, "Items.json"), JSON.stringify([null, { id: 1, name: "Golden Key" }, { id: 2, name: "Potion" }]));
  const schema = [
    { name: "DRAGON", description: "Defeat Dragon King." },
    { name: "SLIME", description: "Defeat Slime" },
    { name: "KEY", description: "Find the Golden Key" },
  ];
  const analysis = R.analyzeRpgMaker(game, schema);
  assert.equal(analysis.engine, "mv");
  assert.deepEqual(analysis.evidence.DRAGON, [{ switch: 5 }, { self: [1, 1, "A"] }]);
  // O interruptor 9 também é ligado por um evento comum: não prova a vitória contra o Slime.
  assert.equal(analysis.evidence.SLIME, undefined);
  assert.deepEqual(analysis.evidence.KEY, [{ item: ["item", 1] }]);
  const save = (switches, self, items) => Buffer.from(lzCompressBase64(JSON.stringify({
    system: { "@": "Game_System" }, switches: { "@": "Game_Switches", _data: switches }, selfSwitches: { "@": "Game_SelfSwitches", _data: self },
    party: { "@": "Game_Party", _items: items, _weapons: {}, _armors: {} },
  })));
  const won = R.readSave("file1.rpgsave", save([null, false, false, false, false, true], {}, { 1: 1 }));
  assert.deepEqual(R.provenBy(won, analysis.evidence).sort(), ["DRAGON", "KEY"]);
  const fled = R.readSave("file2.rpgsave", save([null, false, false, false, false, false, true], {}, {}));
  assert.deepEqual(R.provenBy(fled, analysis.evidence), []);
  const self = R.readSave("file3.rpgsave", save([], { "1,1,A": true }, {}));
  assert.deepEqual(R.provenBy(self, analysis.evidence), ["DRAGON"]);
});

test("dados criptografados ou outro motor: nada é ligado e o motivo é dito", () => {
  const game = path.join(dir, "enc");
  fs.mkdirSync(game, { recursive: true });
  fs.writeFileSync(path.join(game, "Game.rgss3a"), "x");
  const analysis = R.analyzeRpgMaker(game, [{ name: "A", description: "Defeat X" }]);
  assert.deepEqual(analysis.evidence, {});
  assert.match(analysis.problems[0], /criptografados/);
  assert.throws(() => R.readSave("save.dat", Buffer.from("x")));
});

fs.rmSync(dir, { recursive: true, force: true });
console.log(`${passed} testes OK`);
