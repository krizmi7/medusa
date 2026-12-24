// Medusa — testes dos jogos repetidos na biblioteca. node scripts/medusa/test-duplicados.mjs
// Usa o código de verdade (sincronização e junção) com um banco em memória e um Drive de mentira.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const services = path.join(root, "src", "main", "services");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-duplicados-"));

// Só o que toca no computador ou na rede é trocado; as regras vêm dos arquivos reais.
const stubs = {
  "electron": `export const app = { getPath: () => globalThis.T.dir };`,
  "@main/level": `const s = (n) => ({ get: async (k) => { const v = globalThis.T.pc[n].get(k); return v === undefined ? undefined : structuredClone(v); },
      put: async (k, v) => void globalThis.T.pc[n].set(k, structuredClone(v)),
      values: () => ({ all: async () => structuredClone([...globalThis.T.pc[n].values()]) }),
      iterator: () => ({ all: async () => structuredClone([...globalThis.T.pc[n]]) }) });
    export const db = s("db"), gamesSublevel = s("games"), gameAchievementsSublevel = s("ach"), gamesShopAssetsSublevel = s("assets"),
      downloadsSublevel = s("downloads"), downloadSourcesSublevel = s("sources");
    export const levelKeys = { game: (a, b) => a + ":" + b, collections: "collections" };`,
  "./connectivity": `export const isOnline = async () => true;`,
  "./logger": `export const logger = { info() {}, warn(...a) { globalThis.T.warnings.push(a.map(String).join(" ")); }, error() {} };`,
  "./memory": `export const releaseMemorySoon = () => {};`,
  "./window-manager": `export const WindowManager = { sendToAppWindows() {} };`,
  "./drive-folder": `export const DRIVE_ROOT = "drive";`,
  "./process-watcher": `export const gamesPlaytime = { has: (k) => globalThis.T.running.has(k) };`,
  "./save-locations": `export const adoptUserFolder = async () => {};`,
  "./libre-runtime": `export const processPendingSaves = async () => {}; export const driveRun = (a) => globalThis.T.drive(a), preferences = async () => ({ drive: true }), activeSources = async () => [],
      enrichCustomGames = async () => {}, notifyCatalogueUpdated = () => {}, withArt = async () => [],
      store = { catalogue: async () => ({ item: () => null }), fileSignature: async () => "", exportRaw: async () => null, importRaw: async () => ({}) };`,
};
await esbuild.build({
  stdin: {
    contents: `export * from "./same-game"; export * from "./library-duplicates"; export { syncAccount } from "./libre-account";`,
    resolveDir: services, loader: "ts",
  },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
  plugins: [{ name: "stubs", setup(build) {
    build.onResolve({ filter: /.*/ }, (args) => (args.path in stubs ? { path: args.path, namespace: "stub" } : undefined));
    build.onLoad({ filter: /.*/, namespace: "stub" }, (args) => ({ contents: stubs[args.path], loader: "js" }));
  } }],
});

const files = new Map();
const uploads = [];
globalThis.T = {
  dir, running: new Set(), warnings: [], pc: null,
  async drive([command, from, to]) {
    if (command === "lsjson") return JSON.stringify([...files].map(([Name, data]) => ({ Name, Hashes: { md5: createHash("md5").update(data).digest("hex") } })));
    if (from.startsWith("drive/")) await fs.writeFile(to, files.get(from.slice(6)));
    else { files.set(to.slice(6), await fs.readFile(from)); uploads.push(to.slice(6)); }
    return "";
  },
};
const newPc = (...games) => ({
  db: new Map(), ach: new Map(), assets: new Map(), downloads: new Map(), sources: new Map(),
  games: new Map(games.map((game) => [game.shop + ":" + game.objectId, game])),
});
const { isDuplicate, isSameFromDrive, duplicateGroups, uniteLibraryDuplicates, currentGameRef, syncAccount } =
  await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);

// "Existe neste PC" precisa ser de verdade: cria os executáveis numa pasta temporária.
const exe = async (...parts) => {
  const file = path.join(dir, ...parts);
  await fs.mkdir(path.dirname(file), { recursive: true });
  await fs.writeFile(file, "");
  return file;
};
const HOUR = 3_600_000;
const game = (shop, objectId, title, executablePath, extra = {}) => ({
  shop, objectId, title, executablePath, isDeleted: false, playTimeInMilliseconds: 0, lastTimePlayed: null,
  addedToLibraryAt: "2026-12-10T00:00:00.000Z", ...extra,
});
const unlocked = (...names) => ({ achievements: [], unlockedAchievements: names.map((name, i) => ({ name, unlockTime: 1000 + i, origin: "medusa-local" })) });
const visible = (pc) => [...pc.games.values()].filter((item) => !item.isDeleted);

let passed = 0;
const test = async (name, fn) => {
  files.clear(); uploads.length = 0; T.running.clear(); T.warnings.length = 0;
  await fn();
  assert.deepEqual(T.warnings, []);
  passed++; console.log(`ok - ${name}`);
};

const bs = await exe("Black Souls PT-BR", "Game.exe");
const cup = await exe("Cuphead", "Cuphead.exe");
/** A biblioteca real em que o defeito apareceu. */
const realLibrary = () => {
  const pc = newPc(
    game("custom", "a579", "Cuphead", cup, { libreSteamAppId: "268910", playTimeInMilliseconds: 0.3 * HOUR, lastTimePlayed: "2026-12-15T00:21:35.272Z" }),
    game("custom", "e0c2", "Black souls", bs, { libreSteamAppId: "3755860", playTimeInMilliseconds: 11.12 * HOUR, lastTimePlayed: "2026-12-15T13:54:04.694Z" }),
    game("custom", "f684", "Black Souls", bs, { libreSteamAppId: "3755860" }),
    game("steam", "268910", "Cuphead", cup, { favorite: true, playTimeInMilliseconds: 0.41 * HOUR, lastTimePlayed: "2026-12-07T17:36:51.366Z" }),
    game("steam", "1174180", "Red Dead Redemption 2", null),
  );
  pc.ach.set("custom:a579", unlocked("A", "B"));
  pc.ach.set("steam:268910", unlocked("B", "C"));
  pc.ach.set("custom:e0c2", unlocked("X"));
  return pc;
};

await test("a biblioteca com jogos repetidos fica com um de cada, sem perder tempo nem conquistas", async () => {
  const pc = (T.pc = realLibrary());
  assert.equal(await uniteLibraryDuplicates(), 2);
  assert.deepEqual(visible(pc).map((item) => item.shop + ":" + item.objectId).sort(), ["custom:e0c2", "steam:1174180", "steam:268910"]);
  const cuphead = pc.games.get("steam:268910");
  assert.equal(cuphead.playTimeInMilliseconds, 0.41 * HOUR);
  assert.equal(new Date(cuphead.lastTimePlayed).toISOString(), "2026-12-15T00:21:35.272Z");
  assert.equal(cuphead.favorite, true);
  assert.equal(cuphead.executablePath, cup);
  assert.deepEqual(pc.ach.get("steam:268910").unlockedAchievements.map((item) => item.name).sort(), ["A", "B", "C"]);
  assert.equal(pc.games.get("custom:e0c2").playTimeInMilliseconds, 11.12 * HOUR);
  assert.equal(await uniteLibraryDuplicates(), 0);
  assert.deepEqual(await currentGameRef("custom", "f684"), { shop: "custom", objectId: "e0c2" });
});

await test("a biblioteca do Drive não duplica o jogo que já está neste PC com outro número", async () => {
  T.pc = newPc(game("custom", "e0c2", "Black souls", bs, { playTimeInMilliseconds: 11 * HOUR }), game("custom", "a579", "Cuphead", cup));
  T.pc.ach.set("custom:e0c2", unlocked("X"));
  await syncAccount();
  const pc = (T.pc = newPc(game("custom", "f684", "Black Souls", bs), game("steam", "268910", "Cuphead", cup)));
  const result = await syncAccount();
  assert.equal(result.addedGames, 0);
  assert.equal(visible(pc).length, 2);
  assert.equal(pc.games.get("custom:f684").playTimeInMilliseconds, 11 * HOUR);
  assert.deepEqual(pc.ach.get("custom:f684").unlockedAchievements.map((item) => item.name), ["X"]);
});

await test("dois PCs com números diferentes não ficam reenviando a biblioteca um ao outro", async () => {
  const one = newPc(game("custom", "1", "Black souls", bs, { playTimeInMilliseconds: HOUR }));
  const two = newPc(game("custom", "2", "Black Souls", bs));
  for (const pc of [one, two, one, two]) { T.pc = pc; await syncAccount(); }
  uploads.length = 0;
  for (const pc of [one, two, one, two]) { T.pc = pc; await syncAccount(); }
  assert.deepEqual(uploads, []);
  assert.equal(visible(one).length + visible(two).length, 2);
});

await test("jogo novo do Drive ainda entra, e o removido continua removido", async () => {
  T.pc = newPc(game("custom", "1", "Cuphead", cup), game("steam", "2527500", "MiSide", null));
  await syncAccount();
  const pc = (T.pc = newPc(game("custom", "1", "Cuphead", null, { isDeleted: true })));
  assert.equal((await syncAccount()).addedGames, 1);
  assert.deepEqual(visible(pc).map((item) => item.title), ["MiSide"]);
});

await test("a entrada que saiu passa para a que ficou o que ainda chegar do Drive", async () => {
  const pc = realLibrary();
  T.pc = newPc(game("custom", "f684", "Black Souls", bs, { playTimeInMilliseconds: 20 * HOUR }));
  await syncAccount();
  T.pc = pc;
  await uniteLibraryDuplicates();
  await syncAccount();
  assert.equal(pc.games.get("custom:e0c2").playTimeInMilliseconds, 20 * HOUR);
  assert.equal(pc.games.get("custom:f684").isDeleted, true);
});

await test("repetida removida à mão passa as horas e conquistas para a que ficou", async () => {
  // A biblioteca real em 21/12: a entrada com 11 h foi removida e ficou a de 0 h.
  const pc = (T.pc = newPc(
    game("custom", "e0c2", "Black souls", null, { isDeleted: true, libreSteamAppId: "3755860", playTimeInMilliseconds: 11.12 * HOUR, lastTimePlayed: "2026-12-15T13:54:04.694Z" }),
    game("custom", "f684", "Black Souls", bs, { libreSteamAppId: "3755860", lastTimePlayed: "2026-12-15T22:44:00.090Z" }),
    game("custom", "aaaa", "AnotherCrabsTreasure", null, { isDeleted: true, libreSteamAppId: "1887840", playTimeInMilliseconds: HOUR }),
  ));
  pc.ach.set("custom:e0c2", unlocked("X", "Y"));
  pc.ach.set("custom:f684", unlocked("X"));
  assert.equal(await uniteLibraryDuplicates(), 1);
  const kept = pc.games.get("custom:f684");
  assert.equal(kept.playTimeInMilliseconds, 11.12 * HOUR);
  assert.equal(new Date(kept.lastTimePlayed).toISOString(), "2026-12-15T22:44:00.090Z");
  assert.deepEqual(pc.ach.get("custom:f684").unlockedAchievements.map((item) => item.name).sort(), ["X", "Y"]);
  assert.deepEqual(visible(pc).map((item) => item.objectId), ["f684"]);
  assert.equal(pc.games.get("custom:aaaa").libreUnitedInto, undefined);
  assert.equal(await uniteLibraryDuplicates(), 0);
});

await test("jogo aberto e jogo com versões próprias não são mexidos", async () => {
  T.pc = realLibrary();
  T.running.add("custom:e0c2");
  T.pc.db.set("medusa.versions:custom:a579", { versions: [{}, {}] });
  assert.equal(await uniteLibraryDuplicates(), 0);
  assert.equal(visible(T.pc).length, 5);
});

await test("emulador, outra instalação e jogos diferentes não são confundidos", async () => {
  const emu = "E:\\Emuladores\\duckstation.exe";
  const a = game("custom", "1", "Silent Hill", emu), b = game("custom", "2", "Resident Evil", emu);
  assert.equal(isDuplicate(a, b), false);
  assert.equal(isDuplicate({ ...a, launchOptions: "disco1" }, { ...a, objectId: "3", launchOptions: "disco2" }), false);
  assert.equal(isDuplicate(a, { ...a, objectId: "3", executablePath: "e:/emuladores/DuckStation.exe" }), true);
  assert.equal(isDuplicate(game("steam", "1", "Jogo", emu), game("steam", "2", "Jogo", emu)), false);
  assert.equal(duplicateGroups([a, b]).length, 0);
  const local = game("custom", "1", "Cuphead", "C:\\Jogos\\Cuphead\\Cuphead.exe");
  const remote = game("custom", "2", "Cuphead", "E:\\Outro\\Cuphead\\Cuphead.exe");
  assert.equal(isSameFromDrive(local, remote, true), false);
  assert.equal(isSameFromDrive(local, remote, false), true);
  assert.equal(isSameFromDrive(game("custom", "1", "Game", "C:\\A\\Game.exe"), game("custom", "2", "Game", "D:\\B\\Game.exe"), false), false);
});

await fs.rm(dir, { recursive: true, force: true });
console.log(`${passed} testes OK`);
process.exit(0);
