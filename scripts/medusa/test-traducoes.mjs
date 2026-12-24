// Medusa — traduções do Central de Traduções: leitura das postagens, qual serve para qual jogo, conteúdo do
// instalador e troca de arquivos com volta. Nenhum jogo é tratado à parte. node scripts/medusa/test-traducoes.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-traducoes-"));
await esbuild.build({
  stdin: {
    contents: ["site", "matching", "package", "game-files", "game-facts", "compat"].map((name) => `export * from "./${name}";`).join("\n"),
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
