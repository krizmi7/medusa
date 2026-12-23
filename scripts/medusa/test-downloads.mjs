// Medusa — testes da lista de downloads terminados. node scripts/medusa/test-downloads.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-downloads-"));
await esbuild.build({
  entryPoints: [path.join(root, "src", "types", "download-contract.ts")],
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const { isDownloadListed } = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
const H = 3_600_000, now = Date.now();
const done = { status: "complete", extracting: false, timestamp: now - 3 * H, finishedAt: now - 2 * H };
const ready = { executablePath: "C:\\a.exe", lastTimePlayed: null };
const at = (hours) => new Date(now - hours * H);
const test = (name, download, game, expected) => {
  assert.equal(isDownloadListed(download, game, now), expected, name);
  console.log(`ok - ${name}`);
};

test("terminado agora e ainda não aberto: aparece", done, ready, true);
test("aberto depois do download: sai", done, { ...ready, lastTimePlayed: at(1) }, false);
test("jogado só antes ou durante o download (atualização): aparece", done, { ...ready, lastTimePlayed: at(2.5) }, true);
test("pronto há mais de um dia: sai", { ...done, finishedAt: now - 25 * H }, ready, false);
test("falta instalar, mesmo depois de dias: aparece", { ...done, finishedAt: now - 99 * H }, { executablePath: null, lastTimePlayed: null }, true);
test("tirado da lista à mão: sai", { ...done, dismissed: true }, { executablePath: null, lastTimePlayed: null }, false);
test("semeando: aparece", { ...done, status: "seeding" }, { ...ready, lastTimePlayed: at(1) }, true);
test("extraindo: aparece", { ...done, extracting: true }, { ...ready, lastTimePlayed: at(1) }, true);
test("baixando de novo: aparece", { ...done, status: "active", finishedAt: undefined }, { ...ready, lastTimePlayed: at(1) }, true);
test("download antigo, sem a hora do fim: usa a do começo", { ...done, finishedAt: undefined }, { ...ready, lastTimePlayed: at(1) }, false);
await fs.rm(dir, { recursive: true, force: true });
