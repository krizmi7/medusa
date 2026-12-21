// Medusa — testes do leitor universal de conquistas gravadas pelo próprio jogo. node scripts/medusa/test-registros.mjs
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "medusa-registros-"));
await esbuild.build({
  entryPoints: [path.join(root, "src", "main", "services", "achievements", "game-records.ts")],
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const R = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
let passed = 0;
const test = (name, fn) => { fn(); passed++; console.log(`ok - ${name}`); };
const API = ["ENDING_GOOD", "MET_SAYORI", "ALL_ENDINGS", "BOSS_1", "BOSS_2", "WIN"];
const scan = (name, text) => R.scanFile(name, Buffer.from(text), API);
const got = (result) => [...result.unlocked.keys()].sort();

test("JSON: dicionário de conquistas com true/false e com objetos de estado", () => {
  assert.deepEqual(got(scan("save.json", JSON.stringify({ player: { gold: 3 }, achievements: { BOSS_1: true, BOSS_2: false, ENDING_GOOD: { unlocked: 1 } } }))), ["BOSS_1", "ENDING_GOOD"]);
});

test("JSON: lista de desbloqueadas e lista de objetos {id, achieved}", () => {
  assert.deepEqual(got(scan("a.json", JSON.stringify({ unlockedAchievements: ["boss_1", "ending-good"] }))), ["BOSS_1", "ENDING_GOOD"]);
  assert.deepEqual(got(scan("b.json", JSON.stringify({ list: [{ id: "BOSS_1", achieved: true }, { id: "BOSS_2", achieved: false }] }))), ["BOSS_1"]);
});

test("um nome solto não prova nada (precisa ser um registro com dois ou mais nomes)", () => {
  assert.deepEqual(got(scan("c.json", JSON.stringify({ win: true, gold: 10 }))), []);
  // lista de nomes sem dizer que são desbloqueadas: cita, mas não marca
  const listed = scan("d.json", JSON.stringify({ names: ["BOSS_1", "BOSS_2"] }));
  assert.deepEqual(got(listed), []);
  assert.equal(listed.seen.size, 2);
});

test("INI / texto: nome=1 e seções [nome] com Achieved=1; XML", () => {
  assert.deepEqual(got(scan("x.ini", "[Stats]\nBOSS_1=1\nBOSS_2=0\nENDING_GOOD = true\n")), ["BOSS_1", "ENDING_GOOD"]);
  assert.deepEqual(got(scan("y.ini", "[BOSS_1]\nAchieved=1\nUnlockTime=1700000000\n[BOSS_2]\nAchieved=0\n")), ["BOSS_1"]);
  assert.deepEqual(got(scan("z.xml", "<save><BOSS_1>true</BOSS_1><BOSS_2>false</BOSS_2></save>")), ["BOSS_1"]);
  assert.deepEqual(got(scan("w.xml", '<a><ach name="BOSS_2" unlocked="true"/><ach name="BOSS_1" unlocked="false"/></a>')), ["BOSS_2"]);
});

test("contador não é conquista feita; data de desbloqueio é", () => {
  assert.deepEqual(got(scan("s.json", JSON.stringify({ stats: { BOSS_1: 57, BOSS_2: 0 } }))), []);
  assert.deepEqual(got(scan("t.json", JSON.stringify({ achievements: { BOSS_1: 1700000000, BOSS_2: 0 } }))), ["BOSS_1"]);
  assert.deepEqual(got(scan("u.ini", "BOSS_1=57\nBOSS_2=0\n")), []);
});

test("primeira conquista sozinha: lista de desbloqueadas ou nome que não aparece por acaso", () => {
  assert.deepEqual(got(scan("v.json", JSON.stringify({ unlocked: ["BOSS_1"] }))), ["BOSS_1"]);
  assert.deepEqual(got(scan("w.json", JSON.stringify({ flags: { ENDING_GOOD: true }, gold: 3 }))), ["ENDING_GOOD"]);
});

test("lista com quase todas as conquistas sob \"achievements\" é a lista de definições, não progresso", () => {
  const all = scan("defs.json", JSON.stringify({ achievements: API }));
  assert.deepEqual(got(all), []);
  assert.equal(all.seen.size, API.length);
  assert.deepEqual(got(scan("some.json", JSON.stringify({ achievements: ["BOSS_1", "BOSS_2"] }))), ["BOSS_1", "BOSS_2"]);
});

test("arquivo binário/criptografado é ignorado", () => {
  const junk = Buffer.from(Array.from({ length: 2000 }, (_, i) => (i * 37) % 256));
  assert.deepEqual(got(R.scanFile("save.dat", junk, API)), []);
});

test("Ren'Py: conquistas concedidas no arquivo persistent (pickle protocolo 2 e 5)", () => {
  for (const proto of [2, 5]) {
    const data = fs.readFileSync(path.join(root, "scripts", "medusa", "fixtures", "renpy", `persistent-p${proto}`));
    const result = R.scanFile("persistent", data, API);
    assert.deepEqual(got(result), ["ENDING_GOOD", "MET_SAYORI"], `protocolo ${proto}`);
  }
});

test("Unity PlayerPrefs (registro): hash djb2 confere e DWORD 1 = feita", () => {
  assert.equal(R.playerPrefsHash("DeckBase"), "DeckBase_h3232628825");
  const reg = [
    "HKEY_CURRENT_USER\\Software\\Team\\Game",
    `    ${R.playerPrefsHash("BOSS_1")}    REG_DWORD    0x1`,
    `    ${R.playerPrefsHash("BOSS_2")}    REG_DWORD    0x0`,
    `    ${R.playerPrefsHash("ENDING_GOOD")}    REG_DWORD    0x39`,
    `    BOSS_1_h123    REG_DWORD    0x1`,
    `    ${R.playerPrefsHash("Achievements")}    REG_BINARY    ${Buffer.from(JSON.stringify({ unlocked: ["ENDING_GOOD", "MET_SAYORI"] }) + "\0").toString("hex").toUpperCase()}`,
  ].join("\r\n");
  assert.deepEqual(got(R.scanPlayerPrefs(reg, API, "HKCU\\Software\\Team\\Game")), ["BOSS_1", "ENDING_GOOD", "MET_SAYORI"]);
});

fs.rmSync(dir, { recursive: true, force: true });
console.log(`${passed} testes OK`);
