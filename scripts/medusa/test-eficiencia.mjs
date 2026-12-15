// Medusa — testes das mudanças de memória e de encerramento. node scripts/medusa/test-eficiencia.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const require = createRequire(path.join(root, "package.json"));
const { createCatalogue, decodeSource, sourceStore } = require(path.join(root, "libre", "catalogue.cjs"));

let passed = 0;
const test = async (name, fn) => {
  await fn();
  passed++;
  console.log(`ok - ${name}`);
};

const trackers = "&tr=udp%3A%2F%2Fa.example%3A1337&tr=udp%3A%2F%2Fb.example%3A1337";
const hash = (n) => String(n).padStart(40, "0");
const source = {
  name: "Fonte",
  downloads: [
    { title: "Jogo Um – v1.0", uris: [`magnet:?xt=urn:btih:${hash(1)}&dn=Um${trackers}`], uploadDate: "2026-01-01T00:00:00Z" },
    { title: "Jogo Dois – v1.0", uris: [`magnet:?xt=urn:btih:${hash(2)}&dn=A%C3%A7%C3%A3o ação${trackers}`, "https://site.example/x?a=1&tr=2"] },
    { title: "Jogo Três", uris: [`magnet:?xt=urn:btih:${hash(3)}`] },
  ],
};

await test("os links dos downloads saem iguais aos da fonte", () => {
  const catalogue = createCatalogue([decodeSource(source, "file:///fonte.json")]);
  const uris = catalogue.ids().flatMap((id) => catalogue.repacks(id)).flatMap((row) => row.uris);
  assert.deepEqual(uris.sort(), source.downloads.flatMap((row) => row.uris).sort());
});

await test("a lista de trackers repetida fica uma vez só na memória", () => {
  const catalogue = createCatalogue([decodeSource(source, "file:///fonte.json")]);
  const tails = catalogue.ids().flatMap((id) => catalogue.rows(id)).flatMap((row) => row.uris).filter(Array.isArray).map((uri) => uri[1]);
  assert.equal(tails.length, 2);
  assert.equal(tails[0], trackers);
  assert.equal(tails[1], trackers);
});

await test("a assinatura das fontes muda só quando um arquivo é regravado", async () => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-fontes-"));
  try {
    const store = sourceStore(dir);
    const meta = await store.importRaw("file:///fonte.json", source);
    const first = await store.fileSignature([meta.id]);
    assert.equal(await store.fileSignature([meta.id]), first);
    await store.importRaw("file:///fonte.json", { ...source, downloads: source.downloads.slice(0, 2) });
    assert.notEqual(await store.fileSignature([meta.id]), first);
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
});

await test("fechar espera o save em andamento, mesmo quando ele falha", async () => {
  const esbuild = require("esbuild");
  const out = await esbuild.build({ entryPoints: [path.join(root, "src", "main", "services", "save-work.ts")], bundle: true, write: false, format: "esm", platform: "node", tsconfigRaw: "{}" });
  const { trackSaveWork, waitForSaveWork } = await import("data:text/javascript," + encodeURIComponent(out.outputFiles[0].text));
  const order = [];
  const later = (ms, name, fail) => new Promise((resolve, reject) => setTimeout(() => { order.push(name); if (fail) reject(Error(name)); else resolve(name); }, ms));
  trackSaveWork(later(40, "aplicar")).then(() => trackSaveWork(later(40, "enviar")));
  trackSaveWork(later(10, "falhou", true)).catch(() => undefined);
  await waitForSaveWork();
  assert.deepEqual(order, ["falhou", "aplicar", "enviar"]);
});

await test("troca de versão leva todos os padrões de save do jogo", async () => {
  const { newVersionSaves } = require(path.join(root, "libre", "game-versions.cjs"));
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-versoes-"));
  try {
    const config = path.join(dir, "config");
    await fs.mkdir(config);
    await fs.writeFile(path.join(config, "config.yaml"), JSON.stringify({ customGames: [] }));
    await fs.writeFile(path.join(config, "manifest.yaml"), "{}");
    // "ludusavi" de teste: o próprio Node não entende os argumentos e falha; antes disso a configuração já foi escrita.
    let written = null;
    const saves = newVersionSaves({
      ludusavi: path.join(dir, "nao-existe"), config, storage: path.join(dir, "cofres"), customFiles: ["E:\\Jogo\\Save*.rvdata2", "E:\\Jogo\\System.rvdata2"],
      parseYaml: (text) => { written = null; return JSON.parse(text); },
    });
    const { writeFile } = fs;
    const promises = require("node:fs/promises");
    const original = promises.writeFile;
    promises.writeFile = async (file, data, ...rest) => { if (String(file).endsWith("config.yaml")) written = JSON.parse(data); return writeFile(file, data, ...rest); };
    try { await assert.rejects(saves.store("principal", "Jogo")); } finally { promises.writeFile = original; }
    assert.deepEqual(written.customGames, [{ name: "Jogo", files: ["E:/Jogo/Save*.rvdata2", "E:/Jogo/System.rvdata2"], registry: [] }]);
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
});

console.log(`${passed} testes OK`);
