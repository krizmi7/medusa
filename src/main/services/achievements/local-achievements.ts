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
  provider: "black-souls";
  rules?: number;
  gameDir: string;
  fingerprint: string;
  evidence: Record<string, Evidence[]>;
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
    /black\s*souls/i.test(game.title ?? "");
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
