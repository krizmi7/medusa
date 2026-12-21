// Medusa — testes do tempo de jogo (conta por PC e horas lidas do save). node scripts/medusa/test-tempo.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-tempo-"));
await esbuild.build({
  stdin: { contents: `export * from "./playtime-ledger"; export * from "./save-playtime";`, resolveDir: path.join(root, "src", "main", "services"), loader: "ts" },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const T = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
const H = 3_600_000;
let passed = 0;
const test = (name, fn) => { fn(); passed++; console.log(`ok - ${name}`); };

// Simula a Medusa num PC: joga (o launcher soma no total) e sincroniza com o "Drive" (mesma regra da conta).
const pc = (id, hours = 0) => ({ id, game: { playTimeInMilliseconds: hours * H } });
const play = (p, hours) => { p.game.playTimeInMilliseconds += hours * H; };
let drive = null;
const sync = (p) => {
  let ledger = T.settle(p.game, p.id);
  if (drive) ledger = T.mergeLedgers(ledger, T.fromRemote(drive.tempo, drive.playTimeInMilliseconds));
  p.game = { playTimeInMilliseconds: T.totalOf(ledger), libreTempo: ledger };
  drive = { tempo: ledger, playTimeInMilliseconds: T.totalOf(ledger) };
};
const hours = (p) => p.game.playTimeInMilliseconds / H;

test("dois PCs jogando o mesmo jogo: as horas somam (antes ficava só o maior)", () => {
  drive = null;
  const a = pc("A", 10), b = pc("B");
  sync(a); sync(b);
  assert.equal(hours(b), 10);
  play(a, 1); play(b, 2);
  sync(a); sync(b); sync(a);
  assert.equal(hours(a), 13);
  assert.equal(hours(b), 13);
});

test("sincronizar várias vezes não soma de novo", () => {
  drive = null;
  const a = pc("A", 5), b = pc("B");
  for (let i = 0; i < 6; i++) { sync(a); sync(b); }
  play(b, 1);
  for (let i = 0; i < 6; i++) { sync(a); sync(b); }
  assert.equal(hours(a), 6);
  assert.equal(hours(b), 6);
});

test("biblioteca de versão antiga (sem conta por PC) continua valendo pelo tempo dela", () => {
  const ledger = T.mergeLedgers(T.settle({ playTimeInMilliseconds: 2 * H }, "A"), T.fromRemote(undefined, 7 * H));
  assert.equal(T.totalOf(ledger) / H, 7);
});

test("horas do save são piso: restaurar o save de outro PC traz as horas sem duplicar", () => {
  drive = null;
  const a = pc("A", 10);
  sync(a);
  const b = pc("B");
  // B ainda não recebeu a biblioteca, mas restaurou o save (que diz 10 h).
  b.game = { playTimeInMilliseconds: 10 * H, libreTempo: T.withFloor(T.settle(b.game, "B"), 10 * H) };
  sync(b);
  assert.equal(hours(b), 10);
  play(b, 1);
  b.game = { ...b.game, libreTempo: T.withFloor(T.settle(b.game, "B"), 11 * H) };
  b.game.playTimeInMilliseconds = T.totalOf(b.game.libreTempo);
  sync(b); sync(a);
  assert.equal(hours(a), 11);
});

test("repetidas do mesmo jogo no mesmo PC: sessões de cada uma somam", () => {
  const one = T.settle({ playTimeInMilliseconds: 2 * H, libreTempo: { base: 0, devices: { A: 1 * H }, floor: 0, shown: 1 * H } }, "A");
  const two = T.settle({ playTimeInMilliseconds: 3 * H, libreTempo: { base: 0, devices: { A: 3 * H }, floor: 0, shown: 3 * H } }, "A");
  assert.equal(T.totalOf(T.uniteLedgers(one, two, "A")) / H, 5);
});

test("tempo diminuído à mão passa a valer neste PC", () => {
  const ledger = T.settle({ playTimeInMilliseconds: 1 * H, libreTempo: { base: 4 * H, devices: { A: H }, floor: 0, shown: 5 * H } }, "A");
  assert.equal(T.totalOf(ledger) / H, 1);
});

// ------------------------------------------------------------------ horas dentro do save
/** Escritor mínimo do Marshal do Ruby (só o que os saves usam aqui). */
const fixnum = (n) => {
  if (n === 0) return Buffer.from([0]);
  if (n > 0 && n < 123) return Buffer.from([n + 5]);
  const bytes = [];
  for (let v = n; v > 0; v = Math.floor(v / 256)) bytes.push(v & 255);
  return Buffer.from([bytes.length, ...bytes]);
};
const sym = (name) => Buffer.concat([Buffer.from(":"), fixnum(name.length), Buffer.from(name)]);
const int = (n) => Buffer.concat([Buffer.from("i"), fixnum(n)]);
const marshal = (...parts) => Buffer.concat([Buffer.from([4, 8]), ...parts]);
const object = (cls, ivars) => Buffer.concat([Buffer.from("o"), sym(cls), fixnum(Object.keys(ivars).length),
  ...Object.entries(ivars).flatMap(([k, v]) => [sym("@" + k), v])]);
const hash = (pairs) => Buffer.concat([Buffer.from("{"), fixnum(pairs.length), ...pairs.flatMap(([k, v]) => [k, v])]);

test("RPG Maker VX Ace (.rvdata2): frames_on_save do sistema", () => {
  const save = Buffer.concat([marshal(hash([])), marshal(hash([[sym("system"), object("Game_System", { frames_on_save: int(2 * 3600 * 60) })]]))]);
  assert.equal(T.playtimeInSave("Save01.rvdata2", save), 2 * H);
});

test("RPG Maker XP (.rxdata, 40 quadros/s) e VX (.rvdata, 60 quadros/s)", () => {
  const xp = Buffer.concat([marshal(Buffer.from("[\0")), marshal(int(3 * 3600 * 40))]);
  assert.equal(T.playtimeInSave("Save1.rxdata", xp), 3 * H);
  const vx = Buffer.concat([marshal(Buffer.from("[\0")), marshal(int(3600 * 60))]);
  assert.equal(T.playtimeInSave("Save1.rvdata", vx), H);
});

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

test("RPG Maker MV (.rpgsave, LZString): save e arquivo global", () => {
  const json = JSON.stringify({ system: { _framesOnSave: 5 * 3600 * 60 }, party: { gold: 10 }, texto: "ação é ü 日本" });
  const packed = lzCompressBase64(json);
  assert.equal(T.lzDecompressBase64(packed), json);
  assert.equal(T.playtimeInSave("file1.rpgsave", Buffer.from(packed)), 5 * H);
  const global = lzCompressBase64(JSON.stringify([null, { playtime: "01:30:00" }, { playtime: "12:00:05" }]));
  assert.equal(T.playtimeInSave("global.rpgsave", Buffer.from(global)), (12 * 3600 + 5) * 1000);
});

test("RPG Maker MZ (.rmmzsave, zlib)", () => {
  const save = zlib.deflateSync(JSON.stringify({ system: { _framesOnSave: 7200 * 60 } }));
  assert.equal(T.playtimeInSave("file3.rmmzsave", save), 2 * H);
});

test("formato desconhecido ou arquivo quebrado: não inventa horas", () => {
  assert.equal(T.playtimeInSave("save.dat", Buffer.from("qualquer")), null);
  assert.equal(T.playtimeInSave("Save01.rvdata2", Buffer.from([4, 8, 1, 2])), null);
});

const game = path.join(dir, "jogo");
await fs.mkdir(path.join(game, "www", "save"), { recursive: true });
await fs.writeFile(path.join(game, "Game.exe"), "");
await fs.writeFile(path.join(game, "www", "save", "file1.rpgsave"), lzCompressBase64(JSON.stringify({ system: { _framesOnSave: 3600 * 60 } })));
await fs.writeFile(path.join(game, "www", "save", "file2.rpgsave"), lzCompressBase64(JSON.stringify({ system: { _framesOnSave: 4 * 3600 * 60 } })));
const files = T.installSaveFiles(path.join(game, "Game.exe"));
assert.equal(files.length, 2);
assert.equal(T.playtimeFromSaves(files), 4 * H);
console.log("ok - saves achados na instalação, piso = maior slot");
passed++;

await fs.rm(dir, { recursive: true, force: true });
console.log(`${passed} testes OK`);
