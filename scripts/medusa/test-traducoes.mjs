// Medusa — traduções do Central de Traduções: leitura das postagens, qual serve para qual jogo, conteúdo do
// instalador e troca de arquivos com volta. Nenhum jogo é tratado à parte. node scripts/medusa/test-traducoes.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-traducoes-"));
await esbuild.build({
  stdin: {
    contents: ["site", "matching", "package", "game-files", "game-facts", "compat", "phrases", "skeleton", "inno", "already", "nsis-script", "nsis-stream", "nsis-run", "vpatch", "variants", "adapt", "gamemaker", "gamemaker-file", "png"].map((name) => `export * from "./${name}";`).join("\n"),
    resolveDir: path.join(root, "src/main/services/translations"),
    loader: "ts",
  },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
});
const T = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
const test = async (name, fn) => { await fn(); console.log("ok - " + name); };

const HF = "https://huggingface.co/CentralDeTraducoes/TraducoesPC/resolve/main/";
const post = (title, { supported = "1.00", date = "14/12/2012", href = `${HF}TRADU%C3%87%C3%95ES%20TG/A/Jogo%20%5BCentralDeTraducoes.net.br%5D.rar?download=true`, extra = "" } = {}) => ({
  id: { $t: "tag:blogger.com,1999:post-" + title },
  title: { $t: title },
  updated: { $t: "2026-01-02T03:04:05.000-03:00" },
  link: [{ rel: "self", href: "x" }, { rel: "alternate", href: "https://www.centraldetraducoes.net.br/2012/12/jogo.html" }],
  content: { $t: `<ul><li><b>Plataforma:</b> PC</li><li><b>Versão:</b> 1.2</li><li><b>Versão Suportada:</b> ${supported}</li><li><b>Idioma Suportado:</b> Inglês</li>${date ? `<li><b>Lançamento:</b> ${date}</li>` : ""}<li><b>Tamanho:</b> 82,4 MB</li></ul><div>Créditos Tribo Gamer:</div><div>Tradutor(es): Fulano &amp; Beltrano</div><div>Observações:</div><div>Testada na loja.</div><div>Senha para Descompactar: centraldetraducoes.net.br</div><a href="${href}">DOWNLOAD</a>${extra}` },
});
const read = (...args) => T.parseEntry(post(...args));
const game = (title, date, store = null, versions = []) => ({ title, releaseDate: date ? Date.parse(date) : null, store, versions });
const verdicts = (facts, list) => T.findTranslations(facts, list).map((item) => [item.translation.title, item.verdict]);

await test("postagem vira tradução com versão, créditos e arquivo", () => {
  const item = read("Tradução do Jogo d&#39;Ouro – PC [PT-BR]", { supported: "Steam (v1.3) e GOG (v1.4g)" });
  assert.equal(item.game, "Jogo d'Ouro");
  assert.deepEqual([item.version, item.supported, item.size, item.released], ["1.2", "Steam (v1.3) e GOG (v1.4g)", "82,4 MB", "2012-12-14"]);
  assert.equal(item.credits, "Tribo Gamer · Fulano & Beltrano");
  assert.deepEqual(item.notes, ["Testada na loja."]);
  assert.deepEqual([item.files[0].name, item.files[0].team], ["Jogo", "Tribo Gamer"]);
});
await test("consoles ficam de fora; dublagem, DLC e português de Portugal são reconhecidos", () => {
  assert.equal(read("Tradução do Jogo – PS2 [PT-BR]"), null);
  assert.equal(read("Dublagem do Jogo – PC [PT-BR]").kind, "dublagem");
  assert.equal(read("Tradução + Dublagem do Jogo – PC [PT-BR]").kind, "texto-dublagem");
  assert.equal(read("Tradução do Jogo – PC [PT-PT]").language, "pt-PT");
  assert.ok(read("Tradução do Jogo: Ilha (DLC) – PC [PT-BR]").addon);
});
await test("só o repositório oficial do site é baixado", () => {
  for (const href of ["https://huggingface.co/Outro/x/resolve/main/a.rar", "http://huggingface.co/CentralDeTraducoes/a.rar", "https://exemplo.com/CentralDeTraducoes/a.rar", `${HF}a.exe`]) {
    assert.equal(read("Tradução do Jogo – PC [PT-BR]", { href }).files.length, 0, href);
  }
});
await test("nomes iguais escritos de outro jeito casam; continuação e remasterização, não", () => {
  const list = ["Jogo II", "Jogo", "Jogo Remastered"].map((name) => read(`Tradução do ${name} – PC [PT-BR]`));
  assert.deepEqual(verdicts(game("JOGO™ 2", "2012-01-01"), list), [["Tradução do Jogo II – PC [PT-BR]", "boa"]]);
  assert.deepEqual(verdicts(game("Jogo", "2012-01-01"), list), [["Tradução do Jogo – PC [PT-BR]", "boa"]]);
  assert.deepEqual(verdicts(game("Outro Jogo", "2012-01-01"), list), []);
});
await test("jogo mais novo que a tradução (remake com o mesmo nome) não é indicado", () => {
  const list = [read("Tradução do Jogo – PC [PT-BR]", { supported: "Todas" })];
  assert.equal(verdicts(game("Jogo", "2023-01-27"), list)[0][1], "improvavel");
  assert.equal(verdicts(game("Jogo", "2008-10-20"), list)[0][1], "boa");
  assert.deepEqual(verdicts(game("Jogo: Gold Edition", "2023-01-27"), list), []);
});
await test("clássico que chegou à loja anos depois é o mesmo jogo; os requisitos separam do remake", () => {
  const list = [read("Tradução do Jogo – PC [PT-BR]", { supported: "1.00 e Steam", date: "22/07/2005" })];
  const at = (date, requirements, title = "Jogo") => T.findTranslations({ ...game(title, date), requirements }, list)[0]?.verdict;
  assert.equal(at("2008-01-04", "<strong>Memory:</strong> 256MB of RAM"), "boa");
  assert.equal(at("2025-10-14", "Memory: 256 MB"), "boa");
  assert.equal(at("2008-01-04", null), "boa");
  assert.equal(at("2023-01-19", "Memory: 8 GB RAM"), "improvavel");
  assert.equal(at("2023-01-19", null), "improvavel");
  assert.equal(at("2023-01-19", "Memory: 8 GB RAM", "Jogo – The Definitive Edition"), undefined);
});
await test("o mesmo jogo escrito ou vendido com outro nome", () => {
  const same = (site, store, date = "2012-12-01") => T.findTranslations(game(store, date), [read(`Tradução do ${site} – PC [PT-BR]`)])[0]?.verdict ?? null;
  for (const [site, store] of [["S.O.M.B.R.A.", "SOMBRA"], ["Bio Vale", "BioVale"], ["Vale V", "Vale 5"], ["Vale: A Torre", "Vale Classic: A Torre"], ["Vale 12 (A Experiência)", "A Experiência"], ["Vale", "Vale (2003 re-release)"], ["Vale", "Vale 光明重影"]]) assert.equal(same(site, store), "boa", `${site} = ${store}`);
  for (const [site, store] of [["Vale", "Vale: Full Clip Edition"], ["Vale", "Vale - Nightmare Edition"], ["Vale 3", "Vale™ 3 N7 Digital Deluxe Edition (2012)"], ["Vale: Peste", "Vale: Peste Gold Edition"], ["Vale", "Vale Enhanced"], ["Vale", "Vale I & II"], ["Vale II", "Vale I & II"], ["Vale - Steam Special Edition", "Vale"], ["Vale: HD Remaster", "Vale"]]) assert.equal(same(site, store), "talvez", `${site} ~ ${store}`);
  for (const [site, store] of [["Vale", "Vale: Peste Gold Edition"], ["Vale", "Vale 2 Gold Edition"], ["Vale", "Vale Remastered"], ["Vale Remastered", "Vale"], ["Vale", "Vale: Human Revolution - Director's Cut"], ["Vale", "Vale 2"]]) assert.equal(same(site, store), null, `${site} x ${store}`);
  assert.equal(same("Vale", "Vale Enhanced", "2025-05-20"), null);
});
await test("dois jogos com o mesmo nome: vale o que o site identifica pelo ano ou por Remake", () => {
  const list = [
    read("Tradução do Corrida – PC [PT-BR]", { supported: "Todas", date: "10/09/2026" }),
    read("Tradução do Corrida (2012) – PC [PT-BR]", { supported: "Todas", date: "28/12/2012" }),
  ];
  assert.deepEqual(verdicts(game("Corrida", "2012-10-30"), list).map((item) => item[1]), ["boa", "improvavel"]);
  assert.equal(verdicts(game("Corrida", "2012-10-30"), list)[0][0], "Tradução do Corrida (2012) – PC [PT-BR]");
  const remake = [read("Dublagem do Mansão 2 Remake – PC [PT-BR]", { date: "25/01/2025" })];
  assert.equal(verdicts(game("Mansão 2", "2019-01-24"), remake)[0][1], "boa");
  assert.deepEqual(verdicts(game("Mansão 2", "1999-01-24"), remake), []);
});
await test("versão e loja da instalação são comparadas com as suportadas", () => {
  const judge = (supported, store, versions) => {
    const [item] = T.findTranslations(game("Jogo", "2012-01-01", store, versions), [read("Tradução do Jogo – PC [PT-BR]", { supported })]);
    return [item.verdict, ...item.reasons.slice(1)];
  };
  assert.deepEqual(judge("Steam (v1.3) e GOG (v1.4g)", "GOG", ["1.4"]), ["boa", "loja-certa", "versao-certa"]);
  assert.deepEqual(judge("1.00 até 1.20", null, ["1.10.0.0"]), ["boa", "versao-certa"]);
  assert.deepEqual(judge("1.00 até 1.20", null, ["1.30"]), ["talvez", "versao-diferente"]);
  assert.deepEqual(judge("1.10 ou Superior", null, ["2.5"]), ["boa", "versao-certa"]);
  assert.deepEqual(judge("GOG", "Steam", []), ["talvez", "loja-diferente"]);
  // Versão do motor (Unity, Unreal), e não a do jogo.
  assert.deepEqual(judge("1.00 até 1.20", null, ["5.6.3"]), ["boa", "versao-desconhecida"]);
  // 1.0.0.0 é o padrão dos compiladores: não prova versão nenhuma.
  assert.deepEqual(judge("1.05", null, ["1.0.0.0"]), ["boa", "versao-desconhecida"]);
  assert.deepEqual(judge("Todas", "Steam", ["9.9"]), ["boa"]);
});
await test("outra edição só é indicada quando foi feita para a versão exata do jogo", () => {
  const gold = (supported, store, versions) => T.findTranslations(game("Jogo", "2012-01-01", store, versions), [read("Tradução do Jogo: Gold Edition – PC [PT-BR]", { supported })])[0].verdict;
  assert.equal(gold("1.2.0 Steam", null, ["1.2"]), "boa");
  assert.equal(gold("1.2.0 Steam", "Steam", ["1.2"]), "boa");
  assert.equal(gold("1.2.0 Steam", "GOG", ["1.2"]), "talvez");
  assert.equal(gold("1.00 até 1.41", null, ["1.2"]), "talvez");
  assert.equal(gold("1.2.0 Steam", null, []), "talvez");
});
await test("opção de download só é marcada quando a versão do título serve", () => {
  const fits = (supported, title, store = null, sameGame = true) => T.fitsDownload(read("Tradução do Jogo – PC [PT-BR]", { supported }), { versions: T.versionsInName(title), store, sameGame });
  assert.equal(fits("1.001", "Jogo v1.001 [grupo]"), true);
  assert.equal(fits("1.001", "Jogo v1.08c"), false);
  assert.equal(fits("1.001", "Jogo (Build 1001)"), false);
  assert.equal(fits("1.00 até 1.20", "Jogo.v1.10-GRUPO"), true);
  assert.equal(fits("Steam (v1.3) e GOG (v1.4)", "Jogo v1.4", "GOG"), true);
  assert.equal(fits("1.4 Steam", "Jogo v1.4", "GOG"), false);
  assert.equal(fits("Steam", "Jogo v1.4"), false);
  assert.equal(fits("Todas", "Jogo"), true);
  assert.equal(fits("Todas", "Jogo", null, false), false);
});
await test("português oficial é lido em qualquer idioma da Steam", () => {
  assert.equal(T.officialPortuguese("English<strong>*</strong>, Portuguese - Brazil, French"), "br");
  assert.equal(T.officialPortuguese("Inglês<strong>*</strong>, Português (Brasil)<br><strong>*</strong>com áudio"), "br");
  assert.equal(T.officialPortuguese("English, Portuguese - Portugal"), "pt");
  assert.equal(T.officialPortuguese("English, Spanish - Spain"), "nao");
  assert.equal(T.officialPortuguese(""), "desconhecido");
});

const entries = (...names) => names.map((name) => { const [file, size = "1"] = name.split("="); return { path: file, size: Number(size), folder: false }; });
await test("instalador que só troca arquivos é aplicado direto; o resto fica com o instalador", () => {
  const parts = ["$PLUGINSDIR/modern.bmp", "$PLUGINSDIR/$_1_/a.dll", "bin/$R0", "bin/$R0", "bin/$R0=44544", "$TEMP/$_0_=44544", "bin/$_31_=35328", "$PROGRAM_FILES/GameVicio/x/Atualizador.exe", "Desinstalar a Tradução.exe", "$PROGRAMFILES/x/a.ico"];
  const plan = T.planInstaller(entries(...parts, "Data/en.pak", "Data/font.dat"));
  assert.ok(plan.simple);
  assert.deepEqual(plan.files.map((file) => file.path), ["Data/en.pak", "Data/font.dat"]);
  for (const extra of ["tr.exe", "a.xdelta", "$INSTDIR$_24_/en.pak", "data/EN.pak", "noname.2", "$R7", "$_20_=1551657", "$TEMP/x"]) {
    assert.ok(!T.planInstaller(entries(...parts, "Data/en.pak", extra)).simple, extra);
  }
  assert.ok(!T.planInstaller(entries(...parts)).simple);
  // Mesmo nome, outro conteúdo: não é a peça do modelo.
  assert.ok(!T.planInstaller(entries("Data/en.pak", "bin/$_31_=900")).simple);
});
await test("pacote com um instalador por loja usa o da loja do jogo", () => {
  const list = ["Steam", "GOG"].map((store) => ({ file: `/p/${store}/Instalador.exe`, kind: "nsis" }));
  assert.equal(T.pickInstaller(list, "GOG"), list[1]);
  assert.equal(T.pickInstaller(list, "Epic Games"), null);
  assert.equal(T.pickInstaller(list, null), null);
});

const newGame = async () => {
  const folder = await fs.mkdtemp(path.join(dir, "jogo-"));
  await fs.mkdir(path.join(folder, "bin"), { recursive: true });
  await fs.mkdir(path.join(folder, "Dados/textos"), { recursive: true });
  for (const [name, text] of [["bin/jogo.exe", "exe"], ["Dados/textos/en.txt", "hello"], ["Dados/som.dat", "som"]]) await fs.writeFile(path.join(folder, name), text);
  return folder;
};
const content = (folder, name) => fs.readFile(path.join(folder, name), "utf8").catch(() => null);
const everything = async (folder) => {
  const { files } = await T.takeSnapshot(folder);
  const all = {};
  for (const name of [...files.keys()].sort()) all[name] = [await content(folder, name), files.get(name).size];
  return all;
};
const origin = { id: "1", title: "Tradução", version: "1", updated: "", link: "", file: "" };
const pack = path.join(dir, "pacote");
await fs.mkdir(pack);
await fs.writeFile(path.join(pack, "en"), "olá");
await fs.writeFile(path.join(pack, "novo"), "fonte");
const files = [{ from: path.join(pack, "en"), to: "Dados/textos/en.txt" }, { from: path.join(pack, "novo"), to: "Dados/extra/fonte.ttf" }];

await test("a pasta certa do jogo é achada pelos arquivos", async () => {
  const folder = await newGame();
  const match = T.matchFolder(folder, path.join(folder, "bin/jogo.exe"), entries("textos/en.txt", "som.dat"));
  assert.deepEqual([match.folder, match.existing, match.total], [path.join(folder, "Dados"), 2, 2]);
});
await test("aplicar e desfazer deixa o jogo idêntico", async () => {
  const folder = await newGame();
  const before = await everything(folder);
  const record = await T.applyFiles(folder, files, origin);
  assert.equal(await content(folder, "Dados/textos/en.txt"), "olá");
  assert.equal(await content(folder, "Dados/extra/fonte.ttf"), "fonte");
  assert.ok(await T.isIntact(folder, record));
  assert.deepEqual(await T.undoTranslation(folder), { restored: 1, kept: 0 });
  assert.deepEqual(await everything(folder), before);
  assert.ok(!(await fs.readdir(folder)).includes(T.KEEP_FOLDER));
  assert.ok(!(await fs.readdir(path.join(folder, "Dados"))).includes("extra"));
});
await test("falha no meio volta tudo como estava", async () => {
  const folder = await newGame();
  const before = await everything(folder);
  await assert.rejects(T.applyFiles(folder, [...files, { from: path.join(pack, "falta"), to: "Dados/som.dat" }], origin));
  assert.deepEqual(await everything(folder), before);
  await assert.rejects(T.applyFiles(folder, [{ from: files[0].from, to: "../fora.txt" }], origin), /inválido/);
});
await test("arquivo que o jogo atualizou depois não é sobrescrito ao desfazer", async () => {
  const folder = await newGame();
  const record = await T.applyFiles(folder, files, origin);
  await fs.writeFile(path.join(folder, "Dados/textos/en.txt"), "hello v2");
  await fs.rm(path.join(folder, "Dados/extra/fonte.ttf"));
  assert.equal(await T.isIntact(folder, record), false);
  assert.deepEqual(await T.undoTranslation(folder), { restored: 0, kept: 1 });
  assert.equal(await content(folder, "Dados/textos/en.txt"), "hello v2");
});

const withInstaller = async (folder, change) => {
  const before = await T.takeSnapshot(folder);
  await T.backUp(folder, [...before.files.keys()]);
  await T.startInstaller(folder, origin, before, true);
  await change();
  return before;
};
const installer = (folder) => async () => {
  await fs.writeFile(path.join(folder, "Dados/textos/en.txt"), "traduzido");
  await fs.writeFile(path.join(folder, "Desinstalar.exe"), "x");
  await fs.rm(path.join(folder, "Dados/som.dat"));
};
await test("instalador original: só o que mudou fica guardado, e desfazer volta tudo", async () => {
  const folder = await newGame();
  const original = await everything(folder);
  const before = await withInstaller(folder, installer(folder));
  const record = await T.recordInstaller(folder, before, true, origin);
  assert.deepEqual(record.replaced.map((file) => file.path).sort(), ["Dados/som.dat", "Dados/textos/en.txt"]);
  assert.deepEqual(record.added.map((file) => file.path), ["Desinstalar.exe"]);
  assert.equal(await content(folder, `${T.KEEP_FOLDER}/originais/bin/jogo.exe`), null);
  await T.undoTranslation(folder);
  assert.deepEqual(await everything(folder), original);
});
await test("instalador que não mudou nada é reconhecido", async () => {
  const folder = await newGame();
  const before = await withInstaller(folder, async () => fs.utimes(path.join(folder, "bin/jogo.exe"), 1, 1));
  assert.equal(await T.recordInstaller(folder, before, true, origin), null);
});
await test("Medusa fechada com o instalador aberto: termina na próxima vez", async () => {
  const folder = await newGame();
  const original = await everything(folder);
  await withInstaller(folder, installer(folder));
  await T.recover(folder);
  assert.equal((await T.readApplied(folder)).added.length, 1);
  await T.undoTranslation(folder);
  assert.deepEqual(await everything(folder), original);
});
await test("PC desligado no meio da troca ou da cópia: o jogo volta ao original", async () => {
  const folder = await newGame();
  const original = await everything(folder);
  await T.backUp(folder, ["Dados/textos/en.txt"]);
  await T.recover(folder);
  assert.deepEqual(await fs.readdir(folder), ["Dados", "bin"]);
  await T.backUp(folder, ["Dados/textos/en.txt"]);
  await fs.writeFile(path.join(folder, T.KEEP_FOLDER, "pendente.json"), JSON.stringify({ mode: "automatico", existing: ["Dados/textos/en.txt"], added: ["novo.txt"] }));
  await fs.writeFile(path.join(folder, "Dados/textos/en.txt"), "meta");
  await fs.writeFile(path.join(folder, "novo.txt"), "x");
  await T.recover(folder);
  assert.deepEqual(await everything(folder), original);
});
await test("a pasta do jogo é a de cima quando o executável fica em bin, x64 ou Binaries", async () => {
  const base = await fs.mkdtemp(path.join(dir, "raiz-"));
  const at = async (...parts) => { const folder = path.join(base, ...parts); await fs.mkdir(folder, { recursive: true }); return folder; };
  assert.equal(T.climbToRoot(await at("A", "bin", "x64")), path.join(base, "A"));
  assert.equal(T.climbToRoot(await at("B")), path.join(base, "B"));
  await at("C", "Engine");
  assert.equal(T.climbToRoot(await at("C", "Projeto", "Binaries", "Win64")), path.join(base, "C"));
  // Pasta com vários jogos ou raiz do disco: nunca.
  assert.equal(T.climbToRoot(await at("Jogos", "bin")), path.join(base, "Jogos", "bin"));
  assert.equal(T.climbToRoot(await at("Jogos")), null);
  assert.equal(T.climbToRoot("/"), null);
});
await test("loja e versão saem da pasta do jogo", async () => {
  const folder = await newGame();
  const exe = path.join(folder, "bin/jogo.exe");
  assert.equal(T.detectStore(folder, exe), null);
  await fs.writeFile(path.join(folder, "steam_api64.dll"), "");
  assert.equal(T.detectStore(folder, exe), "Steam");
  await fs.writeFile(path.join(folder, "goggame-123.info"), "");
  assert.equal(T.detectStore(folder, exe), "GOG");
  const info = Buffer.alloc(200);
  info.set([0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0], 40);
  info.writeUInt32LE((1 << 16) | 2, 48);
  info.writeUInt32LE(3 << 16, 52);
  await fs.writeFile(exe, info);
  assert.deepEqual(T.executableVersions(exe), ["1.2.3"]);
  assert.deepEqual(T.versionsInName("Jogo v1.4.2 [grupo]"), ["1.4.2"]);
});
const gameMaker = ({ format = 16, id = 7, date = "2017-11-17", parts = [238, 1709, 336], text = "" } = {}) => {
  const chunk = (name, data) => { const head = Buffer.alloc(8); head.write(name, "latin1"); head.writeUInt32LE(data.length, 4); return Buffer.concat([head, data]); };
  const header = Buffer.alloc(120);
  header[1] = format;
  header.writeUInt32LE(id, 20);
  header.writeBigUInt64LE(BigInt(Date.parse(date) / 1000), 92);
  const count = (n) => { const data = Buffer.alloc(16); data.writeUInt32LE(n); return data; };
  return chunk("FORM", Buffer.concat([chunk("GEN8", header), chunk("SCPT", count(parts[0])), chunk("OBJT", count(parts[1])), chunk("ROOM", count(parts[2])), chunk("STRG", Buffer.from(`    ${text}`))]));
};
const program = ({ machine = 0x14c, date = "2012-05-01", debugType = 0, version = [1, 2, 0, 0] } = {}) => {
  const data = Buffer.alloc(1024);
  data.write("MZ", "latin1");
  data.writeUInt32LE(0x80, 0x3c);
  data.write("PE", 0x80, "latin1");
  data.writeUInt16LE(machine, 0x84);
  data.writeUInt16LE(1, 0x86);
  data.writeUInt32LE(Date.parse(date) / 1000, 0x88);
  data.writeUInt16LE(224, 0x94);
  data.writeUInt16LE(0x10b, 0x98);
  if (debugType) { data.writeUInt32LE(0x1000, 0x98 + 96 + 48); data.writeUInt32LE(28, 0x98 + 96 + 52); data.writeUInt32LE(debugType, 0x200 + 12); }
  const section = 0x98 + 224;
  data.writeUInt32LE(0x1000, section + 12);
  data.writeUInt32LE(0x200, section + 16);
  data.writeUInt32LE(0x200, section + 20);
  Buffer.from([0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]).copy(data, 0x300);
  data.writeUInt32LE(version[0] * 65536 + version[1], 0x308);
  data.writeUInt32LE(version[2] * 65536 + version[3], 0x30c);
  return data;
};
const compare = async (name, a, b) => {
  const folder = await fs.mkdtemp(path.join(dir, "par-"));
  const [original, translated] = [path.join(folder, "a", name), path.join(folder, "b", name)];
  for (const [file, data] of [[original, a], [translated, b]]) { await fs.mkdir(path.dirname(file)); await fs.writeFile(file, data); }
  return T.compareFiles(original, translated);
};
await test("GameMaker: dados de outra versão são reconhecidos, texto traduzido não atrapalha", async () => {
  assert.equal(await compare("data.win", gameMaker({ text: "hello" }), gameMaker({ text: "olá, tudo bem?" })), "mesma");
  assert.equal(await compare("data.win", gameMaker(), gameMaker({ format: 15 })), "outra");
  assert.equal(await compare("data.win", gameMaker(), gameMaker({ date: "2016-01-19", parts: [174, 1703, 335] })), "outra");
  assert.equal(await compare("data.win", gameMaker(), gameMaker({ id: 8 })), "outra");
  // Mesma compilação com um roteiro a mais, posto por quem traduziu.
  assert.equal(await compare("data.win", gameMaker(), gameMaker({ parts: [239, 1709, 336] })), null);
});
await test("Unity e programas: motor, arquitetura ou versão diferente é outra versão do jogo", async () => {
  const unity = (version) => Buffer.concat([Buffer.alloc(20), Buffer.from(`${version}\0dados`)]);
  assert.equal(await compare("resources.assets", unity("2019.4.12f1"), unity("2020.1.0f1")), "outra");
  assert.equal(await compare("resources.assets", unity("5.6.3p1"), unity("5.6.3p1")), null);
  assert.equal(await compare("jogo.exe", program(), program()), "mesma");
  assert.equal(await compare("jogo.exe", program(), program({ version: [1, 3, 0, 0] })), "outra");
  assert.equal(await compare("jogo.exe", program(), program({ machine: 0x8664 })), "outra");
  assert.equal(await compare("textos.dat", Buffer.from("a"), Buffer.from("b")), null);
});
// ===== Adaptar os textos a outra versão =====
const latin = (text) => Buffer.from(text, "latin1");
const adapt = (own, other) => { const result = T.adaptText(Buffer.isBuffer(own) ? own : latin(own), Buffer.isBuffer(other) ? other : latin(other)); return { ...result, text: result && T.decodeText(result.bytes).text }; };
await test("a frase nova do jogo fica em inglês, a antiga vem em português e o resto não muda", () => {
  const own = "[Menu]\r\n; note\r\nStart=Start the game\r\nQuit=Leave the game now\r\nCloud=Cloud saves\r\nIcon=ui\\new_icon.dds\r\nSize=14\r\n[Other]\r\nStart=Begin\r\n";
  const other = "[Other]\r\nStart=Começar\r\n[Menu]\r\nQuit=Sair do jogo agora\r\nStart=Iniciar o jogo\r\nIcon=ui\\old_icon.dds\r\nSize=12\r\nGone=Sumiu\r\n";
  const result = adapt(own, other);
  assert.equal(result.text, own.replace("Start the game", "Iniciar o jogo").replace("Leave the game now", "Sair do jogo agora").replace("Begin", "Começar"));
  assert.deepEqual([result.done, result.total, result.missing], [3, 4, 1]);
});
await test("XML, JSON, tabela e nome em cima da frase são adaptados pelo nome", () => {
  const cases = [
    [`<?xml version="1.0"?><t><s id="a"><text>Hello there</text></s><s id="n"><text>Brand new</text></s><s id="b"><text>Good bye</text></s></t>`, `<?xml version="1.0"?><t><s id="b"><text>Adeus</text></s><s id="a"><text>Olá</text></s></t>`],
    [`<t><Entry><ID>a1</ID><Text>Hello there</Text></Entry><Entry><ID>n1</ID><Text>Brand new</Text></Entry><Entry><ID>b1</ID><Text>Good bye</Text></Entry></t>`, `<t><Entry><ID>b1</ID><Text>Adeus</Text></Entry><Entry><ID>a1</ID><Text>Olá</Text></Entry></t>`, true],
    [`{"m":{"a":"Hello there","n":"Brand new","size":3,"b":"Good bye"}}`, `{"m":{"b":"Adeus","a":"Olá","size":2}}`],
    [`key,text\nmenu_a,Hello there\nmenu_n,Brand new\nmenu_b,Good bye\n`, `key,text\nmenu_b,Adeus\nmenu_a,Olá\nmenu_c,Sumiu\n`],
    [["a", "n", "b", "c", "d", "e"].map((id) => `IDS_${id}_X\n${{ a: "Hello there", n: "Brand new", b: "Good bye" }[id] ?? "Same text"}\n`).join(""), ["b", "a", "c", "d", "e"].map((id) => `IDS_${id}_X\n${{ a: "Olá", b: "Adeus" }[id] ?? "Same text"}\n`).join("")],
  ];
  for (const [own, other, isNumbered] of cases) {
    // Poucas frases com número no nome: não há como conferir a ordem, então fica o original.
    const expected = isNumbered ? own : own.replace("Hello there", "Olá").replace("Good bye", "Adeus");
    assert.equal(adapt(own, other).text, expected, own.slice(0, 40));
  }
});
await test("frase com outros códigos por dentro fica como o jogo tem", () => {
  const own = 'A="You got %d coins"\nB="Hello {name}"\nC="Press <b>A</b>"\nD=(Text="Yes",Value=3)\nE=(Text="No",Value=3)\n';
  const other = 'A="Você ganhou moedas"\nB="Olá {nome}"\nC="Aperte <b>A</b>"\nD=(Text="Sim",Value=3)\nE=(Text="Não",Value=9)\n';
  assert.equal(adapt(own, other).text, own.replace("Press <b>", "Aperte <b>").replace('"Yes"', '"Sim"'));
});
const WORDS = ["fire", "the", "mountain", "sword", "of", "ancient", "kings", "door", "is", "closed", "find", "another", "way", "tonight"];
const sentence = (seed, pick = 1) => Array.from({ length: 1 + ((seed * 7) % 13) }, (_, at) => WORDS[(seed * pick + at * 5) % WORDS.length]).join(" ");
await test("frases só com número: uma frase nova no meio desloca as outras, e isso é percebido", () => {
  const lines = (from, shift, pick) => Array.from({ length: 96 }, (_, at) => `line${at}=${sentence(at + (at >= from ? shift : 0), pick)}`).join("\n");
  const same = adapt(lines(96, 0, 1), lines(96, 0, 3));
  assert.equal(same.done, same.total);
  const shifted = adapt(lines(48, 1, 1), lines(96, 0, 3));
  assert.ok(shifted.done > 40 && shifted.done <= 48, String(shifted.done));
});
await test("acentos: cada codificação volta igual, e as que não combinam não são misturadas", () => {
  const own = "A=Start\nB=Leave now\nC=Options\n", other = "A=Início\nB=Sair já\nC=Opções\n";
  for (const encoding of ["utf8", "latin1"]) assert.equal(adapt(own, Buffer.from(other, encoding)).bytes.toString(encoding), other);
  const wide = (text) => Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(text, "utf16le")]);
  assert.ok(adapt(wide(own), wide(other)).bytes.equals(wide(other)));
  assert.equal(adapt(Buffer.from("A=Café\nB=Leave now\nC=Options\n"), latin(other)).done, 0);
  assert.equal(T.adaptText(Buffer.from([1, 0, 77, 0, 2, 0, 65, 0, 3, 0]), latin(other)), null);

  // O jogo em 8 bits com um "…" do Windows, e a tradução em UTF-16: o sinal continua sendo o mesmo.
  const long = Array.from({ length: 60 }, (_, at) => `D${"abcdefghij"[at % 10]}${"abcdefghij"[Math.floor(at / 10)]}=Leave now\n`).join("");
  const eightBits = Buffer.concat([latin(own + long), Buffer.from("E=Wait here"), Buffer.from([0x85]), Buffer.from("\n")]);
  const mixed = adapt(eightBits, wide(other)).bytes;
  assert.ok(mixed.equals(wide(`${other}${long}E=Wait here…\n`)));
  // Com muitas letras fora do inglês, é outro alfabeto, e elas sairiam trocadas.
  assert.equal(adapt(Buffer.from("A=\xcf\xf0\xe8\xe2\nB=\xcf\xee\xea\xe0 now\nC=\xce\xef\xf6\n", "latin1"), wide(other)).done, 0);
});
await test("planilha com erro no XML: o original ao lado da tradução não esconde a frase", () => {
  const row = (n, left, right) => `<Row>\n <Data>${left}</Data>\n <Data>${right}</Data>\n <Data>ID0${n}</Data>\n</Row>\n`;
  const all = Array.from({ length: 60 }, (_, at) => at + 100);
  const text = (n) => sentence(n) + ` now ${n}`;
  const own = `<Table>\n${all.map((n) => row(n, text(n), text(n))).join("")}</Table>`;
  // Uma marca quebrada no começo, como em traduções feitas à mão, e uma linha que só o jogo tem.
  const other = `<Table>\n<Data>Nome/Data>\n${all.filter((n) => n !== 130).map((n) => row(n, text(n), `então ${sentence(n, 3)}`)).join("")}</Table>`;
  const result = T.adaptText(Buffer.from(own), Buffer.from(other));
  const lines = result.bytes.toString().split("\n");
  assert.equal(lines.length, own.split("\n").length);
  const translated = all.filter((n) => own && result.bytes.toString().includes(row(n, text(n), `então ${sentence(n, 3)}`)));
  assert.ok(translated.length >= 56, String(translated.length));
  assert.ok(result.bytes.toString().includes(row(130, text(130), text(130))));
});
await test("pacote de outra versão: só textos são adaptados; com programa ou dados do jogo, nada", async () => {
  const at = path.join(dir, "adaptar"), jogo = path.join(at, "jogo"), novo = path.join(at, "novo");
  const ids = Array.from({ length: 40 }, (_, at) => `Item_${String.fromCharCode(97 + (at % 26))}${at >= 26 ? "z" : ""}`);
  const write = async (base, name, data) => { await fs.mkdir(path.dirname(path.join(base, name)), { recursive: true }); await fs.writeFile(path.join(base, name), data); };
  await write(jogo, "loc/a.int", [...ids, "Extra_x"].map((id, n) => `${id}=${sentence(n)}`).join("\n"));
  await write(novo, "loc/a.int", ids.map((id, n) => `${id}=${sentence(n, 3)}`).join("\n"));
  const pairs = [{ name: "loc/a.int", original: path.join(jogo, "loc/a.int"), translated: path.join(novo, "loc/a.int") }];
  const result = await T.adaptPackage(pairs, [], path.join(at, "pronto"));
  assert.deepEqual([result.done, result.total, result.missing], [40, 41, 1]);
  const before = await fs.readFile(path.join(jogo, "loc/a.int"));
  await T.applyFiles(jogo, result.files.map(({ from, name }) => ({ from, to: name })), { id: "1", adapted: { done: 40, total: 41 } });
  assert.match(await fs.readFile(path.join(jogo, "loc/a.int"), "utf8"), new RegExp(`Extra_x=${sentence(40)}`));
  assert.equal((await T.readApplied(jogo)).adapted.done, 40);
  await T.undoTranslation(jogo);
  assert.ok(before.equals(await fs.readFile(path.join(jogo, "loc/a.int"))));

  for (const [name, data] of [["game.dll", "MZ"], ["data.win", Buffer.from([70, 79, 82, 77, 0, 1])]]) {
    await write(jogo, name, data);
    await write(novo, name, Buffer.concat([Buffer.from(data), Buffer.from("!")]));
    const extra = { name, original: path.join(jogo, name), translated: path.join(novo, name) };
    assert.equal(await T.adaptPackage([...pairs, extra], [], path.join(at, "pronto")), null, name);
  }

  // Uma tela em JPG vem junto se tiver o mesmo tamanho; de outro tamanho, fica a do jogo.
  const jpeg = (width, end) => Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 1, 0xff, 0xc0, 0, 8, 8, 1, 0, 0, width, 3, end, 0xff, 0xd9]);
  for (const [width, isTaken] of [[50, true], [60, false]]) {
    await write(jogo, "tela.jpg", jpeg(50, 1));
    await write(novo, "tela.jpg", jpeg(width, 2));
    const screen = { name: "tela.jpg", original: path.join(jogo, "tela.jpg"), translated: path.join(novo, "tela.jpg") };
    const ready = await T.adaptPackage([...pairs, screen], [], path.join(at, "pronto"));
    assert.equal(ready.files.some(({ name }) => name === "tela.jpg"), isTaken);
  }

  // Roteiros: o código que fica é o do jogo; ferramentas de quem traduziu não entram; créditos não pesam na conta.
  const others = [
    ["scripts/main.lua", "x = 1 -- novo", "x = 1"],
    ["on.sh", "ls", "ls -l"],
    ["Credits.int", ids.map((id) => `${id}2=Some Person Here`).join("\n"), "A=1\nB=2\nC=3"],
  ];
  const extras = [];
  for (const [name, own, translated] of others) {
    await write(jogo, name, own);
    await write(novo, name, translated);
    extras.push({ name, original: path.join(jogo, name), translated: path.join(novo, name) });
  }
  const mixed = await T.adaptPackage([...pairs, ...extras], [], path.join(at, "pronto"));
  assert.deepEqual([mixed.done, mixed.total, mixed.files.map(({ name }) => name)], [40, 41, ["loc/a.int"]]);
});
await test("roteiro: as frases são casadas pelo que não é traduzido, e o código do jogo não muda", () => {
  const block = (n, text) => `  *${n}\n  {\n    *sound D_Guard_${n}\n    *subtitle "${text}"\n    *flag "0"\n  }\n`;
  const all = Array.from({ length: 60 }, (_, at) => at);
  const own = `require "MenuNovo"\nlocal speed = 3\n${all.filter((n) => n !== 9).map((n) => block(n, sentence(n + 1))).join("")}`;
  const other = `require "MenuVelho"\nlocal speed = 2\n${all.filter((n) => n !== 30 && n !== 31).map((n) => block(n, `frase ${sentence(n + 1, 3)}`)).join("")}`;
  const expected = `require "MenuNovo"\nlocal speed = 3\n${all.filter((n) => n !== 9).map((n) => block(n, [8, 29, 30, 31].includes(n) ? sentence(n + 1) : `frase ${sentence(n + 1, 3)}`)).join("")}`;
  // A frase ao lado de um bloco que entrou ou saiu também fica como está: não há como saber qual das duas é ela.
  for (const isScript of [true, false]) {
    const result = T.adaptText(Buffer.from(own), Buffer.from(other), isScript);
    assert.equal(result.bytes.toString(), expected);
    assert.deepEqual([result.done, result.total, result.missing], [55, 59, 4]);
  }
  // Fora das aspas nada é frase num roteiro, mesmo com cara de nome = valor.
  const code = (name) => Array.from({ length: 30 }, (_, at) => `value_${at} = Get${name}(Player)`).join("\n");
  assert.ok(T.adaptText(Buffer.from(code("Old")), Buffer.from(code("New")), true).bytes.equals(Buffer.from(code("Old"))));
});
await test("jogo que já está em português é reconhecido, e um em outra língua não", async () => {
  const base = path.join(dir, "ja");
  const make = async (name, files) => { for (const [file, data] of Object.entries(files)) { await fs.mkdir(path.dirname(path.join(base, name, file)), { recursive: true }); await fs.writeFile(path.join(base, name, file), data); } return path.join(base, name); };
  const kindOf = async (name, files, more = {}) => (await T.findTranslationSign({ root: await make(name, files), names: ["Jogo"], hasOfficial: false, programFolders: [], ...more }))?.kind ?? null;
  const log = (title) => { const out = Buffer.alloc(400); out.write("Inno Setup Uninstall Log (b)"); out.write(title, 64); out.write(title, 192); return out; };
  const english = "You can not go there now, senor. Nao is not a word.\n".repeat(200), portuguese = "Você não pode ir lá.\n".repeat(20);

  assert.deepEqual(await T.findTranslationSign({ root: await make("a", { "unins000.dat": log("\u0001Tradução e Dublagem do Jogo") }), names: ["Jogo"], hasOfficial: true, programFolders: [] }), { kind: "instalador", name: "Tradução e Dublagem do Jogo" });
  assert.equal(await kindOf("b", { "unins000.dat": log("Jogo Deluxe"), "text.txt": english }), null);
  assert.equal(await kindOf("c", { "logo-ct.ico": "x" }), "instalador");
  assert.equal(await kindOf("Jogo v1 (PT-BR)", { "a.txt": "x" }), "nome");
  for (const encoding of ["utf8", "latin1", "utf16le"]) {
    const data = Buffer.concat([Buffer.from([1, 0, 0, 0]), Buffer.from(portuguese, encoding)]);
    assert.equal(await kindOf("texto-" + encoding, { "lang/en.bin": data }), "textos");
    // Texto oficial, cópia de segurança e idiomas do navegador embutido não provam uma tradução.
    assert.equal(await kindOf("oficial-" + encoding, { "lang/en.bin": data }, { hasOfficial: true }), null);
    assert.equal(await kindOf("fora-" + encoding, { "Backup/en.bin": data, ".medusa-traducao/originais/en.bin": data, "locales/pt-BR.pak": data, "EULA.txt": data, "Leia-me.txt": data, "a.txt": english }), null);
  }
  // O desinstalador fica em Arquivos de Programas: vale para o jogo de mesmo nome instalado antes dele.
  const programs = path.join(base, "programas"), old = await make("d", { "a.txt": english });
  await make("programas", { "Tribo Gamer/Jogo - Legal/Desinstalar a Tradução.exe": "x" });
  const ask = (root, names) => T.findTranslationSign({ root, names, hasOfficial: false, programFolders: [programs] });
  assert.equal((await ask(old, ["Jogo: Legal"]))?.kind, "instalador");
  assert.equal(await ask(old, ["Outro Jogo"]), null);
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.equal(await ask(await make("e", { "a.txt": english }), ["Jogo: Legal"]), null);
});
/** Um instalador NSIS mínimo, só com o roteiro. */
const nsisWith = (steps, start = 0) => {
  const texts = [Buffer.from([0])];
  let size = 1;
  const text = (value) => {
    // $INSTDIR é a variável 21; $0 a 0; $20 uma que ninguém preencheu.
    const bytes = Buffer.concat([...value.split(/(\$INSTDIR|\$PLUGINSDIR|\$\d+)/).map((part) => /^\$/.test(part) ? Buffer.from([253, 0x80 | (part === "$INSTDIR" ? 21 : part === "$PLUGINSDIR" ? 26 : Number(part.slice(1))), 0x80]) : Buffer.from(part, "latin1")), Buffer.from([0])]);
    texts.push(bytes);
    size += bytes.length;
    return size - bytes.length;
  };
  const entries = Buffer.concat(steps.map(([code, ...args]) => { const out = Buffer.alloc(28); out.writeUInt32LE(code, 0); args.forEach((arg, at) => out.writeInt32LE(typeof arg === "string" ? text(arg) : arg, 4 + at * 4)); return out; }));
  const pool = Buffer.concat(texts);
  const base = 4 + 64 + 100;
  const section = Buffer.alloc(1048);
  [0, 0, 1, start, steps.length].forEach((value, at) => section.writeInt32LE(value, at * 4));
  const head = Buffer.alloc(base, 0xff);
  head.writeUInt32LE(0, 0);
  const places = [[base, 0], [base, 1], [base + 1048, steps.length], [base + 1048 + entries.length, 0], [base + 1048 + entries.length + pool.length, 0], [0, 0], [0, 0], [0, 0]];
  places.forEach(([offset, count], at) => { head.writeUInt32LE(offset, 4 + at * 8); head.writeUInt32LE(count, 8 + at * 8); });
  const header = Buffer.concat([head, section, entries, pool, Buffer.alloc(8)]);
  const length = Buffer.alloc(4);
  length.writeUInt32LE(header.length);
  const first = Buffer.alloc(8);
  first.writeUInt32LE(header.length);
  return Buffer.concat([Buffer.from("MZ programa"), Buffer.from([0xef, 0xbe, 0xad, 0xde]), Buffer.from("NullsoftInst"), first, zlib.deflateRawSync(Buffer.concat([length, header]))]);
};
const [OUTDIR, EXTRACT, RENAME, DELETE, EXISTS, JUMP, COMPARE, CALL, POP, WARN, END] = [11, 20, 16, 21, 12, 2, 26, 44, 31, 22, 1];
await test("NSIS: segue o roteiro do instalador sem executá-lo", async () => {
  const at = path.join(dir, "nsis"), game = path.join(at, "jogo"), work = path.join(at, "trabalho");
  await fs.mkdir(path.join(game, "Data"), { recursive: true });
  await fs.mkdir(work, { recursive: true });
  await fs.writeFile(path.join(game, "Data", "Text.PAK"), "original");
  await fs.writeFile(path.join(game, "velho.txt"), "x");
  await fs.writeFile(path.join(game, "jogo.exe"), "MZ");
  await fs.writeFile(path.join(at, "novo"), "traduzido");
  const run = async (steps, name = "a") => {
    await fs.writeFile(path.join(at, name), nsisWith([...steps, [END]]));
    const script = T.readNsis(path.join(at, name));
    return { script, runner: () => T.simulate({ script, game, work, fileAt: (offset) => (offset === 7 ? path.join(at, "novo") : null), unpack: () => work }) };
  };
  const good = await run([
    [EXISTS, "$INSTDIR\\jogo.exe", 0, 99],
    [OUTDIR, "$INSTDIR\\Data", 1],
    [RENAME, "$INSTDIR\\Data\\text.pak", "$INSTDIR\\Data\\text.bak"],
    [EXTRACT, 0, "text.pak", 7],
    [EXTRACT, 0, "$INSTDIR\\nova\\fonte.ttf", 7],
    [DELETE, "$INSTDIR\\velho.*", 0],
  ]);
  assert.deepEqual(good.script.programs, ["jogo.exe"]);
  const changes = good.runner().changes().sort((a, b) => a.name.localeCompare(b.name));
  // A cópia .bak é do instalador: a Medusa guarda a dela. O nome no disco continua com as maiúsculas de antes.
  assert.deepEqual(changes, [{ name: "Data/Text.PAK", from: path.join(at, "novo") }, { name: "nova/fonte.ttf", from: path.join(at, "novo") }, { name: "velho.txt", from: null }]);
  assert.equal(await fs.readFile(path.join(game, "Data", "Text.PAK"), "utf8"), "original");

  // O que não dá para refazer, ou depende de uma escolha na tela, para tudo.
  const fails = async (steps, error) => { const { runner } = await run(steps, "b"); assert.throws(runner, (thrown) => thrown.constructor.name === error, error); };
  await fails([[POP, "quickbms.exe jogo.pak", 0, 0], [CALL, "$PLUGINSDIR\\nsExec.dll", "Exec"]], "Unsupported");
  await fails([[EXTRACT, 0, "$40\\a.txt", 7]], "Unsupported");
  const skipped = await run([[COMPARE, "$40", "3", 0, 3], [EXTRACT, 0, "$INSTDIR\\so-numa-opcao.txt", 7]], "c");
  assert.throws(() => skipped.runner().variants(), /escolha/);
  await fails([[EXTRACT, 0, "a.txt", 8]], "Unsupported");
  await fails([[WARN, 0x10, "Versão incompatível"]], "Refused");
  await fails([[JUMP, 1]], "Unsupported");

  // Remendo VPatch: só serve para o arquivo certo.
  const [before, after] = ["texto em ingles aqui", "texto em portugues aqui"].map((text) => Buffer.from(text));
  const number = (value, bytes = 4) => { const out = Buffer.alloc(bytes); out.writeUIntLE(value, 0, bytes); return out; };
  const middle = Buffer.from("portugues");
  const body = Buffer.concat([Buffer.from([1, 9]), number(0), Buffer.from([5, middle.length]), middle, Buffer.from([1, 5]), number(15)]);
  const patch = Buffer.concat([Buffer.from("VPAT"), number(1), number(3), number(zlib.crc32(before)), number(zlib.crc32(after)), number(body.length), body]);
  assert.equal(T.applyVPatch(patch, before).toString(), after.toString());
  assert.equal(T.applyVPatch(patch, after), "atual");
  assert.equal(T.applyVPatch(patch, Buffer.from("outra versao")), "outra");
  const text = "roteiro do instalador, roteiro do instalador; ".repeat(40);
  assert.equal(T.inflateLzma(Buffer.from("XQAAgAAAORvK7uXbMuBf/Hw5r2cFVCH0M+uqKtTRpkdgjnLo9Tq9gURxOo04Xqe17H//15AgAA==", "base64"), text.length).toString(), text);
});
await test("NSIS: quando a escolha vem do registro do Windows, quem decide é o conteúdo do jogo", async () => {
  const at = path.join(dir, "variantes"), game = path.join(at, "jogo");
  await fs.mkdir(path.join(game, "data"), { recursive: true });
  const texts = (ids, word) => ids.map((id) => `id_${id}=${word} ${id}`).join("\r\n");
  await fs.writeFile(path.join(at, "v1"), texts(["a", "b", "c"], "frase"));
  await fs.writeFile(path.join(at, "v2"), texts(["a", "b", "c", "d", "e"], "frase"));
  const REGISTRY = 52;
  const steps = [
    [REGISTRY, 10, 0, "Software\\Jogo", "Versao"],
    [COMPARE, "$10", "Patch 2", 0, 5],
    [EXTRACT, 0, "$INSTDIR\\data\\texto.txt", 2],
    [JUMP, 6],
    [EXTRACT, 0, "$INSTDIR\\data\\texto.txt", 1],
    [END],
  ];
  await fs.writeFile(path.join(at, "i"), nsisWith(steps));
  const run = () => T.simulate({ script: T.readNsis(path.join(at, "i")), game, work: at, fileAt: (offset) => path.join(at, `v${offset}`), unpack: () => at });
  const target = path.join(game, "data", "texto.txt");
  for (const [ids, expected] of [[["a", "b", "c", "d", "e"], "v2"], [["a", "b", "c"], "v1"]]) {
    await fs.writeFile(target, texts(ids, "phrase"));
    const variants = [...run().variants()];
    assert.deepEqual(variants, [["g:\\jogo\\data\\texto.txt", [path.join(at, "v1"), path.join(at, "v2")]]]);
    assert.equal(await T.pickVariant(target, variants[0][1], {}), path.join(at, expected));
  }
  // Sem nada em comum com o jogo, nenhuma é escolhida.
  await fs.writeFile(target, "outra coisa completamente diferente");
  assert.equal(await T.pickVariant(target, [path.join(at, "v1"), path.join(at, "v2")], {}), null);
  // Se a decisão veio do próprio jogo, não há palpite.
  await fs.writeFile(path.join(at, "i"), nsisWith([[EXISTS, "$INSTDIR\\data\\texto.txt", 0, 5], ...steps.slice(2)]));
  assert.equal(run().variants().size, 0);
});
await test("arquivos que a tradução tira do jogo voltam ao desfazer", async () => {
  const game = path.join(dir, "tira");
  await fs.mkdir(game, { recursive: true });
  await fs.writeFile(path.join(game, "a.txt"), "original a");
  await fs.writeFile(path.join(game, "b.txt"), "original b");
  await fs.writeFile(path.join(dir, "novo-a"), "novo");
  await T.applyFiles(game, [{ from: path.join(dir, "novo-a"), to: "a.txt" }], { id: "x", title: "", version: "", updated: "", link: "", file: "" }, undefined, ["b.txt"]);
  assert.deepEqual((await fs.readdir(game)).sort(), [".medusa-traducao", "a.txt"]);
  await T.undoTranslation(game);
  assert.deepEqual(await Promise.all(["a.txt", "b.txt"].map((name) => fs.readFile(path.join(game, name), "utf8"))), ["original a", "original b"]);
});
await test("Inno Setup: separa o que vai para o jogo do que é do instalador", async () => {
  const at = path.join(dir, "inno");
  const write = async (base, name, data) => { await fs.mkdir(path.dirname(path.join(at, base, name)), { recursive: true }); await fs.writeFile(path.join(at, base, name), data); };
  for (const name of ["tmp/isgsg.dll", "tmp/splash-jogo.png", "tmp/Carbon.vsf", "app/icone.ico", "app/1-Notes.rtf"]) await write("a", name, "x");
  await write("a", "app/Text/a.EN", "oi");
  await write("a", "app/Text/a.EN#Plataforma_Gog", "oi");
  const good = await T.readInno(path.join(at, "a"));
  assert.deepEqual([good.simple, good.files], [true, [{ path: "Text/a.EN", size: 2, folder: false }]]);
  // Opções com conteúdo diferente, remendos e programas auxiliares: só o instalador sabe.
  await write("a", "app/Text/a.EN#Plataforma_Gog", "tchau");
  assert.equal((await T.readInno(path.join(at, "a"))).simple, false);
  for (const name of ["tmp/Traducao/xdelta3.exe", "PatchData/data.pak.xdelta", "tmp/OnFinishCode.bat"]) {
    await write(name.replaceAll("/", "_"), "app/Text/a.EN", "oi");
    await write(name.replaceAll("/", "_"), name, "x");
    assert.equal((await T.readInno(path.join(at, name.replaceAll("/", "_")))).simple, false, name);
  }
  await assert.rejects(T.extractInno(path.join(at, "nao-existe"), "x.exe", path.join(at, "z")), /Inno/);
});
/** Um jogo do GameMaker de mentira: frases, rotinas, uma fonte, uma página de imagem por fonte e um som. */
const buildGame = ({ routines, letters, lower = 0, format = 16 }) => {
  const texts = [], text = (value) => { let at = texts.indexOf(value); if (at < 0) at = texts.push(value) - 1; return at; };
  const u32 = (...values) => { const out = Buffer.alloc(values.length * 4); values.forEach((value, at) => out.writeInt32LE(value | 0, at * 4)); return out; };
  const functions = new Map();
  const code = Object.entries(routines).map(([name, steps]) => {
    const parts = [], uses = []; let size = 0;
    const add = (...values) => { parts.push(u32(...values)); size += values.length * 4; };
    for (const step of steps) {
      if (typeof step === "number") add((0x840f0000 | (step & 0xffff)) | 0);
      else if (step.call) { uses.push([step.call, size]); add((0xd9020000 | step.count) | 0, 0); }
      else add(0xc0060000 | 0, text(step.text));
    }
    return { name: text(name), bytes: Buffer.concat(parts), uses, size };
  });
  for (const routine of code) for (const [name] of routine.uses) { text(name); functions.set(name, []); }
  const face = text("Letra Boa"), fontName = text("fnt_main");
  // Cada letra é um bloco com desenho próprio, 8x10, em uma página de 256x64.
  const width = 256, height = 64, pixels = Buffer.alloc(width * height * 4);
  const glyphs = letters.map((char, at) => { const x = (at % 28) * 9, y = Math.floor(at / 28) * 12; for (let py = 0; py < 10; py++) for (let px = 0; px < 8; px++) if (((char * 7919) >> ((px * 3 + py) % 13)) & 1) pixels[((y + py + lower) * width + x + px) * 4 + 3] = 255; return { char, x, y, h: 10 + lower }; });
  const page = T.writePng({ width, height, pixels });

  let at = 8; const parts = [], places = {}, pads = [];
  const chunk = (name, body) => { const bytes = Buffer.concat([Buffer.from(name), u32(body.length), body]); places[name] = at + 8; at += bytes.length; parts.push(bytes); };
  const gen = Buffer.alloc(132); gen[1] = format; chunk("GEN8", gen);
  // As posições das frases são conhecidas antes: o bloco delas é montado com um endereço fixo lá na frente.
  const STRINGS = 40_000; const listed = texts; let next = STRINGS + 4 + listed.length * 4; const where = listed.map((value) => { const place = next; next += Buffer.byteLength(value) + 5; return place; });
  const pointer = (index) => where[index] + 4;
  const fontAt = at + 8 + 8, countAt = fontAt + 40, first = countAt + 4 + glyphs.length * 4, areaAt = first + glyphs.length * 16;
  const area = Buffer.alloc(24); [0, 0, width, height, 0, 0, width, height, width, height, 0].forEach((value, field) => area.writeUInt16LE(value, field * 2));
  chunk("FONT", Buffer.concat([u32(1, fontAt), u32(pointer(fontName), pointer(face), 12, 0, 0, 0, 255, areaAt, 0, 0), u32(glyphs.length, ...glyphs.map((_, item) => first + item * 16)), ...glyphs.map(({ char, x, y, h }) => { const out = Buffer.alloc(16); [char, x, y, 8, h, 9].forEach((value, field) => out.writeUInt16LE(value, field * 2)); return out; }), area]));
  const start = at + 8, table = 4 + code.length * 4, bodies = table + code.length * 20; let body = bodies;
  const entries = code.map((routine, item) => { const entry = start + table + item * 20; const place = start + body; body += routine.size; for (const [name, offset] of routine.uses) functions.get(name).push([place + offset, routine, offset]); return u32(pointer(routine.name), routine.size, 0, place - (entry + 12), 0); });
  for (const uses of functions.values()) uses.forEach(([place, routine, offset], item) => routine.bytes.writeInt32LE(uses[item + 1] ? uses[item + 1][0] - place : 0, offset + 4));
  chunk("CODE", Buffer.concat([u32(code.length, ...code.map((_, item) => start + table + item * 20)), ...entries, ...code.map(({ bytes }) => bytes)]));
  chunk("VARI", u32(0, 0, 0));
  chunk("FUNC", Buffer.concat([u32(functions.size), ...[...functions].map(([name, uses]) => u32(pointer(text(name)), uses.length, uses[0][0]))]));
  chunk("DAFL", Buffer.alloc(STRINGS - 8 - (at + 8)));
  const strings = Buffer.concat([u32(listed.length, ...where), ...listed.map((value) => Buffer.concat([u32(Buffer.byteLength(value)), Buffer.from(value), Buffer.from([0])]))]);
  chunk("STRG", Buffer.concat([strings, Buffer.alloc((128 - ((at + 8 + strings.length + 8) % 128)) % 128)]));
  const textures = at + 8, content = Math.ceil((textures + 24) / 128) * 128;
  const tail = Buffer.alloc((128 - ((content + page.length + 8) % 128)) % 128);
  chunk("TXTR", Buffer.concat([u32(2, textures + 12, textures + 20, 1, content, 1, content), Buffer.alloc(content - textures - 28), page, tail]));
  const sounds = at + 8; chunk("AUDO", Buffer.concat([u32(1, sounds + 8), u32(5), Buffer.from("SOM!!")]));
  const all = Buffer.concat([Buffer.from("FORM"), u32(at - 8), ...parts]);
  return all;
};
const ASCII = Array.from({ length: 95 }, (_, at) => at + 32), ACCENTS = [..."ãçéêíóôáúàõÉÃÇ"].map((letter) => letter.charCodeAt(0));
const say = (value) => ({ text: value }), call = (name, count) => ({ call: name, count });
const PT = { "Hello there, friend./%%": "Olá, meu amigo./%%", "The door is locked.": "A porta está trancada.", "You found a key!": "Você achou uma chave!", "Where are you going?/": "Aonde você vai?/", "Save the game": "Salvar o jogo", "* It is getting dark outside./": "* Está escurecendo lá fora./" };
const EN = Object.keys(PT);
await test("GameMaker: cada frase é achada pelo lugar no código, e só ela muda", async () => {
  const talk = (list) => list.flatMap((value, at) => [at, say(value), call("show_text", 2)]);
  const old = { gml_Script_talk: talk(EN.slice(0, 4).map((value) => PT[value])), gml_Object_menu_Collision_7: [say(PT["Save the game"]), call("draw", 1)], gml_Script_event: [3, say(PT["* It is getting dark outside./"]), call("say", 1)] };
  // Versão nova: uma fala a mais no meio, um objeto renumerado e uma frase que passou a ser buscada pelo nome.
  const table = Object.fromEntries([["key_dark", EN[5]], ...Array.from({ length: 24 }, (_, at) => [`key_${at}x`, `Other line number ${at}`])]);
  const now = {
    gml_Script_talk: talk([EN[0], EN[1], "A brand new line appears here, long and different!/%", EN[2], EN[3]]),
    gml_Object_menu_Collision_9: [say(EN[4]), call("draw", 1)],
    gml_Script_event: [3, say("key_dark"), call("get_text", 1), call("say", 1)],
    gml_Script_textdata: Object.entries(table).flatMap(([key, value]) => [say(value), say(key), 1, call("ds_map_add", 3)]),
  };
  const own = buildGame({ routines: now, letters: ASCII });
  const other = buildGame({ routines: old, letters: [...ASCII, ...ACCENTS].sort((a, b) => a - b), lower: 1, format: 15 });
  const result = await T.adaptGameMaker(own, other);
  const [before, after] = [own, result.bytes].map((bytes) => T.GameMakerFile.open(bytes));
  const changed = Object.fromEntries(before.texts.flatMap((value, at) => (value === after.texts[at] ? [] : [[value, after.texts[at]]])));
  assert.deepEqual(changed, PT);
  assert.ok(before.texts.some((value) => /brand new/.test(value)) && after.texts.some((value) => /brand new/.test(value)));
  for (const name of before.code.keys()) assert.deepEqual(after.instructions(name), before.instructions(name));
  assert.equal(result.bytes.readUInt32LE(4) + 8, result.bytes.length);
  assert.ok(result.bytes.subarray(-5).equals(Buffer.from("SOM!!")));

  // As letras com acento chegam com o mesmo desenho, na altura certa.
  const [font] = after.fonts(), [source] = T.GameMakerFile.open(other).fonts();
  const codes = font.glyphs.map(({ char }) => char);
  assert.deepEqual(codes, [...codes].sort((a, b) => a - b));
  assert.ok(codes.includes("á".charCodeAt(0)) && codes.includes(65));
  const ink = (file, item, char, skip) => { const [{ picture, area }] = file.drawings(item); const { bytes } = item.glyphs.find((glyph) => glyph.char === char); const [x, y] = [bytes.readUInt16LE(2), bytes.readUInt16LE(4) + skip]; return Array.from({ length: 80 }, (_, at) => picture.pixels[((area.y + y + Math.floor(at / 8)) * picture.width + area.x + x + (at % 8)) * 4 + 3]).join(); };
  for (const char of ["á", "ê"].map((letter) => letter.charCodeAt(0))) assert.equal(ink(after, font, char, 0), ink(T.GameMakerFile.open(other), source, char, 1));
});
await test("GameMaker: sem fonte com acento, a frase vai sem acento; arquivo desconhecido não é mexido", async () => {
  const own = buildGame({ routines: { gml_Script_a: [say(EN[1]), call("draw", 1)] }, letters: ASCII });
  const other = buildGame({ routines: { gml_Script_a: [say(PT[EN[1]]), call("draw", 1)] }, letters: ASCII });
  assert.ok(T.GameMakerFile.open((await T.adaptGameMaker(own, other)).bytes).texts.includes("A porta esta trancada."));
  assert.equal(await T.adaptGameMaker(own, Buffer.from("FORM....")), null);
  assert.equal(await T.adaptGameMaker(buildGame({ routines: { gml_Script_a: [say("Hi there"), call("draw", 1)] }, letters: ASCII, format: 14 }), other), null);
});
await test("jogo gerado depois da tradução não é dado como certo", async () => {
  const folder = await newGame();
  const exe = path.join(folder, "bin/jogo.exe");
  await fs.writeFile(exe, program());
  assert.equal(new Date(T.builtAt(exe)).toISOString().slice(0, 10), "2012-05-01");
  // Compilação reproduzível: o campo da data não é uma data.
  await fs.writeFile(exe, program({ debugType: 16 }));
  assert.equal(T.builtAt(exe), null);
  await fs.writeFile(path.join(folder, "bin/data.win"), gameMaker());
  const builtAt = T.builtAt(exe);
  assert.equal(new Date(builtAt).toISOString().slice(0, 10), "2017-11-17");
  const judged = (supported, date, extra = "") => T.findTranslations({ ...game("Jogo", "2012-01-01"), builtAt }, [read("Tradução do Jogo – PC [PT-BR]", { supported, date, extra })])[0];
  assert.equal(judged("1.001", "09/07/2016").verdict, "talvez");
  assert.ok(judged("1.001", "09/07/2016").reasons.includes("jogo-mais-novo"));
  assert.equal(judged("1.001", "09/07/2016", "<br>Atualização: 01/02/2018<br>").verdict, "boa");
  assert.equal(judged("Todas", "09/07/2016").verdict, "boa");
});
await fs.rm(dir, { recursive: true, force: true });
