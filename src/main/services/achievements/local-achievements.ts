/**
 * Medusa — configuração das CONQUISTAS LOCAIS para jogos sem suporte nativo.
 *
 * "Conquista local do Medusa" = o Medusa comprova o feito lendo dados que o próprio jogo grava
 * (save), com regras verificadas nos dados do jogo instalado. Não é uma conquista da Steam (nada é
 * enviado a conta nenhuma) nem passa pelo Goldberg.
 *
 * Começa sozinho, sem botão: quando o Medusa vê um jogo que sabe ler (hoje o BLACK SOULS), analisa
 * os dados instalados e, se a versão bater com as regras, passa a conferir o save (`ensureLocalConfig`).
 * A configuração fica em <dados>/libre/conquistas-locais.json; se os dados do jogo mudarem
 * (atualização), a análise é refeita sozinha; se a nova versão não for reconhecida, nada é marcado.
 */
import fs from "node:fs";
import path from "node:path";
import { app } from "electron";
import type { Game } from "@types";
import { achievementsLogger } from "../logger";
import { forgetInstallInfo, inspectInstall } from "./game-identity";
import { fetchSteamSchema, resolveSteamAppId } from "./achievement-schema";
import { scanFile, scanPlayerPrefs, type RecordScan } from "./game-records";
import { execFileSync } from "node:child_process";
import { analyzeRpgMaker, dataFingerprintOf, detectEngine, type AutoEvidence } from "./rpgmaker-auto";
import {
  analyzeBlackSouls,
  BLACK_SOULS_STEAM_APPID,
  dataFingerprint,
  isRgss3Game,
  saveSlots,
  type Evidence,
} from "./black-souls";

/** Versão das regras da análise: ao melhorar o algoritmo, as configurações antigas são refeitas sozinhas. */
export const LOCAL_RULES_VERSION = 2;

export interface LocalConfig {
  /**
   * black-souls = regras do BLACK SOULS; rpgmaker = qualquer RPG Maker, ligado pela Steam (rpgmaker-auto.ts);
   * game-record = o próprio jogo grava as conquistas (Ren'Py, Unity PlayerPrefs, JSON/INI/XML) (game-records.ts).
   */
  provider: "black-souls" | "rpgmaker" | "game-record";
  /** game-record: onde o jogo grava o registro e quais conquistas ele cita. */
  record?: { files: string[]; folders: string[]; registry: string[]; seen: string[]; names?: string[] };
  rules?: number;
  gameDir: string;
  fingerprint: string;
  evidence: Record<string, Evidence[] | AutoEvidence[]>;
  appId?: string;
  excluded: Record<string, string>;
  enabledAt: number;
  stale?: boolean;
}

export interface LocalSetupReport {
  enabled: boolean;
  title: string;
  /** O que o Medusa vai ler (somente leitura). */
  monitored: string[];
  detectable: string[];
  /** Agrupadas pelo motivo, em linguagem simples. */
  notDetectable: { reason: string; names: string[] }[];
  limitations: string[];
  /** Arquivos que faltam e precisam ser fornecidos pelo usuário antes de habilitar. */
  missing: string[];
  problems: string[];
}

type GameRef = Pick<Game, "shop" | "objectId">;
const key = (game: GameRef) => `${game.shop}:${game.objectId}`;
const file = () => path.join(app.getPath("userData"), "libre", "conquistas-locais.json");

let store: Record<string, LocalConfig> | null = null;
/** Versões do jogo (regras|impressão dos dados) já analisadas sem sucesso, para não repetir a análise. */
const failed = new Map<string, string>();
const notCandidate = new Map<string, string>();
/** Última conferência dos arquivos de dados de cada jogo. */
const fingerprintChecked = new Map<string, number>();
const FINGERPRINT_TTL = 60_000;
function load() {
  if (store) return store;
  try {
    store = JSON.parse(fs.readFileSync(file(), "utf8")) as Record<string, LocalConfig>;
  } catch {
    store = {};
  }
  return store;
}
function save() {
  fs.mkdirSync(path.dirname(file()), { recursive: true });
  const tmp = `${file()}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(load(), null, 2));
  fs.renameSync(tmp, file());
}

/** Configuração em uso (null se não configurado ou desatualizado). */
export function getLocalConfig(game: GameRef): LocalConfig | null {
  const config = load()[key(game)];
  return config && !config.stale ? config : null;
}
export function getLocalConfigAny(game: GameRef): LocalConfig | null {
  return load()[key(game)] ?? null;
}
/**
 * Mantém a configuração em dia sem o usuário precisar "analisar de novo": se o jogo foi atualizado
 * (arquivos de dados mudaram) ou as regras do Medusa melhoraram, a análise roda de novo sozinha.
 * Devolve `changed` quando as provas mudaram (os saves precisam ser relidos). Se a nova análise não
 * confirmar a versão do jogo, as conquistas locais ficam suspensas (nada é marcado por suposição).
 */
export function refreshLocalConfig(game: GameRef): { config: LocalConfig | null; changed: boolean } {
  const config = load()[key(game)];
  if (!config) return { config: null, changed: false };
  // A impressão lê data e tamanho de centenas de arquivos; com o jogo aberto isto roda a cada 2 s.
  const checked = fingerprintChecked.get(key(game));
  if (!config.stale && config.rules === LOCAL_RULES_VERSION && checked !== undefined && Date.now() - checked < FINGERPRINT_TTL) {
    return { config, changed: false };
  }
  fingerprintChecked.set(key(game), Date.now());
  // Registro do próprio jogo: não depende dos dados instalados.
  if (config.provider === "game-record") return { config: config.stale ? null : config, changed: false };
  // Qualquer RPG Maker: dados mudaram → suspende e a análise é refeita em segundo plano (ensureAutoConfig).
  if (config.provider === "rpgmaker") {
    const now = dataFingerprintOf(config.gameDir);
    if (!config.stale && config.rules === LOCAL_RULES_VERSION && now === config.fingerprint) return { config, changed: false };
    if (!config.stale) markLocalConfigStale(game);
    return { config: null, changed: false };
  }
  const fingerprint = dataFingerprint(config.gameDir);
  if (!config.stale && config.rules === LOCAL_RULES_VERSION && fingerprint === config.fingerprint) {
    return { config, changed: false };
  }
  // Mesma versão já analisada sem sucesso: não refaz a análise a cada checagem.
  if (failed.get(key(game)) === `${LOCAL_RULES_VERSION}|${fingerprint}`) return { config: null, changed: false };
  const analysis = analyzeBlackSouls(config.gameDir);
  if (!analysis.engine || !analysis.versionMatches || !Object.keys(analysis.evidence).length) {
    failed.set(key(game), `${LOCAL_RULES_VERSION}|${fingerprint}`);
    if (!config.stale) markLocalConfigStale(game);
    return { config: null, changed: false };
  }
  const before = JSON.stringify(config.evidence);
  Object.assign(config, {
    fingerprint: analysis.fingerprint,
    evidence: analysis.evidence,
    excluded: analysis.excluded,
    rules: LOCAL_RULES_VERSION,
    stale: false,
  });
  try {
    save();
  } catch {
    /* fica em memória até a próxima gravação */
  }
  const changed = before !== JSON.stringify(analysis.evidence);
  if (changed) achievementsLogger.log("Conquistas locais: regras atualizadas", key(game), Object.keys(analysis.evidence).length, "detectáveis");
  return { config, changed };
}

export function markLocalConfigStale(game: GameRef) {
  const config = load()[key(game)];
  if (!config || config.stale) return;
  config.stale = true;
  achievementsLogger.warn("Conquistas locais: dados do jogo mudaram, configuração suspensa", key(game));
  try {
    save();
  } catch {
    /* fica só em memória */
  }
}
export function removeLocalConfig(game: GameRef) {
  delete load()[key(game)];
  save();
}

const gameDirOf = (game: Pick<Game, "shop" | "objectId" | "executablePath">) => {
  const exe = inspectInstall(game).executable ?? game.executablePath;
  return exe ? path.dirname(exe) : null;
};

/** O jogo é um que o Medusa sabe ler pelo save? */
export function localSetupCandidate(game: Pick<Game, "shop" | "objectId" | "executablePath" | "title">) {
  const dir = gameDirOf(game);
  if (!dir) return null;
  const info = inspectInstall(game);
  const ini = (() => {
    try {
      return fs.readFileSync(path.join(dir, "Game.ini"), "utf8");
    } catch {
      return "";
    }
  })();
  const isBlackSouls =
    info.appIds.includes(BLACK_SOULS_STEAM_APPID) ||
    (game.shop === "steam" && game.objectId === BLACK_SOULS_STEAM_APPID) ||
    /^\s*title\s*=\s*BLACK SOULS\s*$/im.test(ini) ||
    /black\s*souls(?!\s*(?:ii|2|iii|3)\b)/i.test(game.title ?? "");
  if (isBlackSouls && isRgss3Game(dir)) return { provider: "black-souls" as const, label: "BLACK SOULS (RPG Maker VX Ace)", gameDir: dir };
  return null;
}

/** Analisa a instalação e, se houver provas confiáveis, habilita as conquistas locais. */
export async function setupLocalAchievements(
  game: Pick<Game, "shop" | "objectId" | "executablePath" | "title">,
  schemaNames: Map<string, string>
): Promise<LocalSetupReport> {
  forgetInstallInfo();
  const report: LocalSetupReport = {
    enabled: false,
    title: game.title,
    monitored: [],
    detectable: [],
    notDetectable: [],
    limitations: [],
    missing: [],
    problems: [],
  };
  const candidate = localSetupCandidate(game);
  if (!candidate) {
    report.problems.push("O Medusa ainda não sabe ler o save deste jogo.");
    return report;
  }
  const analysis = analyzeBlackSouls(candidate.gameDir);
  report.problems.push(...analysis.problems);
  if (analysis.mismatches.length) achievementsLogger.warn("Conquistas locais: versão diferente", analysis.mismatches.slice(0, 5));
  for (const required of ["Game.ini", path.join("Data", "Troops.rvdata2"), path.join("Data", "CommonEvents.rvdata2")]) {
    if (!fs.existsSync(path.join(candidate.gameDir, required))) report.missing.push(path.join(candidate.gameDir, required));
  }
  const label = (api: string) => schemaNames.get(api.toUpperCase()) ?? api;
  report.detectable = Object.keys(analysis.evidence).map(label);
  const groups = new Map<string, string[]>();
  for (const [api, reason] of Object.entries(analysis.excluded)) groups.set(reason, [...(groups.get(reason) ?? []), label(api)]);
  report.notDetectable = [...groups].map(([reason, names]) => ({ reason, names }));
  report.monitored = [
    `${path.join(candidate.gameDir, "Save01.rvdata2")} … Save${String(saveSlots(candidate.gameDir).length).padStart(2, "0")}.rvdata2 (somente leitura: interruptores globais e locais do save)`,
    `${path.join(candidate.gameDir, "Data")} (lido na configuração para verificar as regras; se mudar, a configuração é suspensa)`,
  ];
  report.limitations = [];
  if (!analysis.engine || !analysis.versionMatches || Object.keys(analysis.evidence).length === 0 || report.missing.length) {
    return report;
  }
  load()[key(game)] = {
    provider: "black-souls",
    gameDir: candidate.gameDir,
    fingerprint: analysis.fingerprint,
    evidence: analysis.evidence,
    excluded: analysis.excluded,
    enabledAt: Date.now(),
    rules: LOCAL_RULES_VERSION,
  };
  save();
  report.enabled = true;
  achievementsLogger.log(
    "Conquistas locais habilitadas",
    game.title,
    `${report.detectable.length} detectáveis, ${Object.keys(analysis.excluded).length} não detectáveis`
  );
  return report;
}

/**
 * Qualquer jogo do RPG Maker (fora o BLACK SOULS, que tem regras próprias): liga as conquistas da Steam
 * do jogo aos dados instalados (rpgmaker-auto.ts) e, havendo prova possível, passa a conferir o save.
 * Sem botão: roda ao abrir a Medusa, ao identificar o jogo e ao fechá-lo. Barato quando nada mudou.
 */
const autoTried = new Map<string, string>();
export async function ensureAutoConfig(game: Pick<Game, "shop" | "objectId" | "executablePath" | "title"> & { libreSteamAppId?: string }) {
  const dir = gameDirOf(game);
  if (!dir) return null;
  // BLACK SOULS com as regras próprias reconhecidas: ficam elas. Se a versão não bateu (BLACK SOULS II,
  // por exemplo, que também tem esse nome), vale a ligação genérica.
  if (localSetupCandidate(game)) {
    const own = ensureLocalConfig(game);
    if (own?.provider === "black-souls" && !own.stale) return null;
  }
  const { engine, encrypted } = detectEngine(dir);
  if (!engine && !encrypted) return null;
  const appId = resolveSteamAppId(game);
  if (!appId) return null;
  const fingerprint = dataFingerprintOf(dir);
  const existing = load()[key(game)];
  if (existing?.provider === "rpgmaker" && !existing.stale && existing.rules === LOCAL_RULES_VERSION &&
    existing.fingerprint === fingerprint && existing.appId === appId && existing.gameDir === dir) return existing;
  const attempt = `${LOCAL_RULES_VERSION}|${appId}|${dir}|${fingerprint}`;
  if (autoTried.get(key(game)) === attempt) return null;
  const schema = await fetchSteamSchema(appId, "english").catch(() => null);
  if (!schema?.length) return null; // sem rede ou jogo sem conquistas: tenta de novo depois
  autoTried.set(key(game), attempt);
  const analysis = analyzeRpgMaker(dir, schema.map((item) => ({ name: item.name, displayName: item.displayName, description: item.description })));
  const detectable = Object.keys(analysis.evidence).length;
  if (!detectable) {
    if (existing?.provider === "rpgmaker" && !existing.stale) markLocalConfigStale(game);
    achievementsLogger.log("Conquistas pelo save (RPG Maker): nenhuma ligação segura", game.title, analysis.problems.join(" ") || `${schema.length} conquistas sem ligação nos dados`);
    return null;
  }
  const config: LocalConfig = {
    provider: "rpgmaker", gameDir: dir, fingerprint: analysis.fingerprint, evidence: analysis.evidence, excluded: analysis.excluded,
    enabledAt: existing?.enabledAt ?? Date.now(), rules: LOCAL_RULES_VERSION, appId,
  };
  load()[key(game)] = config;
  try {
    save();
  } catch { /* fica em memória */ }
  fingerprintChecked.delete(key(game));
  achievementsLogger.log("Conquistas pelo save (RPG Maker) ativadas sozinhas", game.title, `${detectable} de ${schema.length} comprováveis`);
  return config;
}

/**
 * Qualquer jogo: se o próprio jogo grava um registro de conquistas (com os nomes internos da Steam)
 * nos arquivos de save ou no registro do Windows (Unity), passa a ler esse registro. Sem botão.
 * `located` = arquivos e pastas de save que o localizador geral achou (manifesto, motor, sessão...).
 */
const recordTried = new Map<string, string>();
/** Quando a Medusa procurou o registro de cada jogo pela última vez (para não rodar a busca toda vez que abre). */
const checksFile = () => path.join(app.getPath("userData"), "libre", "registros-verificados.json");
let checks: Record<string, number> | null = null;
export function recordCheckedAt(game: GameRef): number {
  if (!checks) {
    try {
      checks = JSON.parse(fs.readFileSync(checksFile(), "utf8"));
    } catch {
      checks = {};
    }
  }
  return checks![key(game)] ?? 0;
}
export function markRecordChecked(game: GameRef) {
  recordCheckedAt(game);
  checks![key(game)] = Date.now();
  try {
    fs.mkdirSync(path.dirname(checksFile()), { recursive: true });
    fs.writeFileSync(checksFile(), JSON.stringify(checks));
  } catch { /* só em memória */ }
}
export async function ensureRecordConfig(
  game: Pick<Game, "shop" | "objectId" | "executablePath" | "title"> & { libreSteamAppId?: string },
  located: { files: string[]; folders: string[] },
  apiNames: string[]
) {
  const existing = load()[key(game)];
  if (existing && !existing.stale && existing.provider !== "game-record") return null;
  if (!apiNames.length) return null;
  const registry = process.platform === "win32" ? unityPrefsKeys(game) : [];
  const files = located.files.slice(0, 400);
  const attempt = [apiNames.length, ...files.map((file) => {
    try {
      const stat = fs.statSync(file);
      return `${file}:${stat.size}:${Math.round(stat.mtimeMs)}`;
    } catch {
      return file;
    }
  }), ...registry].join("|");
  if (recordTried.get(key(game)) === attempt) return existing?.provider === "game-record" && !existing.stale ? existing : null;
  recordTried.set(key(game), attempt);
  const scan = scanRecords(files, registry, apiNames);
  if (!scan.seen.size) {
    if (existing?.provider === "game-record" && !existing.stale) return existing; // arquivos mudaram de lugar: mantém o que já sabia
    return null;
  }
  const config: LocalConfig = {
    provider: "game-record", gameDir: gameDirOf(game) ?? "", fingerprint: "", evidence: {}, excluded: {},
    enabledAt: existing?.enabledAt ?? Date.now(), rules: LOCAL_RULES_VERSION,
    record: { files, folders: located.folders, registry, seen: [...scan.seen], names: apiNames },
  };
  const before = JSON.stringify(existing?.record ?? null);
  load()[key(game)] = config;
  try {
    save();
  } catch { /* fica em memória */ }
  if (before !== JSON.stringify(config.record)) {
    achievementsLogger.log("Conquistas gravadas pelo próprio jogo: registro achado", game.title, `${scan.seen.size} de ${apiNames.length} citadas`, [...new Set([...scan.unlocked.values()])].slice(0, 3));
  }
  return config;
}

/** Chave do registro onde um jogo Unity guarda PlayerPrefs (HKCU\Software\Empresa\Produto). */
export function unityPrefsKeys(game: Pick<Game, "shop" | "objectId" | "executablePath">): string[] {
  const exe = inspectInstall(game).executable ?? game.executablePath;
  if (!exe || !path.isAbsolute(exe)) return [];
  try {
    const [company, product] = fs.readFileSync(path.join(path.dirname(exe), path.basename(exe, path.extname(exe)) + "_Data", "app.info"), "utf8").split(/\r?\n/);
    return company?.trim() && product?.trim() ? [`HKCU\\Software\\${company.trim()}\\${product.trim()}`] : [];
  } catch {
    return [];
  }
}
export function readRegistryKey(key: string): string | null {
  try {
    return execFileSync("reg", ["query", key], { encoding: "utf8", windowsHide: true, timeout: 10_000, maxBuffer: 16 << 20 });
  } catch {
    return null;
  }
}
export function scanRecords(files: string[], registry: string[], apiNames: string[]): RecordScan {
  const result: RecordScan = { unlocked: new Map(), seen: new Set() };
  for (const file of files) {
    try {
      const stat = fs.statSync(file);
      if (stat.isFile() && stat.size <= 16 * 1024 * 1024) scanFile(file, fs.readFileSync(file), apiNames, result);
    } catch { /* sumiu ou em uso */ }
  }
  for (const reg of registry) {
    const text = readRegistryKey(reg);
    if (text) scanPlayerPrefs(text, apiNames, reg, result);
  }
  return result;
}

/**
 * Ativa sozinho as conquistas pelo save (sem botão): se o jogo é um que o Medusa sabe ler e ainda
 * não tem configuração, analisa os dados instalados agora. Só ativa quando a versão do jogo bate com
 * as regras (as conquistas continuam sendo liberadas apenas com prova no save). Barato depois da
 * primeira vez: uma versão que falhou não é analisada de novo até os dados do jogo mudarem.
 */
export function ensureLocalConfig(game: GameRef & Partial<Pick<Game, "executablePath" | "title">>): LocalConfig | null {
  const existing = load()[key(game)];
  if (existing) return existing;
  const ref = { ...game, executablePath: game.executablePath ?? null, title: game.title ?? "" } as Pick<
    Game,
    "shop" | "objectId" | "executablePath" | "title"
  >;
  // Jogos que não são do tipo que o Medusa lê: lembra (por executável/título) para não reler o Game.ini.
  const identity = `${ref.executablePath ?? ""}|${ref.title}`;
  if (notCandidate.get(key(game)) === identity) return null;
  const candidate = localSetupCandidate(ref);
  if (!candidate) {
    notCandidate.set(key(game), identity);
    return null;
  }
  const tried = `${LOCAL_RULES_VERSION}|${dataFingerprint(candidate.gameDir)}`;
  if (failed.get(key(game)) === tried) return null;
  const required = ["Game.ini", path.join("Data", "Troops.rvdata2"), path.join("Data", "CommonEvents.rvdata2")];
  const analysis = analyzeBlackSouls(candidate.gameDir);
  const missing = required.filter((item) => !fs.existsSync(path.join(candidate.gameDir, item)));
  if (!analysis.engine || !analysis.versionMatches || !Object.keys(analysis.evidence).length || missing.length) {
    failed.set(key(game), tried);
    achievementsLogger.warn(
      "Conquistas pelo save: versão do jogo não reconhecida, nada será marcado",
      ref.title,
      [...missing, ...analysis.problems, ...analysis.mismatches.slice(0, 5)]
    );
    return null;
  }
  const config: LocalConfig = {
    provider: candidate.provider,
    gameDir: candidate.gameDir,
    fingerprint: analysis.fingerprint,
    evidence: analysis.evidence,
    excluded: analysis.excluded,
    enabledAt: Date.now(),
    rules: LOCAL_RULES_VERSION,
  };
  load()[key(game)] = config;
  try {
    save();
  } catch {
    /* fica em memória até a próxima gravação */
  }
  achievementsLogger.log(
    "Conquistas pelo save ativadas sozinhas",
    ref.title,
    `${Object.keys(analysis.evidence).length} detectáveis, ${Object.keys(analysis.excluded).length} não detectáveis`
  );
  return config;
}
