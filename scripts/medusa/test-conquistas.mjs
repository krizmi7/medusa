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
  entryPoints: [path.join(root, "src", "main", "services", "achievements", "unlocked-list.ts")],
  bundle: true, format: "esm", platform: "node", outfile, logLevel: "error",
});
const { ReadFiles, mergeUnlocked, normalizeUnlocked, uniteFromDrive } = await import(pathToFileURL(outfile).href);
await fs.rm(dir, { recursive: true, force: true });

let passed = 0;
const test = (name, fn) => { fn(); passed++; console.log(`ok - ${name}`); };
const T = Date.UTC(2026, 0, 1);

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
