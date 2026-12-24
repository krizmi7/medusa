// Medusa — jogo apagado do PC volta a oferecer o download, e volta a "Jogar" se os arquivos voltarem.
// node scripts/medusa/test-instalado.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-instalado-"));
await esbuild.build({ entryPoints: [path.join(root, "src/main/services/installed-state.ts")], bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error" });
const { installChange } = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
const test = async (name, fn) => { await fn(); console.log("ok - " + name); };

const here = path.join(dir, "jogo.exe");
const gone = path.join(dir, "apagado", "jogo.exe");
await fs.writeFile(here, "x");
const none = async () => [];
const game = (extra) => ({ shop: "steam", executablePath: null, ...extra });

await test("jogo no lugar: nada muda", async () => assert.equal(await installChange(game({ executablePath: here }), none), null));
await test("jogo apagado: volta a oferecer o download e anota onde estava", async () =>
  assert.deepEqual(await installChange(game({ executablePath: gone }), none), { executablePath: null, missingExecutablePath: gone, installedSizeInBytes: null }));
await test("arquivos de volta: o Jogar volta sozinho", async () => {
  assert.deepEqual(await installChange(game({ missingExecutablePath: here }), none), { executablePath: here, missingExecutablePath: null });
  assert.equal(await installChange(game({ missingExecutablePath: gone }), none), null);
});
await test("outra versão do jogo ainda instalada: passa para ela", async () =>
  assert.deepEqual(await installChange(game({ executablePath: gone }), async () => [gone, here]), { executablePath: here }));
await test("jogo adicionado pelo .exe não perde o caminho", async () => assert.equal(await installChange(game({ shop: "custom", executablePath: gone }), none), null));
await fs.rm(dir, { recursive: true, force: true });
