/**
 * A Medusa — camada de compatibilidade dos jogos.
 *
 * Pequenas correções aplicadas SÓ aos jogos que a Medusa abre, sem instalar nada no Windows e sem
 * alterar arquivos do jogo:
 *  - substitutos ("tools"): pasta libre/compat colocada no FIM do PATH do jogo. Ex.: wmic.exe, que o
 *    Windows 11 removeu e que o Doki Doki Literature Club Plus exige (sem ele, tela preta). Se o
 *    Windows ainda tiver o programa original, é ele que o jogo encontra primeiro;
 *  - ajustes de abertura ("fixes"): opções de linha de comando ligadas por jogo (ex.: janela,
 *    DirectX 11, OpenGL nos jogos Unity);
 *  - diagnóstico: depois de abrir (20 s e 60 s) e ao fechar, lê o registro do jogo (Player.log da
 *    Unity) e reconhece erros conhecidos (libre/compat/rules.json). Ajustes marcados como "auto" são
 *    ligados sozinhos e a Medusa avisa; os demais aparecem na página do jogo.
 */
import { app, Notification } from "electron";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import type { Game } from "@types";
import { db, levelKeys } from "@main/level";
import { logger } from "./logger";
import { l, lmsg } from "@shared/l";

interface CompatTool { id: string; file: string; label: string; description: string }
interface CompatFix { id: string; engine?: string; label: string; description: string; args: string[]; conflicts?: string[] }
interface CompatRule {
  id: string; engine?: string; match: string; title: string; detail: string;
  fix?: string; auto?: boolean; tool?: string;
}
interface CompatRules { tools: CompatTool[]; fixes: CompatFix[]; issues: CompatRule[] }

export interface CompatIssue { id: string; title: string; detail: string; fix: string | null; tool: string | null; at: number }
interface CompatState {
  /** Ajustes ligados (pelo usuário ou automaticamente). */
  fixes: string[];
  /** Ajustes que o usuário desligou: não voltam a ser ligados sozinhos. */
  disabled: string[];
  /** Problemas encontrados no último registro lido. */
  issues: CompatIssue[];
  logPath?: string | null;
  logMtime?: number;
  /** A última abertura pela Medusa já tinha os substitutos no PATH. */
  launchedWithTools?: number;
}

const resources = app.isPackaged ? process.resourcesPath : path.resolve(__dirname, "../..");
export const COMPAT_DIR = path.join(resources, "libre", "compat");
const MAX_LOG_BYTES = 2 * 1024 * 1024;

let rulesCache: CompatRules | null = null;
function rules(): CompatRules {
  if (rulesCache) return rulesCache;
  try {
    rulesCache = JSON.parse(fs.readFileSync(path.join(COMPAT_DIR, "rules.json"), "utf8")) as CompatRules;
  } catch (error) {
    logger.warn("Compatibilidade: regras indisponíveis", error);
    rulesCache = { tools: [], fixes: [], issues: [] };
  }
  return rulesCache;
}

const stateKey = (game: Pick<Game, "shop" | "objectId">) => "libre.compat:" + levelKeys.game(game.shop, game.objectId);
async function readState(game: Pick<Game, "shop" | "objectId">): Promise<CompatState> {
  const saved = await db.get<string, CompatState>(stateKey(game), { valueEncoding: "json" }).catch(() => undefined);
  return { fixes: [], disabled: [], issues: [], ...(saved ?? {}) };
}
const writeState = (game: Pick<Game, "shop" | "objectId">, state: CompatState) =>
  db.put<string, CompatState>(stateKey(game), state, { valueEncoding: "json" }).catch((error) =>
    logger.warn("Compatibilidade: não salvou o estado", error)
  );

// ---------------------------------------------------------------------------------------------
// Motor do jogo e registro
// ---------------------------------------------------------------------------------------------
interface EngineInfo { engine: "unity" | null; logPaths: string[] }
function engineOf(executablePath: string | null | undefined): EngineInfo {
  if (!executablePath || process.platform !== "win32") return { engine: null, logPaths: [] };
  const dir = path.dirname(executablePath);
  const dataDir = path.join(dir, path.basename(executablePath, path.extname(executablePath)) + "_Data");
  const unity = fs.existsSync(path.join(dir, "UnityPlayer.dll")) || fs.existsSync(path.join(dataDir, "globalgamemanagers"));
  if (!unity) return { engine: null, logPaths: [] };
  const logPaths: string[] = [];
  // Unity 2018.3+: %USERPROFILE%\AppData\LocalLow\<empresa>\<produto>\Player.log (nomes em <jogo>_Data\app.info).
  try {
    const [company, product] = fs.readFileSync(path.join(dataDir, "app.info"), "utf8").split(/\r?\n/).map((line) => line.trim());
    const safe = (name: string) => !!name && !/[<>:"/\\|?*]/.test(name) && name !== "." && name !== "..";
    if (safe(company) && safe(product)) logPaths.push(path.join(os.homedir(), "AppData", "LocalLow", company, product, "Player.log"));
  } catch {
    /* sem app.info */
  }
  // Unity antiga: <jogo>_Data\output_log.txt
  logPaths.push(path.join(dataDir, "output_log.txt"));
  return { engine: "unity", logPaths };
}

async function readLogTail(file: string): Promise<{ text: string; mtime: number } | null> {
  try {
    const stat = await fs.promises.stat(file);
    const handle = await fs.promises.open(file, "r");
    try {
      const size = Math.min(stat.size, MAX_LOG_BYTES);
      const buffer = Buffer.alloc(size);
      await handle.read(buffer, 0, size, stat.size - size);
      return { text: buffer.toString("utf8"), mtime: stat.mtimeMs };
    } finally {
      await handle.close();
    }
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------------------------
// Abertura
// ---------------------------------------------------------------------------------------------
/** Substitutos disponíveis (arquivo presente na pasta de compatibilidade). */
const availableTools = () => rules().tools.filter((tool) => fs.existsSync(path.join(COMPAT_DIR, tool.file)));

/**
 * Ambiente e argumentos extras para abrir o jogo (só Windows). O PATH recebe a pasta de
 * compatibilidade no fim; a chave existente ("Path" no Windows) é reaproveitada para não duplicar.
 */
export async function compatLaunch(game: Game, executablePath: string): Promise<{ env: Record<string, string>; args: string[]; applied: string[] }> {
  const none = { env: {}, args: [], applied: [] };
  if (process.platform !== "win32") return none;
  try {
    const env: Record<string, string> = {};
    const applied: string[] = [];
    if (availableTools().length) {
      const key = Object.keys(process.env).find((name) => name.toUpperCase() === "PATH") ?? "Path";
      const current = process.env[key] ?? "";
      env[key] = current ? current.replace(/;+$/, "") + ";" + COMPAT_DIR : COMPAT_DIR;
      applied.push(...availableTools().map((tool) => "tool:" + tool.id));
    }
    const state = await readState(game);
    const { engine } = engineOf(executablePath);
    const args: string[] = [];
    for (const fix of rules().fixes) {
      if (!state.fixes.includes(fix.id) || (fix.engine && fix.engine !== engine)) continue;
      args.push(...fix.args);
      applied.push(fix.id);
    }
    if (applied.some((id) => id.startsWith("tool:"))) await writeState(game, { ...state, launchedWithTools: Date.now() });
    return { env, args, applied };
  } catch (error) {
    logger.warn("Compatibilidade: abrindo sem ajustes", error);
    return none;
  }
}

/** Aspas no padrão do Windows (CommandLineToArgvW). */
function windowsQuote(arg: string) {
  if (arg.length && !/[\s"]/.test(arg)) return arg;
  return '"' + arg.replace(/(\\*)"/g, '$1$1\\"').replace(/(\\+)$/, "$1$1") + '"';
}

/**
 * Jogo marcado para rodar como administrador: o Windows não passa o ambiente da Medusa para o
 * processo elevado. Abre o auxiliar libre/compat/medusa-run.exe como administrador (o Windows pede a
 * permissão, como pediria para o jogo); ele coloca a pasta dos substitutos no PATH, entra na pasta do
 * jogo e abre o jogo. Devolve false se o auxiliar não existir (a Medusa usa o caminho antigo).
 */
export async function launchElevated(executablePath: string, args: string[], cwd: string, pathPrepend: string | null): Promise<boolean> {
  const helper = path.join(COMPAT_DIR, "medusa-run.exe");
  if (process.platform !== "win32" || !fs.existsSync(helper)) return false;
  const helperArgs = [...(pathPrepend ? ["--path", pathPrepend] : []), "--cwd", cwd, "--", executablePath, ...args];
  const ps = (text: string) => "'" + text.replace(/'/g, "''") + "'";
  const script =
    "$ErrorActionPreference='Stop'; Start-Process -FilePath " + ps(helper) +
    " -ArgumentList " + ps(helperArgs.map(windowsQuote).join(" ")) +
    " -WorkingDirectory " + ps(cwd) + " -Verb RunAs";
  const powershell = path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "WindowsPowerShell", "v1.0", "powershell.exe");
  const { spawn } = await import("node:child_process");
  await new Promise<void>((resolve, reject) => {
    const child = spawn(powershell, ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", Buffer.from(script, "utf16le").toString("base64")], { windowsHide: true, stdio: "ignore" });
    child.once("error", reject);
    child.once("exit", (code) => (code === 0 ? resolve() : reject(Error("O jogo precisa de permissão de administrador e ela não foi concedida."))));
  });
  logger.info("Jogo aberto como administrador pelo auxiliar da Medusa", executablePath);
  return true;
}

/** Depois de abrir: confere o registro enquanto o jogo roda (pega travas como a tela preta). */
export function scheduleCompatDiagnosis(game: Game, executablePath: string) {
  if (process.platform !== "win32" || !engineOf(executablePath).engine) return;
  const startedAt = Date.now();
  for (const delay of [20_000, 60_000]) {
    setTimeout(() => void diagnoseGame(game, executablePath, { since: startedAt }).catch(() => undefined), delay);
  }
}

// ---------------------------------------------------------------------------------------------
// Diagnóstico
// ---------------------------------------------------------------------------------------------
/**
 * Lê o registro do jogo e guarda os problemas reconhecidos. since: só considera um registro
 * escrito depois desse instante (a abertura atual). Avisa (notificação) só problemas novos.
 */
export async function diagnoseGame(game: Game, executablePath = game.executablePath ?? "", { since = 0, notify = true } = {}) {
  const { engine, logPaths } = engineOf(executablePath);
  if (!engine) return null;
  let log: { text: string; mtime: number; path: string } | null = null;
  for (const file of logPaths) {
    const read = await readLogTail(file);
    if (read && (!log || read.mtime > log.mtime)) log = { ...read, path: file };
  }
  const state = await readState(game);
  if (!log || log.mtime < since) return state;
  if (state.logMtime === log.mtime && state.logPath === log.path) return state;

  const found: CompatIssue[] = [];
  const tools = new Set(availableTools().map((tool) => tool.id));
  for (const rule of rules().issues) {
    if (rule.engine && rule.engine !== engine) continue;
    let match: RegExpExecArray | null = null;
    try { match = new RegExp(rule.match, "i").exec(log.text); } catch { continue; }
    if (!match || found.some((issue) => issue.title === rule.title)) continue;
    let detail = rule.detail.replace(/\$1/g, match[1] ?? "");
    if (rule.tool) {
      const launchedWithTool = (state.launchedWithTools ?? 0) > 0 && (state.launchedWithTools ?? 0) <= log.mtime;
      detail += !tools.has(rule.tool)
        ? " O substituto não está disponível nesta instalação da Medusa."
        : launchedWithTool
          ? " Mesmo com o substituto o erro apareceu: o jogo pode ter sido aberto fora da Medusa ou pedir algo que o substituto ainda não responde."
          : " Abra o jogo pela Medusa para usar o substituto.";
    }
    found.push({ id: rule.id, title: rule.title, detail, fix: rule.fix ?? null, tool: rule.tool ?? null, at: log.mtime });
  }

  // Ajustes automáticos (respeitando os que o usuário desligou e os que conflitam).
  const fixes = [...state.fixes];
  const turnedOn: string[] = [];
  for (const issue of found) {
    const rule = rules().issues.find((item) => item.id === issue.id);
    const fix = rules().fixes.find((item) => item.id === issue.fix);
    if (!rule?.auto || !fix || fixes.includes(fix.id) || state.disabled.includes(fix.id)) continue;
    const conflicts = fix.conflicts ?? [];
    for (const other of conflicts) { const index = fixes.indexOf(other); if (index >= 0) fixes.splice(index, 1); }
    fixes.push(fix.id);
    turnedOn.push(fix.label);
  }

  const previous = new Set(state.issues.map((issue) => issue.id));
  const next: CompatState = { ...state, fixes, issues: found, logPath: log.path, logMtime: log.mtime };
  await writeState(game, next);

  const fresh = found.filter((issue) => !previous.has(issue.id));
  // Aviso direto (a seção de compatibilidade não aparece na interface): o que houve e "reinicie o jogo".
  if (notify && (fresh.length || turnedOn.length) && Notification.isSupported()) {
    const first = fresh[0] ?? found[0];
    const fixed = turnedOn.length > 0 || !!first?.tool;
    const body = fixed
      ? l("A Medusa encontrou um problema de compatibilidade e já preparou a correção. Feche o jogo e abra de novo pela Medusa.")
      : (first ? lmsg(first.title) + ". " : "") + l("Feche o jogo e abra de novo pela Medusa.") + " " + lmsg(first?.detail ?? "");
    new Notification({ title: l("Reinicie o jogo — {{jogo}}", { jogo: game.title }), body: body.trim().slice(0, 240) }).show();
  }
  if (found.length) logger.info("Compatibilidade:", game.title, found.map((issue) => issue.id).join(", "), turnedOn.length ? "→ " + turnedOn.join(", ") : "");
  return next;
}

// ---------------------------------------------------------------------------------------------
// Página do jogo
// ---------------------------------------------------------------------------------------------
export interface CompatReport {
  engine: string | null;
  logPath: string | null;
  tools: { id: string; label: string; description: string; available: boolean }[];
  fixes: { id: string; label: string; description: string; enabled: boolean; auto: boolean }[];
  issues: CompatIssue[];
}

export async function compatibilityReport(game: Game): Promise<CompatReport | null> {
  if (process.platform !== "win32" || !game.executablePath) return null;
  const state = (await diagnoseGame(game, game.executablePath, { notify: false }).catch(() => null)) ?? (await readState(game));
  const { engine, logPaths } = engineOf(game.executablePath);
  const autoFixes = new Set(rules().issues.filter((rule) => rule.auto && rule.fix && state.issues.some((issue) => issue.id === rule.id)).map((rule) => rule.fix!));
  return {
    engine,
    logPath: state.logPath ?? logPaths[0] ?? null,
    tools: rules().tools.map((tool) => ({ id: tool.id, label: tool.label, description: tool.description, available: fs.existsSync(path.join(COMPAT_DIR, tool.file)) })),
    fixes: rules().fixes
      .filter((fix) => !fix.engine || fix.engine === engine)
      .map((fix) => ({ id: fix.id, label: fix.label, description: fix.description, enabled: state.fixes.includes(fix.id), auto: autoFixes.has(fix.id) })),
    issues: state.issues,
  };
}

/** Liga/desliga um ajuste do jogo (desligar pelo usuário impede que volte sozinho). */
export async function setCompatFix(game: Game, fixId: string, enabled: boolean) {
  const fix = rules().fixes.find((item) => item.id === fixId);
  if (!fix) throw Error("Ajuste desconhecido.");
  const state = await readState(game);
  let fixes = state.fixes.filter((id) => id !== fixId);
  let disabled = state.disabled.filter((id) => id !== fixId);
  if (enabled) {
    fixes = fixes.filter((id) => !(fix.conflicts ?? []).includes(id));
    fixes.push(fixId);
  } else {
    disabled.push(fixId);
  }
  disabled = [...new Set(disabled)];
  await writeState(game, { ...state, fixes, disabled });
  return compatibilityReport(game);
}
