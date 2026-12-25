// Medusa — testes do registro de conquistas. node scripts/medusa/test-conquistas.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-conquistas-"));
const outfile = path.join(dir, "lista.mjs");
await esbuild.build({
  stdin: {
    contents: 'export * from "./unlocked-list"; export * from "./achievement-code";',
    resolveDir: path.join(root, "src", "main", "services", "achievements"), loader: "ts",
  },
  tsconfig: path.join(root, "tsconfig.node.json"), bundle: true, format: "esm", platform: "node", outfile, logLevel: "error",
});
const { ReadFiles, citesAchievements, explainUntracked, mergeUnlocked, normalizeUnlocked, readAchievementCode, uniteFromDrive } = await import(pathToFileURL(outfile).href);
await fs.rm(dir, { recursive: true, force: true });

let passed = 0;
const test = (name, fn) => { fn(); passed++; console.log(`ok - ${name}`); };
const T = Date.UTC(2026, 0, 1);

{
  const game = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-programa-"));
  const names = Array.from({ length: 12 }, (_, at) => `ACH_KILL_${at + 1}`);
  const look = async (files) => {
    await fs.rm(game, { recursive: true, force: true });
    for (const [name, data] of Object.entries(files)) {
      await fs.mkdir(path.dirname(path.join(game, name)), { recursive: true });
      await fs.writeFile(path.join(game, name), data);
    }
    return readAchievementCode(path.join(game, "jogo.exe"), names);
  };
  const info = (patch) => ({ gog: { gameId: "1", name: null }, galaxySdk: false, steamApi: true, emulators: [], ...patch });
  const list = names.join("\0") + "\0";
  const noise = Buffer.alloc(9 * 1024 * 1024, 0x90);

  // Os nomes caem bem na emenda entre dois pedaços lidos.
  const steam = await look({ "jogo.exe": Buffer.concat([noise.subarray(0, 2 * 1024 * 1024 - 40), Buffer.from(list), noise, Buffer.from("SteamUserStats\0")]), "steam_api.dll": "SteamUserStats" });
  const wide = await look({ "jogo.exe": "nada", "Jogo_Data/Managed/Assembly-CSharp.dll": Buffer.from(list, "utf16le") });
  const none = await look({ "jogo.exe": "nada", "steam_api.dll": `SteamUserStats ${list}` });
  const partial = await look({ "jogo.exe": "ACH_KILL_10\0MY_ACH_KILL_2\0" });
  test("o programa é lido inteiro, e só ele conta: nem a DLL da Steam, nem pedaço de nome", () => {
    assert.deepEqual([steam.cited, steam.callsSteam, citesAchievements(steam)], [12, true, true]);
    assert.deepEqual([wide.cited, wide.callsSteam], [12, false]);
    assert.deepEqual([none.cited, none.callsSteam, citesAchievements(none)], [0, false, false]);
    assert.equal(partial.cited, 1);
  });
  test("a explicação vem do que há no jogo, e não da loja", () => {
    const why = (patch, code, saves) => explainUntracked({ info: info(patch), code, saves, copiesSteam: false });
    assert.match(why({}, steam, 2).title, /só entrega as conquistas à Steam/);
    assert.match(why({}, steam, 2).detail, /12 das 12.*Nos 2 arquivos de save/);
    assert.match(why({ galaxySdk: true }, none).title, /conta GOG/);
    assert.match(why({}, none).title, /parece não ter/);
    // Sem uma causa vista, não se afirma nada: segue conferindo.
    for (const code of [wide, partial, { ...none, isComplete: false }, null]) assert.equal(why({}, code).status, "waiting");
    assert.match(why({ gog: null }, null).title, /ficam na Steam/);
  });
  await fs.rm(game, { recursive: true, force: true });
}

test("cada conquista guarda a origem da primeira prova", () => {
  const current = normalizeUnlocked([{ name: "A", unlockTime: T, origin: "goldberg" }], []);
  const { added } = mergeUnlocked(current, normalizeUnlocked([
    { name: "a", unlockTime: T + 5, origin: "steam-importado" },
    { name: "B", unlockTime: T, origin: "steam-importado" },
  ], []));
  assert.deepEqual(added, ["B"]);
  assert.deepEqual([...current.values()].map((item) => item.origin), ["goldberg", "steam-importado"]);
});

test("conquista antiga sem origem recebe a da prova lida, sem virar nova", () => {
  const current = normalizeUnlocked([{ name: "A", unlockTime: T }], []);
  const result = mergeUnlocked(current, normalizeUnlocked([{ name: "A", unlockTime: T + 9, origin: "medusa-local" }], []));
  assert.deepEqual(result, { added: [], changed: true });
  assert.deepEqual(current.get("A"), { name: "A", unlockTime: T, origin: "medusa-local" });
  assert.equal(mergeUnlocked(current, normalizeUnlocked([{ name: "A", unlockTime: T + 9, origin: "goldberg" }], [])).changed, false);
});

test("origem desconhecida é descartada", () => {
  assert.equal("origin" in normalizeUnlocked([{ name: "A", unlockTime: T, origin: "inventada" }], []).get("A"), false);
});

test("resetar conquistas não é desfeito pelo Drive, e as novas continuam chegando", () => {
  const remote = [{ name: "Velha", unlockTime: T }, { name: "Nova", unlockTime: T + 20, origin: "goldberg" }];
  assert.deepEqual(uniteFromDrive([], remote, T + 10), [{ name: "Nova", unlockTime: T + 20, origin: "goldberg" }]);
  assert.equal(uniteFromDrive([], [remote[0]], T + 10), null);
  assert.equal(uniteFromDrive([], remote)?.length, 2);
});

test("a união com o Drive fica com a data mais antiga e mantém a origem", () => {
  assert.deepEqual(uniteFromDrive([{ name: "A", unlockTime: T + 5, origin: "goldberg" }], [{ name: "A", unlockTime: T }]),
    [{ name: "A", unlockTime: T, origin: "goldberg" }]);
});

test("arquivo lido pela metade é relido sem a data mudar, e depois para", () => {
  const files = new ReadFiles();
  assert.equal(files.needsRead("x", 1), true);
  files.done("x", 1, false);
  assert.equal(files.needsRead("x", 1), true);
  files.done("x", 1, true);
  assert.equal(files.needsRead("x", 1), false);
  assert.equal(files.needsRead("x", 2), true);
  let reads = 0;
  while (files.needsRead("vazio", 1) && reads < 50) { files.done("vazio", 1, false); reads++; }
  assert.equal(reads, 6);
});

console.log(`${passed} testes OK`);
