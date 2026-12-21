// Medusa — testes da identificação de jogos adicionados pelo .exe. node scripts/medusa/test-identificacao.mjs
// Instalações de mentira de vários motores numa pasta temporária e uma loja da Steam simulada com a
// mesma regra de escolha da loja de verdade (libre/steam-assets.cjs). Nenhum jogo é tratado à parte.
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const require = createRequire(path.join(root, "package.json"));
const esbuild = require("esbuild");
const { pickApp, pickApps, assetStore } = require(path.join(root, "libre", "steam-assets.cjs"));
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-identificacao-"));
await esbuild.build({
  stdin: { contents: `export * from "./game-clues"; export * from "./game-identification";`, resolveDir: path.join(root, "src", "main", "services"), loader: "ts" },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const { nameClues, cleanName, identify, needsIdentify, identifySignature } = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);

// Loja simulada: a busca devolve os jogos que têm alguma palavra do termo (como a da Steam), e a escolha
// é a regra real (pickApp).
const STORE = [
  [883710, "Resident Evil 2"], [952060, "Resident Evil 3"], [4261460, "Overflow"],
  [3755860, "BLACK SOULS"], [3855540, "BLACK SOULS II"], [367520, "Hollow Knight"], [2124490, "SILENT HILL 2"],
  [21690, "Resident Evil 5"], [1388880, "Doki Doki Literature Club Plus!"], [1900970, "The Red Hood"],
  [1887840, "Another Crab's Treasure"], [413150, "Stardew Valley"], [1145360, "Hades"], [1145350, "Hades II"],
  [620, "Portal 2"], [400, "Portal"], [2050650, "Resident Evil 4"], [254700, "Resident Evil 4 (2005)"],
  [3755220, "Dead 4 Now: Bio-Weapon Simulator"], [371400, "Downpour"], [999001, "Yume Nikki"], [999002, "Katawa Shoujo"], [1091500, "Cyberpunk 2077"],
].map(([id, name]) => ({ id, name }));
const words = (text) => text.toLowerCase().normalize("NFKD").replace(/[^\p{L}\p{N}]+/gu, " ").split(" ").filter((w) => w.length > 1);
// A busca é a da Medusa (libre/steam-assets.cjs, com os cortes de nome e o cache); só a internet é trocada.
const searches = [];
const storeFetch = async (url) => {
  const term = decodeURIComponent(String(url).split("term=")[1] ?? "");
  const asked = new Set(words(term));
  return { ok: true, json: async () => ({ items: STORE.filter((item) => words(item.name).some((w) => asked.has(w))) }) };
};
let store = null;
const search = async (term, strict) => {
  searches.push(term);
  return store.searchTitleAll(term, { strict });
};
const RELEASE = { 883710: 2019, 952060: 2020, 4261460: 2025, 2124490: 2024, 2050650: 2023, 254700: 2014, 371400: 2015, 3755220: 2025 };
const releaseOf = async (appid) => (RELEASE[appid] ? Date.UTC(RELEASE[appid], 9, 1) : null);

const file = async (relative, content = "") => {
  const full = path.join(dir, relative);
  await fs.mkdir(path.dirname(full), { recursive: true });
  await fs.writeFile(full, content);
  return full;
};
/** .exe de mentira com o recurso de versão (strings UTF-16 como o Windows grava). */
/** .exe com a data de compilação no cabeçalho PE. */
const exeFrom = (year) => {
  const data = Buffer.alloc(512);
  data.write("MZ", 0, "latin1");
  data.writeUInt32LE(0x80, 0x3c);
  data.write("PE\0\0", 0x80, "latin1");
  data.writeUInt32LE(Date.UTC(year, 5, 1) / 1000, 0x80 + 8);
  return data;
};
const exeWith = (strings) => Buffer.concat([Buffer.from("MZ" + "\0".repeat(200)),
  ...Object.entries(strings).flatMap(([k, v]) => [Buffer.from(k + "\0", "utf16le"), Buffer.alloc(2), Buffer.from(v + "\0", "utf16le")])]);

let passed = 0;
const test = async (name, fn) => {
  searches.length = 0;
  store = assetStore(path.join(dir, `cache-${passed}.json`), storeFetch);
  await fn();
  store.flushSync?.();
  passed++;
  console.log(`ok - ${name}`);
};
const run = async (title, exe, appIds = []) => identify({ title, executablePath: exe }, appIds, search, releaseOf);

await test("limpa versão, idioma, tradução e etiquetas de repack", () => {
  assert.equal(cleanName("Black Souls 2 Scholar of Nihilith Edition V 0.5.9 PT-BR"), "Black Souls 2 Scholar of Nihilith Edition");
  assert.equal(cleanName("Red Hood's Woods Tradução Ver 1.02"), "Red Hood's Woods");
  assert.equal(cleanName("Resident.Evil.5.v1.2.0.Incl.ALL.DLC"), "Resident Evil 5");
  assert.equal(cleanName("[FitGirl] Hollow Knight v1.5.78"), "Hollow Knight");
  assert.equal(cleanName("Cyberpunk 2077"), "Cyberpunk 2077");
});

await test("número arábico e romano valem o mesmo, mas números diferentes não", () => {
  const items = STORE;
  assert.equal(pickApp("Black souls 2", items), "3855540");
  assert.equal(pickApp("Black Souls", items), "3755860");
  assert.equal(pickApp("Hades 2", items), "1145350");
  assert.equal(pickApp("Portal", items), "400");
  assert.equal(pickApp("Portal 3", items), null);
  assert.equal(pickApp("Cyberpunk 2077", items), "1091500");
  // Só "bio" e "4" em comum não basta.
  assert.equal(pickApp("bio 4", items), null);
  // O ano entre parênteses na loja é opcional, mas o nome igual sem ano vem antes.
  assert.deepEqual(pickApps("Resident Evil 4", items, { strict: true }), ["2050650", "254700"]);
});

await test("RPG Maker VX Ace: pasta de tradução com versão, nome do Game.ini", async () => {
  const exe = await file("Black Souls 2 Scholar of Nihilith Edition V 0.5.9 PT-BR/Game.exe");
  await file("Black Souls 2 Scholar of Nihilith Edition V 0.5.9 PT-BR/Game.ini", "[Game]\r\nLibrary=System\\RGSS301.dll\r\nTitle=BLACK SOULS II\r\n");
  const result = await run("Black souls 2", exe);
  assert.equal(result.appid, "3855540");
  assert.equal(result.source, "Game.ini do RPG Maker");
});

await test("RPG Maker sem nome no Game.ini: vale o nome dado ao jogo", async () => {
  const exe = await file("BS/Game.exe");
  await file("BS/Game.ini", "[Game]\r\nTitle=\r\n");
  assert.equal((await run("Black souls 2", exe)).appid, "3855540");
});

await test("RPG Maker MV/MZ: System.json e package.json", async () => {
  const exe = await file("jogo mv/Game.exe");
  await file("jogo mv/www/data/System.json", JSON.stringify({ gameTitle: "Yume Nikki" }));
  assert.equal((await run("meu jogo", exe)).appid, "999001");
  const nw = await file("outro/nw.exe");
  await file("outro/package.json", JSON.stringify({ name: "rmmz-game", window: { title: "Stardew Valley" } }));
  assert.equal((await run("xyz", nw)).appid, "413150");
});

await test("Unity: app.info dentro da pasta _Data", async () => {
  const exe = await file("hk/hollow_knight.exe");
  await file("hk/hollow_knight_Data/app.info", "Team Cherry\nHollow Knight");
  const result = await run("hk", exe);
  assert.equal(result.appid, "367520");
  assert.equal(result.source, "app.info da Unity");
});

await test("Unreal: nome da pasta acima do projeto, com o .exe Shipping", async () => {
  const exe = await file("E/SteamLibrary/steamapps/common/SILENT HILL 2/SHProto/Binaries/Win64/SHProto-Win64-Shipping.exe");
  assert.equal((await run("SHProto", exe)).appid, "2124490");
});

await test("Ren'Py: config.name no options.rpy", async () => {
  const exe = await file("ks/Katawa Shoujo.exe");
  await file("ks/game/options.rpy", 'define config.name = _("Katawa Shoujo")\n');
  assert.equal((await run("ks", exe)).appid, "999002");
});

await test("GOG: nome do goggame-*.info", async () => {
  const exe = await file("gog/bin/game.exe");
  await file("gog/goggame-1207664663.info", JSON.stringify({ gameId: "1207664663", name: "Hades" }));
  assert.equal((await run("jogo", exe)).appid, "1145360");
});

await test("pasta de repack no estilo cena e .exe genérico", async () => {
  const exe = await file("Torrent jogos/Resident.Evil.5.v1.2.0.Incl.ALL.DLC/Launch.exe");
  const result = await run("Launch", exe);
  assert.equal(result.appid, "21690");
  assert.equal(result.source, "pasta do jogo");
});

await test("dados internos do .exe (ProductName)", async () => {
  const exe = await file("x/run.exe", exeWith({ CompanyName: "Team Cherry", ProductName: "Hollow Knight", FileDescription: "Unity Player" }));
  assert.equal((await run("abc", exe)).appid, "367520");
});

await test("AppID nos arquivos da pasta vale antes de qualquer nome", async () => {
  const result = await run("qualquer", null, [{ id: "620", source: "steam_appid.txt (pasta do jogo)" }]);
  assert.deepEqual([result.appid, result.source], ["620", "steam_appid.txt (pasta do jogo)"]);
  assert.equal(searches.length, 0);
});

await test("pista fraca não puxa jogo parecido (pasta e .exe só com nome igual)", async () => {
  const exe = await file("Torrent jogos/Red Hood's Woods Tradução Ver 1.02/Game.exe");
  await file("Torrent jogos/Red Hood's Woods Tradução Ver 1.02/Game.ini", "[Game]\r\nTitle=Red Hood's Woods\r\n");
  const result = await run("Red Hood's Woods", exe);
  assert.equal(result.status, "none");
  assert.equal(result.appid, null);
  assert.match(result.reason, /Red Hood's Woods/);
  assert.match(result.reason, /renomear/);
  // Nome do motor (RPG Maker) nunca é procurado como se fosse o jogo.
  const rgss = await file("rh/Game.exe", exeWith({ ProductName: "Ruby Game Scripting System", FileDescription: "RGSS3 Player" }));
  assert.ok(!nameClues({ title: "x", executablePath: rgss }).some((c) => /rgss|ruby game/i.test(c.term)));
});

await test("sem resposta da loja: não grava como não achado e tenta de novo", async () => {
  const exe = await file("off/Game.exe");
  const offline = assetStore(path.join(dir, "off.json"), async () => { throw Error("sem internet"); });
  const result = await identify({ title: "Hollow Knight", executablePath: exe }, [], (term, strict) => offline.searchTitleAll(term, { strict }));
  assert.equal(result.status, "offline");
  const game = { shop: "custom", objectId: "1", title: "Hollow Knight", executablePath: exe, isDeleted: false };
  assert.equal(needsIdentify({ ...game, libreIdentify: { status: "offline", at: Date.now(), sig: identifySignature(game) } }), true);
});

await test("procura de novo quando o nome ou o executável mudam, e não a cada abertura", () => {
  const game = { shop: "custom", objectId: "1", title: "A", executablePath: "C:\\a.exe", isDeleted: false };
  const tried = { status: "none", at: Date.now(), sig: identifySignature(game) };
  assert.equal(needsIdentify({ ...game, libreIdentify: tried }), false);
  assert.equal(needsIdentify({ ...game, title: "B", libreIdentify: tried }), true);
  assert.equal(needsIdentify({ ...game, libreIdentify: { ...tried, at: Date.now() - 2 * 86400000 } }), true);
  assert.equal(needsIdentify({ ...game, libreSteamAppId: "1", libreIdentify: { ...tried, status: "ok", source: "nome do jogo na biblioteca" } }), false);
  assert.equal(needsIdentify({ ...game, title: "B", libreSteamAppId: "1", libreIdentify: { ...tried, status: "ok", source: "nome do jogo na biblioteca" } }), true);
});

await test("clássico não vira o remake de mesmo nome (data do .exe)", async () => {
  const sh2 = await file("Torrent jogos/Silent Hill 2 - Enhanced Edition (PT-BR) + Dublagem - [PC]-By Emerson Teles/sh2pc.exe", exeFrom(2002));
  const result = await run("sh2pc", sh2);
  assert.equal(result.status, "none");
  assert.match(result.reason, /2124490 \(lançado em 2024, o \.exe é de 2002\)/);
  const re4 = await file("Torrent jogos/Resident Evil 4/Bin32/bio4.exe", exeFrom(2014));
  assert.equal((await run("bio4", re4)).appid, "254700");
  const down = await file("Torrent jogos/Silent Hill Downpour/downpour.exe", exeFrom(2012));
  assert.equal((await run("downpour", down)).status, "none");
});

await test("casos reais: nome curto do .exe, pasta do estúdio e nome cortado com data", async () => {
  // .exe "downpour" dentro de "Silent Hill Downpour": a pasta é mais completa, o .exe sozinho não é procurado.
  const down = await file("Torrent jogos/Silent Hill Downpour/downpour.exe");
  assert.equal((await run("downpour", down)).status, "none");
  // Pasta de cima com o nome do estúdio ("Overflow") não conta.
  const sd = await file("Torrent jogos/Overflow/SCHOOLDAYS HQ/SCHOOLDAYS HQ.exe", exeFrom(2012));
  assert.equal((await run("SCHOOLDAYS HQ", sd)).status, "none");
  // Pasta de cima com relação ("Buckshot Roulette" × "Buckshot Roulette_windows") conta.
  const { nameClues: clues } = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
  const br = await file("Torrent jogos/Buckshot Roulette/Buckshot Roulette_windows/Buckshot Roulette.exe");
  assert.ok(clues({ title: "x", executablePath: br }).some((c) => c.term === "Buckshot Roulette" && c.source === "pasta do jogo"));
  // Nome cortado no número da sequência, conferido pela data: remake (2019) aceito, clássico (2006) recusado.
  const re2 = await file("Torrent jogos/RESIDENT EVIL 2  BIOHAZARD RE2/re2.exe", exeFrom(2019));
  assert.equal((await run("re2", re2)).appid, "883710");
  const re3 = await file("Torrent jogos/Resident Evil 3 Clássico Definitivo/BIOHAZARD(R) 3 PC.exe", exeFrom(2006));
  assert.equal((await run("BIOHAZARD(R) 3 PC", re3)).status, "none");
  // Sem data (motor com .exe padrão) o nome cortado não é usado.
  const rpg = await file("Torrent jogos/Resident Evil 2 Fan Game/Game.exe");
  await file("Torrent jogos/Resident Evil 2 Fan Game/Game.ini", "[Game]\r\nTitle=\r\n");
  assert.equal((await run("Game", rpg)).status, "none");
});

await test("nome digitado pela pessoa não é conferido pela data (é escolha dela)", async () => {
  const sh2 = await file("x2/sh2pc.exe", exeFrom(2002));
  assert.equal((await run("Silent Hill 2", sh2)).appid, "2124490");
});

await test("motor com .exe padrão (RPG Maker, Unity) não usa a data do .exe", async () => {
  const exe = await file("rpg/Game.exe", exeFrom(2011));
  await file("rpg/Game.ini", "[Game]\r\nTitle=\r\n");
  assert.equal((await run("Game", exe)).status, "none");
  const { exeBuildTime } = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
  assert.equal(exeBuildTime(exe), null);
  assert.equal(new Date(exeBuildTime(await file("solto/a.exe", exeFrom(2011)))).getUTCFullYear(), 2011);
});

await test("ordem das pistas: motor e loja antes da pasta e do .exe", async () => {
  const exe = await file("ordem/Jogo Qualquer v2/Game.exe");
  await file("ordem/Jogo Qualquer v2/Game.ini", "[Game]\r\nTitle=Nome Do Motor\r\n");
  const clues = nameClues({ title: "Nome Dado", executablePath: exe });
  assert.deepEqual(clues.slice(0, 3).map((c) => c.term), ["Nome Do Motor", "Nome Dado", "Jogo Qualquer"]);
  assert.equal(clues.find((c) => c.term === "Jogo Qualquer").strict, true);
});

void zlib;
await fs.rm(dir, { recursive: true, force: true });
console.log(`${passed} testes OK`);
