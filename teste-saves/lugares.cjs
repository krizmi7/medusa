// Sorteia instalações e pastas de save de mentira e grava onde o localizador antigo acha os saves. O teste em Rust compara.
//   node lugares.cjs <pasta libre> <pasta de trabalho> <quantas> <semente>
const fs = require("node:fs"), path = require("node:path");
const [libre, raiz, quantas, semente] = [process.argv[2], process.argv[3], +process.argv[4], +(process.argv[5] || 1)];
const loc = require(path.join(libre, "save-locator.cjs")), wine = require(path.join(libre, "wine-space.cjs"));
let s = semente;
const sorte = (n) => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return Math.floor((s / 4294967296) * n); };
const um = (l) => l[sorte(l.length)];
const TITULOS = ["Hollow Knight", "Hollow Knight: Silksong", "Silent Hill", "Silent Hill 2", "Resident Evil 2", "Pokémon Édição", "DARK SOULS™ III", "Black Souls", "Celeste", "NieR:Automata", "The Witcher 3 Wild Hunt", "Um"];
const PASTAS = ["Hollow Knight", "Hollow Knight Silksong", "SilentHill2", "Silent Hill 2 Enhanced Edition", "Silent Hill", "RE2", "Resident Evil 2", "Pokemon Edicao", "DarkSoulsIII", "DARK SOULS III", "BLACK_SOULS", "Celeste", "Black Souls Remastered V 0.6.7h PT-BR", "NieR Automata", "The Witcher 3", "Cache", "Unity", "Team Cherry", "Microsoft", "10", "367520", "Saves", "remote", "profile"];
const NOMES = ["save1.sav", "user1.dat", "Player.log", "config.ini", "settings.json", "slot_01.es3", "progress.bin", "jogo.exe", "dados.pak", "Save01.rvdata2", "file1.rpgsave", "global.rmmzsave", "autosave.xml", "leia.txt", "GameUserSettings.ini", "x.tmp", "1.save", "steam_autocloud.vdf"];
const por = (f, t = "x") => { fs.mkdirSync(path.dirname(f), { recursive: true }); if (!fs.existsSync(f)) fs.writeFileSync(f, t); };
const casos = [];
const cortar = (r, m) => r && { source: r.source, engine: r.engine ?? null, reason: r.reason.replaceAll(m, "@"), specs: r.specs.map((x) => [x.dir.replace(m, "@"), x.pattern]), files: r.files.map((f) => f.path.replace(m, "@")), globs: loc.toLudusaviGlobs(r.specs).map((g) => g.replace(m, "@")) };
for (let n = 0; n < quantas; n++) {
  const mundo = path.join(raiz, "lugares", String(n));
  fs.rmSync(mundo, { recursive: true, force: true });
  const prefixo = path.join(mundo, "prefixo"), roots = wine.wineRoots(prefixo);
  for (const r of ["roaming", "local", "low", "documents"]) fs.mkdirSync(roots[r], { recursive: true });
  const title = um(TITULOS), dir = path.join(mundo, "Jogos", um([...PASTAS, "Jogo (v1.2) [Repack]", "Silent.Hill.2-GOG", "Resident Evil 2 Deluxe Edition"]));
  let exe = path.join(dir, um(["Game.exe", "jogo-Win64-Shipping.exe", "Hollow Knight.exe", "SilentHill2_x64.exe", "DarkSoulsIII.exe", "re2.exe"]));
  const tipo = sorte(12);
  if (tipo === 0) { por(path.join(dir, "Game.ini")); por(path.join(dir, um(["Game.rgss3a", "Game.rgss2a", "Game.rgssad", "Data/Scripts.rxdata", "nada"]))); if (sorte(2)) por(path.join(dir, "Save01.rvdata2")); if (sorte(3) === 0) por(path.join(dir, "Slots/Save02.rvdata2")); }
  if (tipo === 1) { por(path.join(dir, "www/js/rpg_core.js")); if (sorte(2)) por(path.join(dir, "www/save/file1.rpgsave")); }
  if (tipo === 2) { por(path.join(dir, um(["js/rmmz_core.js", "save/file1.rmmzsave"]))); }
  if (tipo === 3) { fs.mkdirSync(path.join(dir, "renpy"), { recursive: true }); por(path.join(dir, "game/options.rpy"), um(['define config.save_directory = "Celeste-12345"', "nada"])); if (sorte(2)) por(path.join(roots.roaming, "RenPy", um(["Celeste-12345", "Silent Hill-99"]), "1.save")); }
  if (tipo === 4) { por(path.join(dir, um(["Game_Data", "Outro_Data"]), "app.info"), um(["Team Cherry\nHollow Knight\n", "Só uma linha", "Empresa\r\nCeleste"])); if (sorte(2)) por(path.join(roots.low, "Team Cherry/Hollow Knight/user1.dat")); }
  if (tipo === 5) { const p = um(["Projeto", "BendGame"]); if (sorte(2)) exe = path.join(dir, p, "Binaries/Win64", p + "-Win64-Shipping.exe"); else por(path.join(dir, p, "Binaries/x")); if (sorte(2)) por(path.join(um([roots.local, dir]), p, "Saved/SaveGames/slot1.sav")); if (sorte(2)) por(path.join(roots.local, p, "Saved/Config/WindowsNoEditor/GameUserSettings.ini")); }
  if (tipo === 6) { por(path.join(dir, "data.win")); if (sorte(2)) por(path.join(roots.local, um(["Game", "Celeste", "SilentHill2_x64"]), "save1.sav")); }
  if (tipo === 7) { por(path.join(dir, "jogo.pck")); if (sorte(2)) por(path.join(roots.roaming, "Godot/app_userdata", um(PASTAS), "save.dat")); }
  por(exe);
  if (sorte(3) === 0) por(path.join(dir, "steam_settings/local_save.txt"), um(["", "meus", "../fora"]));
  const appIds = um([["367520"], ["10"], [], ["10", "367520"]]);
  if (sorte(3) === 0) { const e = wine.emulatorSaveFolders(["10", "367520"], roots); por(path.join(um([...e, path.join(dir, "goldbergsave/10/remote"), path.join(dir, "meus/367520/remote")]), um(NOMES))); }
  const lugares = [roots.savedGames, path.join(roots.documents, "My Games"), roots.documents, roots.roaming, roots.local, roots.low, roots.publicDocuments, roots.programData, dir];
  const agora = Date.now(), novos = [];
  for (let k = sorte(9); k > 0; k--) {
    const f = path.join(um(lugares), ...Array.from({ length: sorte(4) }, () => um(PASTAS)), um(NOMES));
    por(f);
    if (sorte(2)) { const t = agora - 86400000 * (1 + sorte(9)); fs.utimesSync(f, t / 1000, t / 1000); }
  }
  // O que existia antes da partida fica com data velha, menos o que ela "gravou".
  const game = { title, executablePath: exe, appIds };
  const caso = { n, title, exe: exe.replace(mundo, "@"), appIds, desde: agora - 60000, ate: Date.now() + 60000 };
  caso.nomes = loc.nameKeys(game);
  caso.detecta = cortar(loc.detectSaveLocation(game, roots), mundo) ?? null;
  caso.partida = cortar(loc.learnFromSession(game, { since: caso.desde, until: caso.ate, roots }), mundo) ?? null;
  caso.refina = [dir, path.dirname(dir), path.join(roots.roaming, "Celeste")].map((d) => [d.replace(mundo, "@"), cortar(loc.refineUserFolder(d, game, roots), mundo) ?? null]);
  casos.push(caso);
}
fs.writeFileSync(path.join(raiz, "lugares.json"), JSON.stringify(casos));
const conta = {};
for (const c of casos) for (const q of ["detecta", "partida"]) { const k = q + " " + (c[q] ? c[q].source + " " + (c[q].engine ?? "") + (c[q].files.length ? "" : " (vazio)") : "nada"); conta[k] = (conta[k] ?? 0) + 1; }
console.log(conta);
