// Medusa — capas da biblioteca: ícone nunca vira capa e toda imagem aparece inteira. Nenhum jogo é
// tratado à parte. node scripts/medusa/test-capas.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-capas-"));
await esbuild.build({
  stdin: { contents: `export * from "./src/main/services/art/cover-rules"; export * from "./src/renderer/src/pages/library/cover-shape";`, resolveDir: root, loader: "ts" },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const { dropIconCovers, mergeArt, isIconImage, coverShape } = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
await fs.rm(dir, { recursive: true, force: true });
const test = (name, fn) => { fn(); console.log("ok - " + name); };

const icon = "local:C:/dados/assets/abc.png";
const steam = { portrait: "https://s/library_600x900_2x.jpg", wide: "https://s/header.jpg", hero: "https://s/hero.jpg", logo: "https://s/logo.png", icon: "https://s/community_assets/images/apps/1/x.jpg" };
const old = { coverImageUrl: icon, libraryImageUrl: icon, iconUrl: icon, libraryHeroImageUrl: "", logoImageUrl: "" };

test("registro antigo com o ícone no lugar da capa é corrigido", () => {
  assert.deepEqual(dropIconCovers(old), { ...old, coverImageUrl: null, libraryImageUrl: "" });
  assert.equal(dropIconCovers({ coverImageUrl: icon, iconUrl: null }, icon).coverImageUrl, null);
  assert.ok(isIconImage("data:image/png;base64,AA") && isIconImage("C:/jogo/a.ico") && isIconImage(steam.icon));
});
test("capa de verdade não é mexida", () => {
  const good = { coverImageUrl: steam.portrait, libraryImageUrl: steam.wide, iconUrl: icon };
  assert.equal(dropIconCovers(good), good);
});
test("jogo já identificado recebe a capa que faltava e mantém o próprio ícone", () => {
  const merged = mergeArt(old, steam);
  assert.equal(merged.coverImageUrl, steam.portrait);
  assert.equal(merged.libraryImageUrl, steam.wide);
  assert.equal(merged.iconUrl, icon);
});
test("sem capa vertical, fica a imagem larga e nunca o ícone", () => {
  for (const replace of [true, false]) {
    const merged = mergeArt(old, { ...steam, portrait: null }, { replace });
    assert.equal(merged.coverImageUrl, null);
    assert.equal(merged.libraryImageUrl, steam.wide);
  }
});
test("jogo trocado não herda a capa do anterior; o que falta só completa", () => {
  const own = { ...old, coverImageUrl: "https://s/outro.jpg", libraryImageUrl: "https://s/outra.jpg" };
  assert.equal(mergeArt(own, { ...steam, portrait: null }, { replace: true }).coverImageUrl, null);
  assert.equal(mergeArt(own, steam).coverImageUrl, "https://s/outro.jpg");
});
test("cada formato de imagem é mostrado inteiro", () => {
  assert.equal(coverShape(600, 900), "fill");
  assert.equal(coverShape(300, 450), "fill");
  assert.equal(coverShape(640, 800), "fit");
  assert.equal(coverShape(400, 900), "fit");
  assert.equal(coverShape(460, 215), "wide");
  assert.equal(coverShape(616, 353), "wide");
  assert.equal(coverShape(1000, 1000), "wide");
  assert.equal(coverShape(32, 32), "icon");
  assert.equal(coverShape(256, 256), "icon");
});
