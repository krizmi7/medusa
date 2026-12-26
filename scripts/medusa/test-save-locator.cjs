/**
 * Testes do localizador de saves (libre/save-locator.cjs).
 * Uso: node scripts/medusa/test-save-locator.cjs ["pasta real do Black Souls"]
 * Cria jogos de mentira numa pasta temporária (um por motor) e confere onde o localizador acha os
 * saves. Com a pasta real do Black Souls, confere também os Save*.rvdata2 de verdade (só leitura).
 */
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const assert = require("node:assert/strict");
const locator = require("../../libre/save-locator.cjs");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "medusa-saves-"));
const home = path.join(tmp, "home");
const roots = {
  roaming: path.join(home, "AppData", "Roaming"),
  local: path.join(home, "AppData", "Local"),
  low: path.join(home, "AppData", "LocalLow"),
  documents: path.join(home, "Documents"),
  savedGames: path.join(home, "Saved Games"),
  home,
};
for (const dir of Object.values(roots)) fs.mkdirSync(dir, { recursive: true });
const put = (file, text = "x", mtime = null) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
  if (mtime) fs.utimesSync(file, mtime / 1000, mtime / 1000);
  return file;
};
const names = (files) => files.map((file) => path.basename(file.path)).sort();
let passed = 0;
const test = (name, fn) => {
  fn();
  passed++;
  console.log("ok - " + name);
};

try {
  test("padrão estilo Steam: Save*.rvdata2 e ** (subpastas)", () => {
    assert.ok(locator.patternToRegex("Save*.rvdata2").test("Save01.rvdata2"));
    assert.ok(!locator.patternToRegex("Save*.rvdata2").test("Data/Save01.rvdata2"));
    assert.ok(locator.patternToRegex("**").test("a/b/c.sav"));
    assert.ok(locator.patternToRegex("*.sav").test("SLOT1.SAV"));
  });

  test("RPG Maker VX Ace (jogo pelo .exe): Save*.rvdata2 na pasta do jogo, nunca a instalação inteira", () => {
    const game = path.join(tmp, "Jogos", "Black Souls [Teste] V 0.6.7h PT-BR");
    put(path.join(game, "Game.exe"));
    put(path.join(game, "Game.ini"), "[Game]\nScripts=Data\\Scripts.rvdata2\n");
    put(path.join(game, "Game.rgss3a"));
    put(path.join(game, "Data", "Scripts.rvdata2"));
    put(path.join(game, "Data", "Map001.rvdata2"));
    put(path.join(game, "Save01.rvdata2"));
    put(path.join(game, "Save02.rvdata2"));
    fs.mkdirSync(path.join(game, "Save"));
    const found = locator.detectSaveLocation({ title: "Black souls", executablePath: path.join(game, "Game.exe") }, roots);
    assert.equal(found.engine, "RPG Maker VX Ace");
    assert.equal(found.source, "engine");
    assert.deepEqual(names(found.files), ["Save01.rvdata2", "Save02.rvdata2"]);
    const globs = locator.toLudusaviGlobs(found.specs);
    assert.equal(globs.length, 1);
    assert.ok(globs[0].endsWith("/Save*.rvdata2"), globs[0]);
    assert.ok(globs[0].includes("[[]Teste[]]"), "colchetes do nome da pasta escapados: " + globs[0]);
  });

  test("pasta escolhida = pasta do jogo: só os saves, não o jogo inteiro", () => {
    const game = path.join(tmp, "Jogos", "Black Souls [Teste] V 0.6.7h PT-BR");
    const refined = locator.refineUserFolder(game, { title: "Black souls", executablePath: path.join(game, "Game.exe") }, roots);
    assert.deepEqual(names(refined.files), ["Save01.rvdata2", "Save02.rvdata2"]);
  });

  test("Unity: AppData\\LocalLow\\<empresa>\\<produto>, sem Player.log nem pasta Unity", () => {
    const game = path.join(tmp, "Jogos", "Cool Unity");
    put(path.join(game, "CoolUnity.exe"));
    put(path.join(game, "CoolUnity_Data", "app.info"), "Some Studio\nCool Unity Game");
    const data = path.join(roots.low, "Some Studio", "Cool Unity Game");
    put(path.join(data, "save_0.dat"));
    put(path.join(data, "Player.log"));
    put(path.join(data, "Player-prev.log"));
    put(path.join(data, "Unity", "Analytics", "x.json"));
    put(path.join(data, "Profiles", "p1.json"));
    const found = locator.detectSaveLocation({ title: "Cool Unity", executablePath: path.join(game, "CoolUnity.exe") }, roots);
    assert.equal(found.engine, "Unity");
    assert.deepEqual(names(found.files), ["p1.json", "save_0.dat"]);
    const globs = locator.toLudusaviGlobs(found.specs);
    assert.ok(globs.some((glob) => glob.endsWith("/save_0.dat")));
    assert.ok(globs.some((glob) => glob.endsWith("/Profiles/**")));
    assert.ok(!globs.some((glob) => /Player|Unity\/\*\*/.test(glob)), globs.join("\n"));
  });

  test("Unreal: AppData\\Local\\<Projeto>\\Saved\\SaveGames", () => {
    const game = path.join(tmp, "Jogos", "Proj Game");
    put(path.join(game, "ProjGame.exe"));
    put(path.join(game, "ProjGame", "Binaries", "Win64", "ProjGame-Win64-Shipping.exe"));
    put(path.join(roots.local, "ProjGame", "Saved", "SaveGames", "slot1.sav"));
    put(path.join(roots.local, "ProjGame", "Saved", "Logs", "ProjGame.log"));
    const found = locator.detectSaveLocation({ title: "Proj Game", executablePath: path.join(game, "ProjGame.exe") }, roots);
    assert.equal(found.engine, "Unreal Engine");
    assert.deepEqual(names(found.files), ["slot1.sav"]);
  });

  test("Ren'Py: game\\saves e AppData\\Roaming\\RenPy\\<save_directory>", () => {
    const game = path.join(tmp, "Jogos", "Novel");
    put(path.join(game, "Novel.exe"));
    fs.mkdirSync(path.join(game, "renpy"), { recursive: true });
    put(path.join(game, "game", "options.rpy"), 'define config.save_directory = "Novel-1234567"\n');
    put(path.join(game, "game", "saves", "1-1-LT1.save"));
    put(path.join(roots.roaming, "RenPy", "Novel-1234567", "persistent"));
    const found = locator.detectSaveLocation({ title: "Novel", executablePath: path.join(game, "Novel.exe") }, roots);
    assert.equal(found.engine, "Ren'Py");
    assert.deepEqual(names(found.files), ["1-1-LT1.save", "persistent"]);
  });

  test("Goldberg/GSE: pasta remote do AppID", () => {
    const game = path.join(tmp, "Jogos", "Cracked");
    put(path.join(game, "Cracked.exe"));
    put(path.join(roots.roaming, "GSE Saves", "123450", "remote", "save.bin"));
    const found = locator.detectSaveLocation({ title: "Cracked", executablePath: path.join(game, "Cracked.exe"), appIds: ["123450"] }, roots);
    assert.equal(found.source, "emulator");
    assert.deepEqual(names(found.files), ["save.bin"]);
  });

  test("busca por nome: Documentos\\My Games\\<jogo> (sem motor conhecido)", () => {
    const game = path.join(tmp, "Jogos", "Space Thing Deluxe");
    put(path.join(game, "SpaceThing.exe"));
    put(path.join(roots.documents, "My Games", "Space Thing", "profile1.sav"));
    put(path.join(roots.roaming, "Microsoft", "Space Thing", "x.sav")); // pasta de sistema: ignorada
    const found = locator.detectSaveLocation({ title: "Space Thing Deluxe", executablePath: path.join(game, "SpaceThing.exe") }, roots);
    assert.equal(found.source, "search");
    assert.equal(found.specs[0].dir, path.join(roots.documents, "My Games", "Space Thing"));
  });

  test("sem pista nenhuma: não inventa pasta", () => {
    const game = path.join(tmp, "Jogos", "Mystery");
    put(path.join(game, "Mystery.exe"));
    assert.equal(locator.detectSaveLocation({ title: "Mystery", executablePath: path.join(game, "Mystery.exe") }, roots), null);
  });

  test("busca pelo nome: continuação (\"SilentHill2\") não é o jogo \"Silent Hill Downpour\" e relatório de erro não é save", () => {
    put(path.join(roots.local, "SilentHill2", "Saved", "Config", "CrashReportClient", "UECC-Windows-1", "CrashReportClient.ini"), "x");
    const downpour = path.join(tmp, "Jogos", "Silent Hill Downpour");
    put(path.join(downpour, "downpour.exe"));
    assert.equal(locator.detectSaveLocation({ title: "downpour", executablePath: path.join(downpour, "downpour.exe") }, roots), null);
    const classic = path.join(tmp, "Jogos", "Silent Hill 2 - Enhanced Edition (PT-BR) + Dublagem - [PC]-By Fulano");
    put(path.join(classic, "sh2pc.exe"));
    assert.equal(locator.detectSaveLocation({ title: "sh2pc", executablePath: path.join(classic, "sh2pc.exe") }, roots), null);
    // O próprio Silent Hill 2 (remake) continua achando a pasta dele quando há save de verdade.
    put(path.join(roots.local, "SilentHill2", "Saved", "SaveGames", "Slot0.sav"), "x");
    const remake = path.join(tmp, "Jogos", "SILENT HILL 2", "SHProto", "Binaries", "Win64");
    put(path.join(remake, "SHProto-Win64-Shipping.exe"));
    const found = locator.detectSaveLocation({ title: "SILENT HILL 2", executablePath: path.join(remake, "SHProto-Win64-Shipping.exe") }, roots);
    assert.ok(found && found.files.some((file) => file.path.endsWith("Slot0.sav")) && !found.files.some((file) => /CrashReport/.test(file.path)));
  });

  test("busca pelo nome: outro jogo da mesma série nunca empresta a pasta de saves", () => {
    const score = (folder, title, dir = title, exe = "jogo.exe") =>
      locator.nameScore(folder, locator.nameKeys({ title, executablePath: path.join(tmp, "Jogos", dir, exe) }));
    for (const [folder, title, dir, exe] of [
      ["RESIDENT EVIL REVELATIONS", "Resident Evil 2", "Resident Evil 2", "re2.exe"],
      ["RESIDENT EVIL REVELATIONS", "Resident Evil"],
      ["RESIDENT EVIL 3", "Resident Evil 2"],
      ["RESIDENT EVIL", "Resident Evil 2 Remake"],
      ["Hollow Knight Silksong", "Hollow Knight"],
      ["DARK SOULS III", "DARK SOULS"],
      ["The Witcher", "The Witcher 3 Wild Hunt"],
      ["Assassin's Creed Unity", "Assassin's Creed"],
    ]) assert.equal(score(folder, title, dir, exe), 0, `${folder} não é ${title}`);
    for (const [folder, title, dir, exe] of [
      ["RESIDENT EVIL 2", "Resident Evil 2"],
      ["The Witcher 3", "The Witcher 3 Wild Hunt"],
      ["Dead Cells Saves", "Dead Cells"],
      ["Black Souls", "Black Souls Remastered"],
      ["The Witcher 3", "Witcher", "Witcher", "witcher3.exe"],
      ["StardewValley", "Stardew Valley"],
      ["Ori and the Blind Forest Definitive Edition", "Ori and the Blind Forest"],
    ]) assert.ok(score(folder, title, dir, exe) >= 2, `${folder} é ${title}`);
    const game = path.join(tmp, "Jogos", "Resident Evil 2");
    put(path.join(game, "re2.exe"));
    put(path.join(roots.local, "CAPCOM", "RESIDENT EVIL REVELATIONS", "config.ini"), "x");
    assert.equal(locator.detectSaveLocation({ title: "Resident Evil 2", executablePath: path.join(game, "re2.exe") }, roots), null);
  });

  test("aprendizado pela sessão: acha a pasta gravada durante a partida e ignora a Medusa e logs", () => {
    const game = path.join(tmp, "Jogos", "Odd Name");
    put(path.join(game, "OddName.exe"));
    const since = Date.now() - 60_000;
    const during = Date.now() - 30_000;
    const before = Date.now() - 3_600_000;
    put(path.join(roots.low, "Quirky Pub", "Odd Name", "slots", "slot_1.dat"), "x", during);
    put(path.join(roots.low, "Quirky Pub", "Odd Name", "old.dat"), "x", before);
    put(path.join(roots.low, "Quirky Pub", "Odd Name", "Player.log"), "x", during);
    put(path.join(roots.roaming, "Microsoft", "Windows", "Recent", "x.dat"), "x", during);
    const medusa = path.join(roots.documents, "Medusa", "dados");
    put(path.join(medusa, "hydra-db", "000123.ldb"), "x", during);
    put(path.join(game, ".medusa-traducao", "registro.json"), "x", during);
    const learned = locator.learnFromSession({ title: "Odd Name", executablePath: path.join(game, "OddName.exe") },
      { since, roots, exclude: [medusa] });
    assert.ok(learned, "deveria achar a pasta");
    assert.equal(learned.specs[0].dir, path.join(roots.low, "Quirky Pub", "Odd Name"));
    assert.deepEqual(names(learned.files), ["old.dat", "slot_1.dat"]);
  });

  test("aprendizado pela sessão: arquivo solto na pasta do jogo vira padrão por extensão", () => {
    const game = path.join(tmp, "Jogos", "Loose");
    put(path.join(game, "Loose.exe"));
    put(path.join(game, "engine.dll"));
    const since = Date.now() - 60_000;
    put(path.join(game, "savegame1.dsv"), "x", Date.now() - 10_000);
    const learned = locator.learnFromSession({ title: "Loose", executablePath: path.join(game, "Loose.exe") }, { since, roots });
    assert.deepEqual(learned.specs.map((spec) => spec.pattern), ["*.dsv"]);
  });

  const real = process.argv[2];
  if (real && fs.existsSync(path.join(real, "Game.ini"))) {
    test("instalação real: " + real, () => {
      const exe = fs.readdirSync(real).find((name) => /\.exe$/i.test(name)) ?? "Game.exe";
      const found = locator.detectSaveLocation({ title: "Black souls", executablePath: path.join(real, exe) });
      assert.equal(found.engine, "RPG Maker VX Ace");
      assert.ok(found.files.length > 0, "os Save*.rvdata2 deveriam aparecer");
      assert.ok(found.files.every((file) => /\.rvdata2$/i.test(file.path)));
      const total = found.files.reduce((sum, file) => sum + file.bytes, 0);
      console.log(`   ${found.reason} — ${found.files.length} arquivo(s), ${(total / 1024).toFixed(0)} KB`);
      for (const file of found.files) console.log("   " + file.path);
      console.log("   Ludusavi: " + locator.toLudusaviGlobs(found.specs).join(" | "));
    });
  }
  console.log(`\n${passed} testes passaram`);
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
