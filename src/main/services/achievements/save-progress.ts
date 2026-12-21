/**
 * Medusa — conquistas comprovadas pelo progresso salvo do jogo.
 *
 * Alguns jogos não informam conquistas a nenhum serviço na versão instalada (ex.: o Cuphead
 * da GOG de 2017 usa uma "DummyOnlineInterface" que só escreve "UNLOCKED: <chave>" no log
 * e descarta a conquista). Para esses, o Medusa lê o save do próprio jogo (somente leitura)
 * e aplica as MESMAS regras que o jogo usa para desbloquear — extraídas do código do jogo —
 * com as mesmas chaves da Steam, então o esquema (nomes, ícones, % global) é o de sempre.
 *
 * Conquistas que dependem de algo que o save não guarda (ex.: "terminar uma fase sem tomar
 * dano") não podem ser comprovadas assim e ficam de fora — o diagnóstico mostra quantas.
 */
import fs from "node:fs";
import path from "node:path";
import type { Game, UnlockedAchievement } from "@types";
import { SystemPath } from "../system-path";
import { Wine } from "../wine";
import type { InstallInfo } from "./game-identity";
import { provenAchievements, readSaveState, saveSlots, type Evidence } from "./black-souls";
import { ensureLocalConfig, getLocalConfig, getLocalConfigAny, readRegistryKey, refreshLocalConfig, scanRecords } from "./local-achievements";
import { provenBy, readSave, type AutoEvidence } from "./rpgmaker-auto";
import { scanFile } from "./game-records";
import { installSaveFiles } from "../save-playtime";

export interface SaveFile {
  path: string;
  mtimeMs: number;
  /** Conteúdo como texto UTF-8 (saves em JSON). */
  text: string;
  /** Conteúdo bruto (saves binários, ex.: Marshal do RPG Maker). */
  data: Buffer;
}

type ProviderGame = Pick<Game, "objectId" | "shop" | "winePrefixPath" | "executablePath">;
type MatchGame = Pick<Game, "objectId" | "shop"> & Partial<Pick<Game, "executablePath" | "title">>;

export interface SaveProgressProvider {
  id: string;
  /** Nome mostrado no diagnóstico. */
  label: string;
  matches(game: MatchGame, info: InstallInfo): boolean;
  /** Caminhos possíveis dos saves (existentes ou não). */
  saveFiles(game: ProviderGame): string[];
  /** Chaves (iguais às da Steam) que o save consegue comprovar. */
  detectable: string[] | ((game: ProviderGame) => string[]);
  /** Conquistas comprovadas pelos saves lidos (união de todos os slots). */
  evaluate(files: SaveFile[], game: ProviderGame): UnlockedAchievement[];
  /** O save está completo/legível? (o jogo pode estar gravando neste instante). */
  isReadable(file: SaveFile): boolean;
  /** Atualiza as regras se o jogo ou o Medusa mudaram; true = os saves precisam ser relidos. */
  refresh?(game: ProviderGame): boolean;
  /** Algo além dos arquivos que muda quando o progresso muda (ex.: registro do Windows). */
  extraSignature?(game: ProviderGame): string;
}

export const detectableKeys = (provider: SaveProgressProvider, game: ProviderGame) =>
  typeof provider.detectable === "function" ? provider.detectable(game) : provider.detectable;

const roamingAppData = (game: Pick<Game, "objectId" | "winePrefixPath">) => {
  if (process.platform === "win32") return [SystemPath.getPath("appData")];
  const prefix = Wine.getEffectivePrefixPath(game.winePrefixPath, game.objectId);
  if (!prefix) return [];
  const user = SystemPath.getPath("home").split("/").pop() || "";
  return [user, "steamuser"].map((name) => path.join(prefix, "drive_c", "users", name, "AppData", "Roaming"));
};

// ---------------------------------------------------------------------------------------------
// Cuphead (AppID 268910). Valores dos enums Levels/Grade/Super/Level.Mode e listas de fases
// tirados do Assembly-CSharp.dll do jogo (Level.zHack_OnWin, PlayerCoinManager.RegisterCoin,
// MausoleumLevel.OnWin, PlayerStatsManager.OnParry).
// ---------------------------------------------------------------------------------------------

const CUPHEAD = {
  world1: [6, 1450863107, 1449745424, 1450266910, 7],
  world2: [1451300935, 1456125457, 1460200177, 1432722919, 1428495827],
  world3: [1429976377, 2, 1456740288, 1430652919, 1452935394, 1446558823, 5],
  world4: [1465296077, 1466688317],
  platforming: [1464969490, 1464969491, 1499704951, 1496818712, 1464969492, 1464969493],
  dicePalaceMain: 1465296077,
  devil: 1466688317,
  supers: [1456815409, 1467617939, 1495012282],
  gradeAMinus: 9,
  gradeS: 12,
  gradePacifist: 13,
  modeHard: 2,
  totalCoins: 40,
};

interface CupheadLevel {
  levelID: number;
  completed?: boolean;
  grade?: number;
  difficultyBeaten?: number;
}

interface CupheadSave {
  levelDataManager?: { levelObjects?: CupheadLevel[] };
  coinManager?: {
    coins?: { collected?: boolean }[];
    LevelsAndCoins?: ({ level: number } & Record<string, unknown>)[];
  };
  inventories?: Record<string, { _supers?: number[] } | number>;
  statictics?: Record<string, { numParriesInRow?: number } | number>;
}

function cupheadUnlocks(save: CupheadSave): string[] {
  const levels = new Map<number, CupheadLevel>();
  for (const level of save.levelDataManager?.levelObjects ?? []) levels.set(level.levelID, level);
  const done = (id: number) => levels.get(id)?.completed === true;
  const allDone = (ids: number[]) => ids.every(done);
  const allGrade = (ids: number[], min: number) => ids.every((id) => done(id) && (levels.get(id)?.grade ?? -1) >= min);
  const allDifficulty = (ids: number[], min: number) =>
    ids.every((id) => done(id) && (levels.get(id)?.difficultyBeaten ?? -1) >= min);
  const worlds = [CUPHEAD.world1, CUPHEAD.world2, CUPHEAD.world3, CUPHEAD.world4];
  const bosses = worlds.flat();
  const keys: string[] = [];

  if (bosses.some(done)) keys.push("DefeatBoss");
  worlds.forEach((world, index) => {
    // "Complete"+"World4" do jogo de 2017 (Inferno) não é conquista; na Steam atual essa chave
    // pode ser a da ilha da DLC. Só as ilhas I–III.
    if (index < 3 && allDone(world)) keys.push(`CompleteWorld${index + 1}`);
    if (allGrade(world, CUPHEAD.gradeAMinus)) keys.push(`ARankWorld${index + 1}`);
  });
  if (allDifficulty(bosses, CUPHEAD.modeHard)) keys.push("NewGamePlus");
  if (allGrade(CUPHEAD.platforming, CUPHEAD.gradePacifist)) keys.push("PacifistRun");
  if (bosses.some((id) => done(id) && levels.get(id)?.grade === CUPHEAD.gradeS)) keys.push("SRank");
  if (done(CUPHEAD.dicePalaceMain)) keys.push("CompleteDicePalace");
  if (done(CUPHEAD.devil)) keys.push("CompleteDevil", "GoodEnding");

  const coins = save.coinManager?.coins ?? [];
  if (coins.filter((coin) => coin?.collected === true).length >= CUPHEAD.totalCoins) keys.push("FoundAllMoney");
  const levelCoins = save.coinManager?.LevelsAndCoins ?? [];
  if (
    levelCoins.some(
      (entry) =>
        CUPHEAD.platforming.includes(entry.level) &&
        [1, 2, 3, 4, 5].every((n) => entry[`Coin${n}Collected`] === true)
    )
  ) {
    keys.push("FoundAllLevelMoney");
  }

  for (const player of ["playerOne", "playerTwo"]) {
    const inventory = save.inventories?.[player];
    if (inventory && typeof inventory === "object" && CUPHEAD.supers.every((id) => inventory._supers?.includes(id))) {
      keys.push("UnlockedAllSupers");
    }
    const stats = save.statictics?.[player];
    if (stats && typeof stats === "object" && (stats.numParriesInRow ?? 0) >= 5) keys.push("ParryChain");
  }
  return [...new Set(keys)];
}

const cuphead: SaveProgressProvider = {
  id: "cuphead",
  label: "Arquivo de save",
  matches: (_game, info) =>
    info.appIds.includes("268910") ||
    (!!info.executable && path.basename(info.executable).toLowerCase() === "cuphead.exe"),
  saveFiles: (game) =>
    roamingAppData(game).flatMap((dir) =>
      [0, 1, 2].map((slot) => path.join(dir, "Cuphead", `cuphead_player_data_v1_slot_${slot}.sav`))
    ),
  detectable: [
    "DefeatBoss", "CompleteWorld1", "CompleteWorld2", "CompleteWorld3", "ARankWorld1", "ARankWorld2",
    "ARankWorld3", "ARankWorld4", "NewGamePlus", "PacifistRun", "SRank", "CompleteDicePalace", "CompleteDevil",
    "GoodEnding", "FoundAllMoney", "FoundAllLevelMoney", "UnlockedAllSupers", "ParryChain",
  ],
  isReadable({ text }) {
    try {
      JSON.parse(text);
      return true;
    } catch {
      return false;
    }
  },
  evaluate(files) {
    const first = new Map<string, number>();
    for (const file of files) {
      let save: CupheadSave;
      try {
        save = JSON.parse(file.text) as CupheadSave;
      } catch {
        continue; // save sendo gravado agora: a próxima leitura pega
      }
      for (const key of cupheadUnlocks(save)) {
        const known = first.get(key);
        if (known === undefined || file.mtimeMs < known) first.set(key, file.mtimeMs);
      }
    }
    return [...first].map(([name, unlockTime]) => ({ name, unlockTime: Math.round(unlockTime) }));
  },
};

// ---------------------------------------------------------------------------------------------
// BLACK SOULS (RPG Maker VX Ace). Ativa sozinho (sem botão): a análise dos dados instalados define
// quais conquistas o save comprova — ver black-souls.ts e ensureLocalConfig.
// ---------------------------------------------------------------------------------------------

const blackSouls: SaveProgressProvider = {
  id: "black-souls",
  label: "Arquivo de save",
  // Configuração suspensa também conta: a próxima leitura tenta refazer a análise sozinha.
  matches: (game) => ensureLocalConfig(game)?.provider === "black-souls",
  saveFiles: (game) => {
    const config = getLocalConfigAny(game);
    return config ? saveSlots(config.gameDir) : [];
  },
  detectable: (game) => Object.keys(getLocalConfig(game)?.evidence ?? {}),
  isReadable({ data }) {
    try {
      readSaveState(data);
      return true;
    } catch {
      return false;
    }
  },
  refresh: (game) => refreshLocalConfig(game).changed,
  evaluate(files, game) {
    // Jogo atualizado ou regras novas: refaz a análise antes de ler (sem análise válida, nada é marcado).
    const { config } = refreshLocalConfig(game);
    if (!config) return [];
    const first = new Map<string, number>();
    for (const file of files) {
      let state;
      try {
        state = readSaveState(file.data);
      } catch {
        continue; // save sendo gravado agora: a próxima leitura pega
      }
      for (const key of provenAchievements(state, config.evidence as Record<string, Evidence[]>)) {
        const known = first.get(key);
        if (known === undefined || file.mtimeMs < known) first.set(key, file.mtimeMs);
      }
    }
    return [...first].map(([name, unlockTime]) => ({ name, unlockTime: Math.round(unlockTime) }));
  },
};

// ---------------------------------------------------------------------------------------------
// Qualquer RPG Maker (XP, VX, VX Ace, MV, MZ): conquistas da Steam ligadas aos dados do jogo pela
// descrição (rpgmaker-auto.ts). Ativa sozinho (ensureAutoConfig); aqui só lê os saves.
// ---------------------------------------------------------------------------------------------

const rpgMaker: SaveProgressProvider = {
  id: "rpgmaker",
  label: "Arquivo de save (RPG Maker)",
  matches: (game) => getLocalConfig(game)?.provider === "rpgmaker",
  saveFiles: (game) => {
    const config = getLocalConfigAny(game);
    // global/config do MV/MZ não são partidas (sem interruptores): ficariam "ilegíveis" e relidos sem parar.
    return config ? installSaveFiles(path.join(config.gameDir, "Game.exe")).filter((file) => !/(global|config)\.(rpgsave|rmmzsave)$/i.test(file)) : [];
  },
  detectable: (game) => Object.keys(getLocalConfig(game)?.evidence ?? {}),
  isReadable({ path: file, data }) {
    try {
      readSave(file, data);
      return true;
    } catch {
      return false;
    }
  },
  refresh: (game) => refreshLocalConfig(game).changed,
  evaluate(files, game) {
    const { config } = refreshLocalConfig(game);
    if (!config || config.provider !== "rpgmaker") return [];
    const first = new Map<string, number>();
    for (const file of files) {
      let state;
      try {
        state = readSave(file.path, file.data);
      } catch {
        continue; // save sendo gravado agora: a próxima leitura pega
      }
      for (const key of provenBy(state, config.evidence as Record<string, AutoEvidence[]>)) {
        const known = first.get(key);
        if (known === undefined || file.mtimeMs < known) first.set(key, file.mtimeMs);
      }
    }
    return [...first].map(([name, unlockTime]) => ({ name, unlockTime: Math.round(unlockTime) }));
  },
};

// ---------------------------------------------------------------------------------------------
// Qualquer jogo que grave o próprio registro de conquistas (game-records.ts): Ren'Py (persistent),
// Unity (PlayerPrefs no registro), JSON/INI/XML. Ativa sozinho (ensureRecordConfig).
// ---------------------------------------------------------------------------------------------

const recordFiles = (game: ProviderGame) => {
  const record = getLocalConfig(game)?.record;
  if (!record) return [];
  const files = new Set(record.files);
  // Arquivos novos nas mesmas pastas (um slot novo, por exemplo).
  for (const folder of record.folders.slice(0, 8)) {
    try {
      for (const entry of fs.readdirSync(folder, { withFileTypes: true })) if (entry.isFile()) files.add(path.join(folder, entry.name));
    } catch { /* pasta sumiu */ }
  }
  return [...files].slice(0, 400);
};
// O registro do Windows é lido no máximo a cada 10 s (a checagem do jogo aberto roda a cada 2 s).
const registryCache = new Map<string, { at: number; text: string }>();
const registryCached = (key: string) => {
  const hit = registryCache.get(key);
  if (hit && Date.now() - hit.at < 10_000) return hit.text;
  const text = readRegistryKey(key) ?? "";
  registryCache.set(key, { at: Date.now(), text });
  return text;
};
const gameRecord: SaveProgressProvider = {
  id: "game-record",
  label: "Registro de conquistas do próprio jogo",
  matches: (game) => getLocalConfig(game)?.provider === "game-record",
  saveFiles: recordFiles,
  // O próprio jogo registra as conquistas dele: qualquer uma da lista pode aparecer ali.
  detectable: (game) => getLocalConfig(game)?.record?.names ?? getLocalConfig(game)?.record?.seen ?? [],
  isReadable: () => true,
  extraSignature: (game) => (getLocalConfig(game)?.record?.registry ?? []).map((key) => registryCached(key)).join("|"),
  evaluate(files, game) {
    const record = getLocalConfig(game)?.record;
    if (!record) return [];
    // Todos os nomes da Steam: uma conquista feita depois da ativação também precisa ser vista.
    const names = record.names ?? record.seen;
    const out: UnlockedAchievement[] = [];
    const inRegistry = scanRecords([], record.registry, names);
    for (const [name] of inRegistry.unlocked) out.push({ name, unlockTime: Date.now() });
    for (const file of files) {
      if (file.data.length > 16 * 1024 * 1024) continue;
      const scan = scanFile(file.path, file.data, names);
      for (const [name] of scan.unlocked) if (!out.some((item) => item.name === name)) out.push({ name, unlockTime: Math.round(file.mtimeMs) });
    }
    return out;
  },
};

export const SAVE_PROGRESS_PROVIDERS: SaveProgressProvider[] = [cuphead, blackSouls, rpgMaker, gameRecord];

export function findSaveProvider(game: MatchGame, info: InstallInfo) {
  return SAVE_PROGRESS_PROVIDERS.find((provider) => provider.matches(game, info)) ?? null;
}

/** Lê os saves existentes do provedor (sem travar: arquivos ilegíveis são ignorados). */
export function readSaveFiles(provider: SaveProgressProvider, game: ProviderGame) {
  const files: SaveFile[] = [];
  for (const file of provider.saveFiles(game)) {
    try {
      const stat = fs.statSync(file);
      if (!stat.isFile()) continue;
      const data = fs.readFileSync(file);
      files.push({ path: file, mtimeMs: stat.mtimeMs, data, text: data.toString("utf8").replace(/^﻿/, "") });
    } catch {
      /* slot inexistente */
    }
  }
  return files;
}

/** Assinatura barata dos saves (caminho + data) para saber se algo mudou. */
export function saveSignature(provider: SaveProgressProvider, game: ProviderGame) {
  const parts: string[] = [];
  for (const file of provider.saveFiles(game)) {
    try {
      const stat = fs.statSync(file);
      parts.push(`${file}:${stat.mtimeMs}:${stat.size}`);
    } catch {
      /* slot inexistente */
    }
  }
  if (provider.extraSignature) parts.push(provider.extraSignature(game));
  return parts.join("|");
}
