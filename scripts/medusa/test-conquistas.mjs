// Medusa — testes do registro de conquistas. node scripts/medusa/test-conquistas.mjs
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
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
    contents: ["unlocked-list", "achievement-code", "steam-dll", "game-identity", "emulator-setup", "mod-dll", "runs-alone", "achievement-formats", "parse-achievement-file", "galaxy-messages"].map((name) => `export * from "./${name}";`).join("\n") + '\nexport { Cracker } from "@shared";',
    resolveDir: path.join(root, "src", "main", "services", "achievements"), loader: "ts",
  },
  tsconfig: path.join(root, "tsconfig.node.json"), bundle: true, format: "esm", platform: "node", outfile, logLevel: "error",
  // Fora da Medusa: sem o Electron, sem o banco e com uma lista de conquistas de mentira.
  plugins: [{
    name: "de-mentira",
    setup(build) {
      const fake = {
        electron: `export const shell = {}; export const app = { getPath: () => process.env.MEDUSA_TESTE };`,
        "./achievement-schema": `export const getAchievementSchema = async () => [{ name: "ACH_1", displayName: "Um", icon: "" }];`,
        "../logger": `export const achievementsLogger = { log() {}, warn() {}, error() {} };`,
      };
      build.onResolve({ filter: /^(?:electron|\.\/achievement-schema|\.\.\/logger)$/ }, ({ path }) => ({ path, namespace: "falso" }));
      build.onLoad({ filter: /.*/, namespace: "falso" }, ({ path }) => ({ contents: fake[path] }));
    },
  }],
});
process.env.MEDUSA_TESTE = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-dados-"));
const {
  Cracker, GalaxyReader, galaxyTalk, ownerOf, ReadFiles, isUnreadable, namesFromCodes, parseAchievementFile, readFormat, allowUnknownStats, citesAchievements, ensureEmulatorAchievements, applyDll, explainUntracked, healMissingDll,
  deliversToSteam, finishWatching, hasRunAlone, inspectInstall, isBusy, isInUse, mergeUnlocked, needsSteam, watchAlone, neededDll, normalizeUnlocked, readAchievementCode, recordOf, removeDll,
  restoreOriginal, storeDll, storedDlls, uniteFromDrive, useGoldbergAgain,
} = await import(pathToFileURL(outfile).href);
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
  const info = (patch) => ({ executable: "D:\\Jogos\\jogo.exe", gog: { gameId: "1", name: null }, galaxySdk: false, steamApi: true, steamDlls: [{ isValve: true }], emulators: [], ...patch });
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
    // O que a Steam instalou fica com ela.
    assert.match(why({ gog: null, executable: "D:\\Steam\\steamapps\\common\\Jogo\\jogo.exe" }, steam).title, /ficam na Steam/);
    assert.match(why({ gog: null }, none).title, /parece não ter/);
  });
  await fs.rm(game, { recursive: true, force: true });
}

{
  /** Um programa do Windows de mentira: cabeçalho, conteúdo e, se for o caso, a assinatura no fim. */
  const program = (bits, text = "", signer = "") => {
    const start = Buffer.alloc(512);
    start.write("MZ");
    start.writeUInt32LE(0x80, 0x3c);
    start.write("PE\0\0", 0x80, "latin1");
    start.writeUInt16LE(bits === 64 ? 0x8664 : 0x14c, 0x84);
    const body = Buffer.from(`${text}\0`, "latin1");
    if (signer) {
      const entry = 0x80 + 24 + (bits === 64 ? 112 : 96) + 32;
      start.writeUInt32LE(start.length + body.length, entry);
      start.writeUInt32LE(signer.length, entry + 4);
    }
    return Buffer.concat([start, body, Buffer.from(signer)]);
  };
  const OLD = "SteamUser017\0SteamFriends014\0STEAMUSERSTATS_INTERFACE_VERSION011";
  const valve = (bits, text = "SteamInternal_CreateInterface") => program(bits, text, "Valve Corp.");
  const goldberg = (bits, text = "") => program(bits, `steam_settings\0${text}`);
  const folder = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-dll-"));
  const game = { shop: "steam", objectId: "10", executablePath: path.join(folder, "jogo.exe") };
  const put = async (files) => {
    for (const [name, data] of Object.entries(files)) {
      await fs.mkdir(path.dirname(path.join(folder, name)), { recursive: true });
      await fs.writeFile(path.join(folder, name), data);
    }
  };
  const look = async (files) => {
    await fs.rm(folder, { recursive: true, force: true });
    await put(files);
    const info = inspectInstall(game, true);
    const need = neededDll(info.steamDlls, info.programBits);
    return { info, need: need && `${need.why} ${need.name} ${need.bits}` };
  };

  const original = await look({ "jogo.exe": program(32), "steam_api.dll": valve(32) });
  const original64 = await look({ "jogo.exe": program(64), "steam_api.dll": valve(32), "steam_api64.dll": valve(64) });
  const leftover = await look({ "jogo.exe": program(32), "steam_api.dll": valve(32), "steam_settings/x": "", "steam_interfaces.txt": OLD });
  const ready = await look({ "jogo.exe": program(32), "steam_api.dll": goldberg(32), "steam_api_original.dll": valve(32) });
  const swapped = await look({ "jogo.exe": program(32), "steam_api.dll": goldberg(64) });
  const otherBits = await look({ "jogo.exe": program(32), "steam_api.dll": valve(32), "steam_api64.dll": goldberg(64) });
  const launcher = await look({ "jogo.exe": program(32), "real.exe": program(64), "steam_api.dll": valve(32), "steam_api64.dll": goldberg(64) });
  const unity = await look({ "jogo.exe": program(64), "Jogo_Data/Plugins/x86_64/steam_api64.dll": valve(64) });
  const unknown = await look({ "jogo.exe": program(32), "steam_api.dll": program(32, "outra coisa") });
  test("a DLL que falta sai do que há dentro de cada uma, com o nome e os bits certos", () => {
    assert.equal(original.need, "missing steam_api.dll 32");
    assert.equal(original64.need, "missing steam_api64.dll 64");
    assert.equal(ready.need, null);
    assert.equal(swapped.need, "wrong-bits steam_api.dll 32");
    assert.equal(otherBits.need, "missing steam_api.dll 32");
    assert.equal(launcher.need, null);
    assert.equal(unity.need, "missing steam_api64.dll 64");
    assert.equal(unknown.need, null);
  });
  test("a pasta do Goldberg sem a DLL dele não conta como Goldberg", () => {
    assert.deepEqual([leftover.info.emulators, leftover.info.goldbergDirs, leftover.need], [[], [], "missing steam_api.dll 32"]);
    assert.deepEqual([ready.info.emulators, ready.info.goldbergDirs], [["Goldberg / GSE"], [folder]]);
  });
  const unreal = await look({
    "Jogo/Binaries/Win64/x.txt": "", "jogo.exe": program(64),
    "Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll": valve(64),
  });
  test("a DLL da Unreal, longe do programa, também é achada", () => {
    assert.equal(unreal.need, "missing steam_api64.dll 64");
    assert.equal(deliversToSteam({ cited: 0, total: 20, callsSteam: true, callsGalaxy: false }), true);
    assert.equal(deliversToSteam({ cited: 0, total: 0, callsSteam: true, callsGalaxy: false }), false);
  });

  // Rodar sem a Steam: 15 segundos com a janela do jogo aberta e a DLL carregada, sem a Steam atendendo a ele.
  const exe = path.join(folder, "jogo.exe");
  const inMenu = { hasWindow: true, isDllLoaded: true, isServedBySteam: null };
  const play = async (seconds, isSteamOpen, look) => {
    for (let at = 0; at <= seconds; at++) {
      watchAlone("steam:10", isSteamOpen(at), at * 1000, async () => look(at));
      await new Promise(setImmediate);
    }
    return finishWatching("steam:10", exe);
  };
  const never = () => false;
  const always = () => true;
  const outcomes = {
    quick: await play(10, never, () => inMenu),
    message: await play(120, never, () => ({ ...inMenu, hasWindow: false })),
    launcher: await play(120, never, () => ({ ...inMenu, isDllLoaded: false })),
    unreadable: await play(120, always, () => inMenu),
    before: hasRunAlone("steam:10", exe),
    opensSteam: await play(40, (at) => at > 20, () => inMenu),
    served: await play(20, always, () => ({ ...inMenu, isServedBySteam: true })),
    isNeeded: needsSteam("steam:10", exe) && !hasRunAlone("steam:10", exe),
    ignored: await play(20, always, () => ({ ...inMenu, isServedBySteam: false })),
    slow: await play(40, never, (at) => ({ ...inMenu, hasWindow: at > 30 })),
    menu: await play(16, never, () => inMenu),
    isKnown: hasRunAlone("steam:10", exe) && !needsSteam("steam:10", exe) && !hasRunAlone("steam:11", exe),
  };
  await fs.writeFile(exe, program(64, "atualizado"));
  outcomes.isStale = hasRunAlone("steam:10", exe);
  test("15 segundos no menu provam que o jogo roda sem a Steam; uma caixa de erro parada, não", () => {
    assert.deepEqual(outcomes, {
      quick: "unknown", message: "unknown", launcher: "unknown", unreadable: "unknown", before: false,
      opensSteam: "needs-steam", served: "needs-steam", isNeeded: true,
      ignored: "alone", slow: "alone", menu: "alone", isKnown: true, isStale: false,
    });
  });
  if (process.platform === "win32") {
    // O Windows não deixa gravar num arquivo que um programa aberto carregou: vale igual para programa e DLL.
    const copy = path.join(folder, "aberto.exe");
    await fs.copyFile(process.execPath, copy);
    const wasInUse = isInUse(copy);
    const holder = spawn(copy, ["-e", "console.log(1); setTimeout(() => {}, 60000)"], { stdio: ["ignore", "pipe", "ignore"] });
    await new Promise((resolve, reject) => {
      holder.stdout.once("data", resolve);
      holder.once("exit", () => reject(Error("o programa de teste fechou antes da hora")));
    });
    const seen = [isInUse(copy), isBusy(copy)];
    holder.kill();
    await new Promise((resolve) => holder.once("exit", resolve));
    test("um arquivo carregado por um programa aberto é reconhecido", () => assert.deepEqual([wasInUse, ...seen], [false, true, true]));
  }

  // A original é antiga, sai sem cópia, e o jogo é aberto logo em seguida.
  await look({ "jogo.exe": program(32), "steam_api.dll": valve(32, OLD), "steam_appid.txt": "10" });
  const before = await ensureEmulatorAchievements(game);
  await put({ "steam_api.dll": goldberg(32, "allow_unknown_stats"), "steam_settings/configs.main.ini": "[main::stats]\r\nrecord_playtime=1\r\n" });
  const after = await ensureEmulatorAchievements(game);
  const again = await ensureEmulatorAchievements(game);
  const written = (name) => fs.readFile(path.join(folder, "steam_settings", name), "utf8");
  const [list, versions, ini] = await Promise.all(["achievements.json", "steam_interfaces.txt", "configs.main.ini"].map(written));
  test("DLL trocada há um segundo: a lista, as versões antigas e os contadores já ficam prontos", () => {
    assert.deepEqual([before.detected, before.changes.length], [false, 0]);
    assert.deepEqual([after.detected, after.changes.length, after.problems.length], [true, 3, 0]);
    assert.equal(JSON.parse(list)[0].name, "ACH_1");
    assert.deepEqual(versions.trim().split("\r\n"), ["STEAMUSERSTATS_INTERFACE_VERSION011", "SteamFriends014", "SteamUser017"]);
    assert.match(ini, /\[main::stats\]\s+allow_unknown_stats=1\s+record_playtime=1/);
    assert.equal(again.changes.length, 0);
  });
  test("a escolha da pessoa sobre os contadores fica como está", () => {
    assert.equal(allowUnknownStats("[main::stats]\nallow_unknown_stats = 0\n"), "[main::stats]\nallow_unknown_stats = 0\n");
    assert.equal(allowUnknownStats(""), "[main::stats]\nallow_unknown_stats=1\n");
  });

  // DLL mod: guardar, colocar, devolver.
  const { need: _, info: found } = await look({ "jogo.exe": program(32), "steam_api.dll": valve(32), "baixada.dll": goldberg(32), "steam_api_original.dll": "de antes" });
  const need = neededDll(found.steamDlls, found.programBits);
  const inside = (name) => fs.readFile(path.join(folder, name)).catch(() => null);
  const refused = (() => { try { storeDll(path.join(folder, "steam_api.dll")); } catch (error) { return error.message; } })();
  const isEmpty = applyDll("steam:10", need);
  const stored = storeDll(path.join(folder, "baixada.dll"));
  const isApplied = applyDll("steam:10", need);
  const [now, kept, older] = await Promise.all(["steam_api.dll", "steam_api_original_2.dll", "steam_api_original.dll"].map(inside));
  test("a DLL guardada vai para o jogo, e a original fica ao lado sem cobrir nada", () => {
    assert.match(refused, /não é a steam_api do Goldberg/);
    assert.equal(isEmpty, false);
    assert.deepEqual(stored.map(({ isStored }) => isStored), [true, false]);
    assert.ok(isApplied && now.equals(goldberg(32)) && kept.equals(valve(32)) && String(older) === "de antes");
  });
  restoreOriginal("steam:10", true);
  const back = await inside("steam_api.dll");
  const isAgain = applyDll("steam:10", need);
  useGoldbergAgain("steam:10");
  const isBack = applyDll("steam:10", need);
  await fs.rm(path.join(folder, "steam_api.dll"));
  const isHealed = healMissingDll("steam:10");
  const healed = await inside("steam_api.dll");
  test("a original volta quando pedida ou quando a DLL some, e a Medusa não insiste", () => {
    assert.ok(back.equals(valve(32)));
    assert.deepEqual([isAgain, isBack, isHealed], [false, true, true]);
    assert.ok(healed.equals(valve(32)));
    assert.match(recordOf("steam:10").problem, /sumiu da pasta/);
  });
  // A cópia falha no meio: o lugar guardado virou uma pasta.
  useGoldbergAgain("steam:10");
  removeDll(32);
  await fs.mkdir(path.join(process.env.MEDUSA_TESTE, "libre", "dll-mod", "steam_api.dll"));
  const isFailed = applyDll("steam:10", need);
  const safe = await inside("steam_api.dll");
  test("se a troca falha, a original continua no lugar", () => {
    assert.equal(isFailed, false);
    assert.ok(safe.equals(valve(32)));
    assert.match(recordOf("steam:10").problem, /não conseguiu colocar/);
  });
  await fs.rm(folder, { recursive: true, force: true });
  await fs.rm(process.env.MEDUSA_TESTE, { recursive: true, force: true });
}

{
  const read = (type, text, name) => readFormat(type, Buffer.isBuffer(text) ? text : Buffer.from(text), name);
  const done = (type, text) => read(type, text).filter((item) => item.unlockTime !== null).map((item) => [item.name, item.unlockTime]);
  const DATE = 1700000000;
  const HEX = "00f15365"; // a mesma data, em hexadecimal
  const codex = `[SteamAchievements]\r\nCount=2\r\n[ACH_1]\r\nAchieved=1\r\nCurProgress=0\r\nMaxProgress=0\r\nUnlockTime=${DATE}\r\n[ACH_2]\r\nAchieved=0\r\nCurProgress=12\r\nMaxProgress=20\r\nUnlockTime=0\r\n`;
  const one = [["ACH_1", DATE * 1000]];

  test("cada emulador é lido como antes", () => {
    assert.deepEqual(done(Cracker.codex, codex), one);
    assert.deepEqual(done(Cracker.rune, codex), one);
    assert.deepEqual(done(Cracker.onlineFix, `[ACH_1]\nachieved=true\ntimestamp=${DATE}\n[ACH_2]\nachieved=false\n`), one);
    assert.deepEqual(done(Cracker.onlineFix, "[ACH_1]\nAchieved=true\nTimeUnlocked=1700000\n"), [["ACH_1", 1700000000000]]);
    assert.deepEqual(done(Cracker.creamAPI, `[ACH_1]\nachieved=true\nunlocktime=${DATE}\n`), one);
    assert.deepEqual(done(Cracker.skidrow, `[Achievements]\nACH_1=1@0@0@${DATE}\nACH_2=0@0@0@0\n`), one);
    assert.deepEqual(done(Cracker.rld, `[Steam]\nx=1\n[ACH_1]\nState=01000000\nTime=${HEX}\n[ACH_2]\nState=00000000\nTime=00000000\n`), one);
    assert.deepEqual(done(Cracker._3dm, `[State]\nACH_1=0101\nACH_2=0000\n[Time]\nACH_1=${HEX}\n`), one);
    assert.deepEqual(done(Cracker.userstats, `[ACHIEVEMENTS]\n"ACH_1" = {unlocked = true, time = ${DATE}}\n"ACH_2" = {unlocked = false, time = 0}\n`), one);
    assert.deepEqual(done(Cracker.razor1911, `ACH_1 1 ${DATE}\nACH_2 0 0\n`), one);
    assert.deepEqual(done(Cracker.goldberg, JSON.stringify({ ACH_1: { earned: true, earned_time: DATE }, ACH_2: { earned: false, earned_time: 0 } })), one);
    assert.deepEqual(done(Cracker.empress, JSON.stringify([{ name: "ACH_1", earned: true, earned_time: DATE }])), one);
  });
  test("um pedaço estranho não derruba o arquivo", () => {
    const wide = Buffer.from(codex, "utf16le");
    for (const text of [wide, Buffer.concat([Buffer.from([255, 254]), wide]), Buffer.concat([Buffer.from([254, 255]), Buffer.from(wide).swap16()]), `; gerado hoje\r\nsolta=1\r\n${codex}`, `\uFEFF${codex}`])
      assert.deepEqual(done(Cracker.codex, text), one);
    assert.deepEqual(done(Cracker.onlineFix, `[ACH_1]\nAchieved=True\nTimeStamp=${DATE}\n`), one);
    assert.deepEqual(done(Cracker.rld, `[ACH_1]\nState=01000000\nTime=${HEX}\n[ACH_2]\nState=01000000\n[ACH_3]\nTime=${HEX}\n`), [...one, ["ACH_2", 0]]);
    assert.deepEqual(done(Cracker.goldberg, JSON.stringify([{ name: "ACH_1", displayName: "Um" }])), []);
    assert.deepEqual(read(Cracker.codex, ""), []);
  });
  test("SmartSteamEmu e RLE passam a ser lidos", () => {
    const item = (code, time, state) => { const data = Buffer.alloc(24); data.writeUInt32LE(code, 0); data.writeInt32LE(time, 8); data.writeInt32LE(state, 20); return data; };
    // 0xcbf43926 é o código conhecido de "123456789".
    const bin = Buffer.concat([Buffer.from([4, 0, 0, 0]), item(0xcbf43926, DATE, 1), item(7, 0, 0), item(8, DATE, 1), item(9, 0, 350)]);
    const list = read(Cracker.smartSteamEmu, bin, "stats.bin");
    assert.equal(list.length, 3);
    // O código 8 não é de nenhuma conquista do jogo: fica de fora.
    assert.deepEqual(namesFromCodes(list, ["123456789", "OUTRA"]), [{ name: "123456789", unlockTime: DATE * 1000 }]);
    assert.throws(() => read(Cracker.smartSteamEmu, bin.subarray(0, 40), "stats.bin"));
    assert.deepEqual(done(Cracker.smartSteamEmu, codex), one);
    assert.deepEqual(done(Cracker.rle, `[ACH_1]\nState=01000000\nTime=${HEX}\n`), one);
  });
  test("o progresso aparece, mas nunca desbloqueia", () => {
    assert.deepEqual(read(Cracker.codex, codex).map((item) => item.progress), [undefined, { value: 12, max: 20 }]);
    const full = read(Cracker.goldberg, JSON.stringify({ ACH_1: { earned: false, progress: 25, max_progress: 20 }, ACH_2: { earned: false, progress: 3 } }));
    assert.deepEqual(full, [{ name: "ACH_1", unlockTime: null, progress: { value: 20, max: 20 } }, { name: "ACH_2", unlockTime: null }]);
    assert.deepEqual(read(Cracker.rld, "[ACH_1]\nState=00000000\nCurProgress=05000000\nMaxProgress=0a000000\n")[0].progress, { value: 5, max: 10 });
  });
  const file = path.join(os.tmpdir(), `medusa-${process.pid}-achievements.json`);
  await fs.writeFile(file, "{ quebrado");
  const broken = parseAchievementFile(file, Cracker.goldberg);
  const wasUnreadable = isUnreadable(file);
  await fs.writeFile(file, JSON.stringify({ ACH_1: { earned: true, earned_time: DATE } }));
  const fixed = parseAchievementFile(file, Cracker.goldberg);
  const isStill = isUnreadable(file);
  await fs.rm(file);
  test("arquivo que não dá para entender é avisado, e deixa de ser quando volta ao normal", () => {
    assert.deepEqual([broken.length, wasUnreadable, fixed.length, isStill], [0, true, 1, false]);
  });
}

{
  // As mensagens abaixo têm o formato que a DLL original da GOG (1.152.8) usou nos testes.
  const pack = (type, body, request) => {
    const header = Buffer.from([8, 1, 16, type, 24, body.length, 32, request]);
    return Buffer.concat([Buffer.from([0, header.length]), header, body]);
  };
  const text = (id, value) => Buffer.concat([Buffer.from([(id << 3) | 2, value.length]), Buffer.from(value)]);
  const unlockBody = (id, time) => {
    const body = Buffer.alloc(14);
    body[0] = 9; body.writeBigUInt64LE(BigInt(id), 1);
    body[9] = 21; body.writeUInt32LE(time, 10);
    return body;
  };
  const asked = [], unlocked = [];
  const answer = galaxyTalk(async (clientId) => {
    asked.push(clientId);
    return clientId !== "50" ? null : {
      userName: "Medusa",
      achievements: async () => [
        { name: "ACH_1", displayName: "Um", description: "ação", unlockTime: null },
        { name: "ACH_2", displayName: "Dois", description: "", unlockTime: T },
      ],
      unlock: (name, time) => unlocked.push([name, time]),
    };
  });
  const all = Buffer.concat([pack(3, text(1, "50"), 7), pack(23, Buffer.alloc(0), 8), pack(25, unlockBody(1000, 1700000000), 9), pack(25, unlockBody(5000, 1700000000), 10), pack(31, Buffer.alloc(0), 11)]);
  // Um byte por vez: a rede pode entregar em pedaços de qualquer tamanho.
  const reader = new GalaxyReader();
  const messages = [...all].flatMap((byte) => reader.push(Buffer.from([byte])));
  const replies = [];
  for (const message of messages) replies.push(await answer(message));
  const heads = new GalaxyReader().push(Buffer.concat(replies));
  const refused = await galaxyTalk(async () => null)(messages[0]);
  const early = await galaxyTalk(async () => null)(messages[2]);
  test("GOG: o jogo entra sem conta, recebe a lista e só a conquista que ele avisa é registrada", () => {
    assert.deepEqual(messages.map(({ type, request }) => [type, request]), [[3, 7], [23, 8], [25, 9], [25, 10], [31, 11]]);
    assert.deepEqual(asked, ["50"]);
    assert.deepEqual(heads.map(({ type }) => type), [4, 24, 26, 26, 32]);
    // O campo 1 da entrada é o código de uma conta: nunca é enviado.
    assert.equal(heads[0].body[0], 16);
    for (const name of ["ACH_1", "ACH_2", "ação"]) assert.ok(heads[1].body.includes(name));
    assert.deepEqual(unlocked, [["ACH_1", 1700000000000]]);
    assert.equal(new GalaxyReader().push(refused)[0].body.length, 0);
    assert.equal(new GalaxyReader().push(early)[0].body.length, 0);
  });
  test("GOG: mensagem estranha é recusada, sem travar", () => {
    assert.throws(() => new GalaxyReader().push(Buffer.from([0, 2, 0xff, 0xff])));
    assert.throws(() => new GalaxyReader().push(Buffer.from([0, 9, 8, 1, 16, 3, 24, 0xff, 0xff, 0xff, 0x7f])));
  });
  test("GOG: o número diz de que jogo é; na dúvida entre dois, de nenhum", () => {
    const a = { clientId: "1" }, b = { clientId: null }, c = { clientId: null };
    assert.equal(ownerOf([a, b], "1"), a);
    assert.equal(ownerOf([a, b], "9"), b);
    assert.equal(ownerOf([a], "9"), null);
    assert.equal(ownerOf([a, b, c], "9"), null);
  });
  test("emuladores da GOG e conquistas secretas da cópia da Steam são lidos", () => {
    const read = (type, data) => readFormat(type, Buffer.from(typeof data === "string" ? data : JSON.stringify(data)));
    assert.deepEqual(read(Cracker.universeLan, "[A]\nDescription=\nUnlocked=true\nUnlockTime=1700000000\n[B]\nUnlocked=false\nUnlockTime=0\n"),
      [{ name: "A", unlockTime: 1700000000000 }, { name: "B", unlockTime: null }]);
    assert.deepEqual(read(Cracker.nemirtingasGalaxy, { A: { unlock_time: 1700000000 }, B: { unlock_time: -1 }, C: {} }),
      [{ name: "A", unlockTime: 1700000000000 }, { name: "B", unlockTime: null }]);
    const item = (strID, bAchieved = true) => ({ strID, bAchieved, rtUnlocked: 1700000000 });
    const steam = [["achievements", { data: { vecHighlight: [item("A")], vecAchievedHidden: [item("A"), item("SECRETA")], vecUnachieved: [item("C", false)] } }]];
    assert.deepEqual(read(Cracker.Steam, steam).map(({ name }) => name).sort(), ["A", "SECRETA"]);
  });

  const folder = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-gog-"));
  const inspect = async (dll) => {
    await fs.writeFile(path.join(folder, "jogo.exe"), "x");
    await fs.writeFile(path.join(folder, "Galaxy64.dll"), dll);
    await fs.writeFile(path.join(folder, "goggame-1.info"), JSON.stringify({ gameId: "1", clientId: 50 }));
    return inspectInstall({ shop: "steam", objectId: "10", executablePath: path.join(folder, "jogo.exe") }, true);
  };
  const official = await inspect("GOG Galaxy Library");
  const emulated = await inspect("UniverseLAN Client, com outro tamanho");
  await fs.rm(folder, { recursive: true, force: true });
  test("GOG: a DLL dela é diferenciada da de um emulador", () => {
    assert.deepEqual([official.galaxySdk, official.galaxyEmulator, official.gog.clientId], [true, null, "50"]);
    assert.deepEqual([emulated.galaxyEmulator, emulated.emulators], ["UniverseLAN", ["UniverseLAN"]]);
  });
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
