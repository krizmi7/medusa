/**
 * Medusa — rastreamento de conquistas por jogo: progresso salvo (jogos que não informam
 * conquistas) e diagnóstico do que o Medusa consegue acompanhar em cada instalação.
 */
import fs from "node:fs";
import path from "node:path";
import type { AchievementOrigin, Game, GameAchievement, SteamAchievement, UserPreferences } from "@types";
import { Cracker } from "@shared";
import { db, gameAchievementsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { achievementsLogger } from "../logger";
import { inspectInstall, type InstallInfo } from "./game-identity";
import { detectableKeys, findSaveProvider, readSaveFiles, saveSignature } from "./save-progress";
import { ensureAutoConfig, ensureRecordConfig, getLocalConfig, markRecordChecked, recordCheckedAt, getLocalConfigAny, localSetupCandidate } from "./local-achievements";
import { askToRestart, mergeAchievements, notifyRenderer, tellProgressIsBack } from "./merge-achievements";
import { isUnreadable } from "./parse-achievement-file";
import { getAchievementSchema, hasNoAchievements } from "./achievement-schema";
import { achievementCodeOf, deliversToSteam } from "./achievement-code";
import { finishWatching, hasRunAlone, isInSteamLibrary, isInUse, isWatching, needsSteam, watchAlone } from "./runs-alone";
import { ensureEmulatorAchievements } from "./emulator-setup";
import { finishGalaxy, galaxyState, usesGalaxy } from "./galaxy-service";
import { addQuietTime, quietMinutes } from "./quiet-time";
import { identify, type Evidence, type Situation, type Verdict } from "./receiver";
import { getSteamRunningApp } from "../steam";
import { windowKind } from "../game-windows";
import { applyDll, healMissingDll, isBusy, recordOf, restoreOriginal, storedDlls, useGoldbergAgain } from "./mod-dll";
import { neededDll, type DllNeed } from "./steam-dll";
import type { EmulatorSetupResult } from "./emulator-setup";
import {
  expectedAchievementPaths,
  findAchievementFileInSteamPath,
  findAchievementFiles,
} from "./find-achivement-files";

const signatures = new Map<string, string>();
const gameKey = (game: Pick<Game, "shop" | "objectId">) => `${game.shop}:${game.objectId}`;

/** Esquece o estado lido dos saves (ex.: depois de "Resetar conquistas"), para reler já. */
export function forgetSaveProgress(game: Pick<Game, "shop" | "objectId">) {
  signatures.delete(gameKey(game));
}

/**
 * Lê o progresso salvo de jogos com regras conhecidas e registra as conquistas comprovadas.
 * Barato quando nada mudou (só compara data/tamanho dos saves). Retorna quantas são novas.
 * `publish`: notifica na tela — usado durante a sessão; a primeira leitura fica silenciosa.
 */
/**
 * Medusa: qualquer RPG Maker passa a ter conquistas pelo save sozinho (sem botão), quando os dados do
 * jogo permitem prova. Roda ao abrir a Medusa, ao identificar o jogo e ao fechá-lo; quase de graça
 * quando nada mudou. Na primeira ativação lê os saves sem notificar (é progresso antigo).
 */
export type LocateSaves = (game: Game) => Promise<{ files: string[]; folders: string[] }>;
export async function enableAutoSaveAchievements(game: Game, locate?: LocateSaves, opts: { quick?: boolean } = {}): Promise<boolean> {
  if (game.isDeleted || !game.executablePath) return false;
  const before = getLocalConfig(game);
  let config = await ensureAutoConfig(game).catch((error) => {
    achievementsLogger.warn("Conquistas pelo save (RPG Maker)", game.title, error);
    return null;
  });
  // Qualquer outro jogo: o registro de conquistas que o próprio jogo grava (se gravar).
  // Ao abrir a Medusa (quick) só procura de novo quem foi jogado desde a última busca ou a cada 7 dias.
  const played = game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;
  const checked = recordCheckedAt(game);
  const due = !opts.quick || played > checked || Date.now() - checked > 7 * 24 * 3600 * 1000 || getLocalConfig(game)?.provider === "game-record";
  if (!config && locate && due) {
    markRecordChecked(game);
    const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => []);
    if (schema.length) {
      const located = await locate(game).catch(() => ({ files: [], folders: [] }));
      config = await ensureRecordConfig(game, located, schema.map((item) => item.name)).catch((error) => {
        achievementsLogger.warn("Conquistas gravadas pelo próprio jogo", game.title, error);
        return null;
      });
    }
  }
  if (!config || JSON.stringify(config) === JSON.stringify(before)) return false;
  await syncSaveProgress(game, false).catch((error) => achievementsLogger.warn("Conquistas pelo save (RPG Maker): ler saves", game.title, error));
  return true;
}
export async function enableAllAutoSaveAchievements(locate?: LocateSaves) {
  for (const game of (await gamesSublevel.values().all()) as Game[]) await enableAutoSaveAchievements(game, locate, { quick: true });
}

export async function syncSaveProgress(game: Game, publish: boolean): Promise<number> {
  if (game.isDeleted) return 0;
  const provider = findSaveProvider(game, inspectInstall(game));
  if (!provider) return 0;
  const key = gameKey(game);
  // Regras novas (jogo atualizado ou análise melhorada): relê os saves mesmo sem mudança neles.
  if (provider.refresh?.(game)) signatures.delete(key);
  const signature = saveSignature(provider, game);
  const firstLook = !signatures.has(key);
  if (signatures.get(key) === signature) return 0;
  signatures.set(key, signature);
  if (!signature) return 0;

  const files = readSaveFiles(provider, game);
  // Save pela metade (o jogo gravando agora): relê na próxima checagem.
  if (files.some((file) => !provider.isReadable(file))) signatures.set(key, "reler");
  const unlocked = provider.evaluate(files, game);
  if (!unlocked.length) return 0;
  // Só chaves que existem no esquema do jogo (nunca inventa conquista).
  const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => []);
  if (!schema.length) {
    // Sem a lista oficial (sem internet na primeira vez, por exemplo) não há como conferir: nada é
    // marcado agora, e o save é relido quando a lista chegar.
    if (firstLook) signatures.delete(key);
    else signatures.set(key, "reler");
    return 0;
  }
  const names = new Set(schema.map((item) => item.name.toUpperCase()));
  const valid = unlocked
    .filter((item) => names.has(item.name.toUpperCase()))
    .map((item) => ({ ...item, origin: "medusa-local" as const }));
  if (!valid.length) return 0;
  const added = await mergeAchievements(game, valid, publish && !firstLook).catch((error) => {
    // Não foi registrado: relê na próxima checagem, sem esperar o save mudar de novo.
    signatures.set(key, "reler");
    throw error;
  });
  if (added) achievementsLogger.log("Progresso salvo", provider.id, game.title, `${added} nova(s)`);
  return added;
}

// ---------------------------------------------------------------------------------------------
// Diagnóstico
// ---------------------------------------------------------------------------------------------

export type TrackingStatus = "tracking" | "waiting" | "unsupported" | "no-executable" | "elsewhere";

export interface TrackingReport extends Verdict {
  /** A cor da situação. */
  status: TrackingStatus;
  /** Lugares lidos/vigiados. */
  sources: { label: string; path: string; found: boolean }[];
  appIds: { id: string; source: string }[];
  /** A DLL do Goldberg guardada na Medusa: "applied" = está no jogo; "off" = a pessoa pediu a original de volta. */
  modDll?: "applied" | "off";
  /** Goldberg/GSE já aplicado: o que o Medusa completou na configuração e o que falta. */
  emulatorSetup?: { changes: string[]; problems: string[]; notes: string[] };
  /** Jogo sem suporte nativo que o Medusa lê pelo save (ativado sozinho, sem botão). */
  localSetup?: {
    available: boolean;
    label: string;
    stale: boolean;
    configured: boolean;
    /** Conquistas que o save não consegue provar, agrupadas pelo motivo (texto simples). */
    notDetectable?: { reason: string; names: string[] }[];
  };
}

/** Origem de uma conquista lida de um arquivo, pelo tipo do arquivo. */
export function originOfFile(type: Cracker): AchievementOrigin {
  if (type === Cracker.goldberg) return "goldberg";
  return type === Cracker.Steam ? "steam-importado" : "emulador";
}

/**
 * Origem das conquistas de um jogo, sem diagnóstico completo (para a página de conquistas).
 * `steamEnabled`: a opção "Conquistas da Steam" dos Ajustes.
 */
export function achievementOrigin(game: Game, steamEnabled = false): TrackingReport["origin"] {
  try {
    const info = inspectInstall(game);
    if (findSaveProvider(game, info)) return "medusa-local";
    const files = findAchievementFiles(game);
    if (files.some((file) => file.type === Cracker.goldberg)) return "goldberg";
    if (files.length) return "emulador";
    if (["linked", "waiting"].includes(galaxyState(game, info) ?? "")) return "medusa-local";
    if (steamEnabled && findAchievementFileInSteamPath(game).length) return "steam-importado";
    return info.goldbergDirs.length ? "goldberg" : null;
  } catch {
    return null;
  }
}

const EMULATOR_TYPES: Record<string, Cracker[]> = {
  "Goldberg / GSE": [Cracker.goldberg],
  "CODEX / RUNE": [Cracker.codex, Cracker.rune],
  OnlineFix: [Cracker.onlineFix],
  CreamAPI: [Cracker.creamAPI],
  SmartSteamEmu: [Cracker.smartSteamEmu],
  "Emulador da Steam": [Cracker.codex, Cracker.rune],
  SKIDROW: [Cracker.skidrow],
  UniverseLAN: [Cracker.universeLan],
  "Nemirtingas Galaxy": [Cracker.nemirtingasGalaxy],
};

const LABELS: Partial<Record<Cracker, string>> = {
  [Cracker.goldberg]: "Goldberg / GSE",
  [Cracker.codex]: "CODEX",
  [Cracker.rune]: "RUNE",
  [Cracker.onlineFix]: "OnlineFix",
  [Cracker.creamAPI]: "CreamAPI",
  [Cracker.smartSteamEmu]: "SmartSteamEmu",
  [Cracker.skidrow]: "SKIDROW",
  [Cracker.rld]: "RLD!",
  [Cracker.empress]: "EMPRESS",
  [Cracker.rle]: "RLE",
  [Cracker.razor1911]: "RAZOR1911",
  [Cracker.userstats]: "user_stats.ini",
  [Cracker._3dm]: "3DM",
  [Cracker.universeLan]: "UniverseLAN",
  [Cracker.nemirtingasGalaxy]: "Nemirtingas Galaxy",
  [Cracker.Steam]: "Steam (cache da biblioteca)",
};

export async function diagnoseTracking(game: Game, setup?: EmulatorSetupResult): Promise<TrackingReport> {
  const report = await diagnose(game);
  const info = inspectInstall(game);
  const record = recordOf(gameKey(game));
  if (record?.backup) report.modDll = "applied";
  else if (record?.isOff) report.modDll = "off";
  const candidate = localSetupCandidate(game);
  const stored = getLocalConfigAny(game);
  if (candidate || stored) {
    report.localSetup = {
      available: !!candidate,
      label: stored?.provider === "rpgmaker" ? "RPG Maker (ligado pela lista da Steam)" : candidate?.label ?? stored?.provider ?? "",
      stale: !!stored?.stale,
      configured: !!stored && !stored.stale,
    };
    // A ativação é automática (ensureLocalConfig). Se ainda não está ativa, é porque esta versão do
    // jogo não foi reconhecida: nada é marcado por suposição.
    if (candidate && !report.localSetup.configured && report.situation !== "working") {
      report.title = "Versão do jogo não reconhecida";
      report.detail = "O Medusa não reconheceu esta versão do jogo, então não libera conquistas pelo save.";
    }
    if (stored?.stale) {
      report.detail = "O jogo mudou e o Medusa não reconheceu esta versão. As conquistas pelo save estão pausadas.";
    }
    if (stored && !stored.stale) {
      const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => []);
      const label = new Map(schema.map((item) => [item.name.toUpperCase(), item.displayName || item.name] as [string, string]));
      const groups = new Map<string, string[]>();
      for (const [api, reason] of Object.entries(stored.excluded)) {
        groups.set(reason, [...(groups.get(reason) ?? []), label.get(api.toUpperCase()) ?? api]);
      }
      report.localSetup.notDetectable = [...groups].map(([reason, names]) => ({ reason, names }));
    }
  }
  if (setup?.detected || info.goldbergDirs.length) {
    const notes: string[] = [];
    // Só informa (não move nada): uma steam_api original em outra pasta pode ser a que o jogo carrega.
    for (const dir of info.originalSteamApiDirs) {
      notes.push(`Há também uma steam_api que parece a original em ${dir}; se o jogo carregar essa, as conquistas não passam pelo emulador.`);
    }
    report.emulatorSetup = { changes: setup?.changes ?? [], problems: setup?.problems ?? [], notes };
  }
  return report;
}

interface DllPlan {
  need: DllNeed;
  /** Pode ser colocada já: o jogo roda sem a Steam. */
  isProven: boolean;
}

/** Entrega ao Galaxy, e a DLL dele está no jogo: nem toda cópia da GOG a traz. */
const hasGalaxy = (info: InstallInfo) => info.galaxySdk && usesGalaxy(info);

/**
 * A DLL do Goldberg que falta, em jogo de qualquer loja: o jogo tem conquistas na Steam, o programa as entrega à Steam
 * (e não ao Galaxy), a DLL em uso é mesmo a da Valve e ele não foi instalado pela Steam. Só é colocada em jogo que roda sem a
 * Steam — por ser da GOG ou porque já rodou assim neste PC. O que não abre sem ela fica como está. Nada é marcado por
 * suposição: a conquista só aparece quando o próprio jogo a libera. Se a pessoa já colocou o Goldberg, confere também se
 * é a DLL que o programa usa.
 */
async function dllPlan(game: Game, info: InstallInfo): Promise<DllPlan | null> {
  const need = neededDll(info.steamDlls, info.programBits);
  if (!need) return null;
  if (need.why === "wrong-bits" || info.goldbergDirs.length) return { need, isProven: true };
  // Outro emulador já cuida das conquistas.
  if (info.emulators.length || hasGalaxy(info) || !info.executable || isInSteamLibrary(info.executable)) return null;
  const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => []);
  const code = await achievementCodeOf(info.executable, schema.map(({ name }) => name)).catch(() => null);
  if (!code || !deliversToSteam(code)) return null;
  return { need, isProven: !!info.gog || hasRunAlone(gameKey(game), info.executable) };
}

const isStored = (bits: number) => storedDlls().some((dll) => dll.bits === bits && dll.isStored);

/** Coloca a DLL do Goldberg guardada, se o jogo precisa dela e roda sem a Steam. Nunca impede o jogo de abrir. */
export async function useStoredDll(game: Game, limit = 8000) {
  const key = gameKey(game);
  if (healMissingDll(key)) achievementsLogger.warn("DLL mod", game.title, "sumiu do jogo; a original voltou");
  if (!storedDlls().some((dll) => dll.isStored) || recordOf(key)?.isOff) return false;
  const info = inspectInstall(game, true);
  if (findSaveProvider(game, info)) return false;
  // A troca só acontece dentro do prazo: depois dele o jogo pode já estar abrindo.
  const plan = await Promise.race([
    dllPlan(game, info),
    new Promise<null>((resolve) => setTimeout(() => resolve(null), limit)),
  ]);
  if (!plan?.isProven || !isStored(plan.need.bits)) return false;
  const isApplied = applyDll(key, plan.need);
  achievementsLogger.log("DLL mod", game.title, plan.need.name, isApplied ? "colocada" : recordOf(key)?.problem);
  return isApplied;
}

/** A pessoa mudou de ideia depois de voltar à original. */
export async function reuseDll(game: Game) {
  useGoldbergAgain(gameKey(game));
  if (await useStoredDll(game, 60_000)) await ensureEmulatorAchievements(game);
}

export function restoreDll(game: Game) {
  const key = gameKey(game);
  const record = recordOf(key);
  if (record) refuseWhileOpen(path.join(record.folder, record.name));
  restoreOriginal(key, true);
}

function refuseWhileOpen(file: string) {
  if (isBusy(file)) throw Error("Feche o jogo primeiro.");
}

/** Com o jogo aberto: a Medusa vê, por dentro, se ele roda sem a Steam (runs-alone.ts). */
export function watchDependency(game: Game, isSteamOpen: boolean, now: number) {
  watchAlone(gameKey(game), isSteamOpen, now, async () => {
    const info = inspectInstall(game);
    const need = neededDll(info.steamDlls, info.programBits);
    if (!need || need.why !== "missing" || info.gog || info.emulators.length || !info.executable) return null;
    if (isInSteamLibrary(info.executable)) return null;
    const [kind, running] = await Promise.all([windowKind(info.executable), isSteamOpen ? getSteamRunningApp() : null]);
    const mine = [game.objectId, ...info.appIds];
    return {
      hasWindow: kind === "window",
      isDllLoaded: isInUse(path.join(need.folder, need.name)),
      // Atendendo a outro jogo: não diz nada deste.
      isServedBySteam: running === "0" ? false : running && mine.includes(running) ? true : null,
    };
  }, () => {
    void tellToRestart(game).catch((error) => achievementsLogger.warn("DLL mod: aviso para reiniciar", game.title, error));
  });
}

/** Só quando reiniciar resolve: a DLL do Goldberg está guardada e entra sozinha assim que o jogo fechar. */
async function tellToRestart(game: Game) {
  const info = inspectInstall(game);
  if (recordOf(gameKey(game))?.isOff || findSaveProvider(game, info)) return;
  const plan = await dllPlan(game, info);
  if (!plan || !isStored(plan.need.bits)) return;
  achievementsLogger.log("DLL mod", game.title, "roda sem a Steam: aviso para reiniciar");
  await askToRestart(game);
}

/** O jogo fechou: se ele roda sem a Steam, a DLL já entra agora e a próxima partida conta. */
export async function settleDependency(game: Game) {
  const key = gameKey(game);
  const outcome = finishWatching(key, game.executablePath);
  achievementsLogger.log("Conquistas: depende da Steam?", game.title, outcome);
  // O Windows leva um instante para soltar os arquivos do jogo.
  await new Promise((resolve) => setTimeout(resolve, 1500));
  if (isWatching(key)) return;
  if (await useStoredDll(game, 60_000)) await ensureEmulatorAchievements(game);
  await notifyRenderer(game);
}

/** Tudo o que se sabe do jogo agora, para o receiver.ts escolher a resposta. */
async function evidenceOf(game: Game, info: InstallInfo, sources: TrackingReport["sources"]): Promise<Evidence> {
  const key = gameKey(game);
  const provider = findSaveProvider(game, info);
  const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => []);
  const names = new Set(schema.map((item) => item.name.toUpperCase()));
  const keys = provider ? detectableKeys(provider, game) : [];
  const plan = provider ? null : await dllPlan(game, info);
  const record = recordOf(key);
  const isFromSteam = !!info.executable && isInSteamLibrary(info.executable);
  // Ler o programa inteiro demora em jogos grandes: só quando a resposta depende disso.
  const needsCode = !provider && !isFromSteam && !info.emulators.length && !hasGalaxy(info);
  const code = info.executable && needsCode ? await achievementCodeOf(info.executable, schema.map(({ name }) => name)).catch(() => null) : null;
  const prefs = await db.get<string, UserPreferences | null>(levelKeys.userPreferences, { valueEncoding: "json" }).catch(() => null);
  return {
    info,
    isFromSteam,
    isOnSteam: info.appIds.length > 0,
    total: schema.length,
    hasNone: hasNoAchievements(game),
    code,
    save: provider && { detectable: names.size ? keys.filter((name) => names.has(name.toUpperCase())).length : keys.length, total: schema.length },
    dll: plan && {
      name: plan.need.name,
      isWrongBits: plan.need.why === "wrong-bits",
      isStored: isStored(plan.need.bits),
      isProven: plan.isProven,
      needsSteam: !plan.isProven && needsSteam(key, info.executable),
      isOff: !!record?.isOff,
      problem: record?.problem,
    },
    galaxy: galaxyState(game, info),
    registered: await registeredIn(game),
    isFileDamaged: sources.length > 0 && sources.every((source) => isUnreadable(source.path)),
    quietMinutes: quietMinutes(key, info.executable, receiverMark(info)),
    easiest: easiestOf(schema),
    copiesSteam: !!prefs?.enableSteamAchievements,
  };
}

function easiestOf(schema: SteamAchievement[]): Evidence["easiest"] {
  const [first] = schema.filter((item) => !item.hidden && item.displayName && (item.percent ?? 0) >= 1).sort((a, b) => b.percent! - a.percent!);
  return first ? { name: first.displayName, percent: Math.round(first.percent!) } : null;
}

/** Muda quando muda quem recebe: a espera de um não conta para o outro. */
const receiverMark = (info: InstallInfo) => [...info.emulators, usesGalaxy(info) ? "gog" : ""].join("+");

/** Já registradas, sem contar as copiadas da Steam. */
async function registeredIn(game: Game) {
  const stored = (await gameAchievementsSublevel.get(levelKeys.game(game.shop, game.objectId)).catch(() => null)) as GameAchievement | null;
  return (stored?.unlockedAchievements ?? []).filter(({ origin }) => origin !== "steam-importado").length;
}

/** Fim da partida: com quem recebe no lugar e nenhuma conquista até hoje, a espera aumenta. */
export async function countQuietTime(game: Game, ms: number) {
  const info = inspectInstall(game);
  const isReceiving = info.emulators.length > 0 || galaxyState(game, info) === "linked";
  if (!isReceiving || findSaveProvider(game, info) || (await registeredIn(game))) return;
  addQuietTime(gameKey(game), info.executable, receiverMark(info), ms);
}

/** Fim da partida: conta a espera, e o jogo da GOG deixa de ser atendido até a próxima. */
export async function closeAchievements(game: Game, ms: number, locate: LocateSaves) {
  await countQuietTime(game, ms).catch((error) => achievementsLogger.warn("Conquistas: tempo de espera", game.title, error));
  if (!(await finishGalaxy(game, locate))) return;
  tellProgressIsBack(game);
  await notifyRenderer(game);
}

const COLORS: Record<Situation, TrackingStatus> = {
  choose: "no-executable",
  working: "tracking",
  ready: "tracking",
  "needs-dll": "waiting",
  unknown: "waiting",
  quiet: "unsupported",
  none: "elsewhere",
  elsewhere: "elsewhere",
};

async function diagnose(game: Game): Promise<TrackingReport> {
  const info = inspectInstall(game);
  const files = info.executable ? findAchievementFiles(game) : [];
  const seen = new Set<string>();
  const sources = files
    .filter((file) => !seen.has(file.filePath.toLowerCase()) && !!seen.add(file.filePath.toLowerCase()))
    .map((file) => ({ label: LABELS[file.type] ?? String(file.type), path: file.filePath, found: true }));

  const evidence = await evidenceOf(game, info, sources);
  const { situation, ...verdict } = identify(evidence);
  const provider = findSaveProvider(game, info);
  if (provider) sources.push(...provider.saveFiles(game).map((file) => ({ label: provider.label, path: file, found: fs.existsSync(file) })));
  if (verdict.origin === "steam-importado" && evidence.copiesSteam)
    sources.push(...findAchievementFileInSteamPath(game).map((file) => ({ label: LABELS[file.type]!, path: file.filePath, found: true })));
  if (!sources.length && info.emulators.length) {
    // Ainda não existe: onde o emulador vai gravar.
    const types = info.emulators.flatMap((label) => EMULATOR_TYPES[label] ?? []);
    const expected = expectedAchievementPaths(game).filter((file) => types.includes(file.type));
    sources.push(...expected.map((file) => ({ label: LABELS[file.type] ?? String(file.type), path: file.filePath, found: false })));
  }
  return { ...verdict, situation, status: COLORS[situation], sources, appIds: info.appIds.map((id) => ({ id, source: info.appIdSources[id] ?? "" })) };
}
