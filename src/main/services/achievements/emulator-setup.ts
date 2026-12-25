/**
 * Medusa — completa a configuração de conquistas de um Goldberg/GSE QUE JÁ ESTÁ no jogo.
 *
 * Não instala, não baixa, não move e não troca nenhuma DLL: só age quando a própria
 * steam_api da pasta já é a do Goldberg/GSE. Aí cria o que falta para as conquistas
 * funcionarem, dentro de steam_settings ao lado dessa DLL:
 *  - steam_appid.txt (se nenhum existir);
 *  - achievements.json com as definições do esquema público da Steam (o Goldberg recusa
 *    SetAchievement de conquista que não está nessa lista — por isso nada era gravado);
 *  - steam_interfaces.txt, quando a DLL que saiu era antiga (a Medusa anota as versões dela enquanto ela está lá, ou lê
 *    da cópia guardada na pasta);
 *  - no GSE, a permissão para guardar os contadores do jogo: sem ela, "faça 20 vezes" nunca chega ao fim;
 *  - ícones copiados do cache local do Medusa para steam_settings/achievement_images (overlay).
 * Arquivos existentes nunca são apagados: antes de alterar, vai uma cópia para
 * steam_settings/medusa-backup. Conquistas que já estavam na lista são mantidas como estão.
 */
import fs from "node:fs";
import path from "node:path";
import { app } from "electron";
import type { Game, SteamAchievement } from "@types";
import { achievementsLogger } from "../logger";
import { forgetInstallInfo, inspectInstall } from "./game-identity";
import { getAchievementSchema } from "./achievement-schema";
import { allowUnknownStats, oldInterfacesIn } from "./steam-dll";

export interface EmulatorSetupResult {
  /** Havia um Goldberg/GSE aplicado no jogo. */
  detected: boolean;
  /** Pastas steam_settings verificadas. */
  folders: string[];
  /** O que foi criado/atualizado agora. */
  changes: string[];
  /** O que impediu de completar (ex.: sem AppID, sem esquema). */
  problems: string[];
}

const readText = (file: string) => {
  try {
    return fs.readFileSync(file, "utf8").replace(/^﻿/, "");
  } catch {
    return null;
  }
};

const stamp = () => new Date().toISOString().replace(/[:.]/g, "-");

function backup(settings: string, file: string) {
  if (!fs.existsSync(file)) return;
  const dir = path.join(settings, "medusa-backup");
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(file, path.join(dir, `${path.basename(file, path.extname(file))}-${stamp()}${path.extname(file)}`));
}

/** Copia o ícone do cache local do Medusa para steam_settings/achievement_images (só arquivo local). */
function copyIcon(settings: string, icon: string, name: string, suffix: string) {
  if (!icon.startsWith("local:")) return "";
  const source = decodeURI(icon.slice("local:".length));
  if (!fs.existsSync(source)) return "";
  const extension = path.extname(source) || ".jpg";
  const safe = name.replace(/[^\w.-]+/g, "_");
  // Convenção do Goldberg/GSE: arquivo em steam_settings/achievement_images, nome simples no JSON.
  const relative = `${safe}${suffix}${extension}`;
  const target = path.join(settings, "achievement_images", relative);
  try {
    if (!fs.existsSync(target)) {
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.copyFileSync(source, target);
    }
    return relative;
  } catch {
    return "";
  }
}

function toGoldberg(settings: string, item: SteamAchievement) {
  const icon = copyIcon(settings, item.icon ?? "", item.name, "");
  const gray = item.icongray && item.icongray !== item.icon ? copyIcon(settings, item.icongray, item.name, "_gray") : icon;
  return {
    name: item.name,
    displayName: item.displayName || item.name,
    description: item.description ?? "",
    // Mesmo formato do Goldberg/GSE (hidden como texto; ícone cinza nas duas grafias).
    hidden: item.hidden ? "1" : "0",
    icon,
    icon_gray: gray,
    icongray: gray,
  };
}

const seenFile = () => path.join(app.getPath("userData"), "libre", "versoes-steam-api.json");

/** As versões da DLL original, anotadas enquanto ela está no jogo: depois da troca, não há mais de onde ler. */
function rememberInterfaces(folders: string[]) {
  const known = readSeen();
  const found = folders.map((folder) => [folder.toLowerCase(), oldInterfacesIn(folder)] as const);
  const fresh = found.filter(([folder, versions]) => versions.length && String(known[folder]) !== String(versions));
  if (!fresh.length) return;
  fs.mkdirSync(path.dirname(seenFile()), { recursive: true });
  fs.writeFileSync(seenFile(), JSON.stringify({ ...known, ...Object.fromEntries(fresh) }));
}

function readSeen(): Record<string, string[]> {
  try {
    return JSON.parse(readText(seenFile()) ?? "{}") as Record<string, string[]>;
  } catch {
    return {};
  }
}

function completeInterfaces(dir: string, settings: string, result: EmulatorSetupResult) {
  if ([dir, settings].some((folder) => fs.existsSync(path.join(folder, "steam_interfaces.txt")))) return;
  const here = oldInterfacesIn(dir);
  const versions = here.length ? here : readSeen()[dir.toLowerCase()] ?? [];
  if (!versions.length) return;
  fs.writeFileSync(path.join(settings, "steam_interfaces.txt"), `${versions.join("\r\n")}\r\n`);
  result.changes.push(`steam_interfaces.txt criado em ${settings}`);
}

function completeStats(dir: string, settings: string, result: EmulatorSetupResult) {
  const isNewer = ["steam_api.dll", "steam_api64.dll"].some((name) => {
    try {
      return fs.readFileSync(path.join(dir, name)).includes("allow_unknown_stats");
    } catch {
      return false;
    }
  });
  if (!isNewer) return;
  const file = path.join(settings, "configs.main.ini");
  const before = readText(file) ?? "";
  const after = allowUnknownStats(before);
  if (after === before) return;
  backup(settings, file);
  fs.writeFileSync(file, after);
  result.changes.push(`Contadores do jogo ligados no GSE em ${settings}`);
}

const running = new Map<string, Promise<EmulatorSetupResult>>();

/** Idempotente: sem nada faltando, não escreve nada. */
export function ensureEmulatorAchievements(game: Game): Promise<EmulatorSetupResult> {
  const key = `${game.shop}:${game.objectId}`;
  const current = running.get(key);
  if (current) return current;
  const job = setup(game).finally(() => running.delete(key));
  running.set(key, job);
  return job;
}

async function setup(game: Game): Promise<EmulatorSetupResult> {
  // Olha a pasta agora: a DLL pode ter sido trocada há poucos segundos, e o jogo já vai abrir.
  const info = inspectInstall(game, true);
  const result: EmulatorSetupResult = { detected: info.goldbergDirs.length > 0, folders: [], changes: [], problems: [] };
  if (!result.detected) {
    try {
      rememberInterfaces([...new Set(info.steamDlls.filter(({ isValve }) => isValve).map(({ file }) => path.dirname(file)))]);
    } catch (error) {
      achievementsLogger.warn("Versões da steam_api original", game.title, error);
    }
    return result;
  }

  const appId = info.appIds[0];
  const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => [] as SteamAchievement[]);

  for (const dir of info.goldbergDirs) {
    const settings = path.join(dir, "steam_settings");
    result.folders.push(settings);
    try {
      fs.mkdirSync(settings, { recursive: true });

      // AppID: o Goldberg lê steam_appid.txt ao lado da DLL ou dentro de steam_settings.
      const hasAppId = [path.join(dir, "steam_appid.txt"), path.join(settings, "steam_appid.txt")].some(
        (file) => /^\s*\d+/.test(readText(file) ?? "")
      );
      if (!hasAppId) {
        if (appId) {
          fs.writeFileSync(path.join(settings, "steam_appid.txt"), appId);
          result.changes.push(`steam_appid.txt criado (${appId}) em ${settings}`);
        } else {
          result.problems.push("AppID da Steam não encontrado: o emulador não sabe qual jogo é.");
        }
      }

      completeInterfaces(dir, settings, result);
      completeStats(dir, settings, result);

      // Lista de conquistas: completa com o que falta do esquema (sem mexer no que já existe).
      if (!schema.length) {
        result.problems.push("O esquema de conquistas da Steam ainda não foi baixado (precisa de internet uma vez).");
        continue;
      }
      const file = path.join(settings, "achievements.json");
      let list: Record<string, unknown>[] = [];
      const raw = readText(file);
      if (raw) {
        try {
          const parsed = JSON.parse(raw);
          if (Array.isArray(parsed)) list = parsed as Record<string, unknown>[];
        } catch {
          list = []; // arquivo corrompido: será refeito (com cópia guardada)
        }
      }
      const known = new Set(list.map((item) => String(item?.name ?? "").toUpperCase()).filter(Boolean));
      const missing = schema.filter((item) => !known.has(item.name.toUpperCase()));
      if (missing.length || (raw && !list.length)) {
        backup(settings, file);
        const merged = [...list, ...missing.map((item) => toGoldberg(settings, item))];
        fs.writeFileSync(file, JSON.stringify(merged, null, 2));
        result.changes.push(
          raw
            ? `achievements.json completado (+${missing.length}, total ${merged.length}) em ${settings}`
            : `achievements.json criado (${merged.length} conquistas) em ${settings}`
        );
      }
    } catch (error) {
      result.problems.push(
        `Não foi possível escrever em ${settings}: ${error instanceof Error ? error.message.split("\n")[0] : String(error)}`
      );
    }
  }

  if (result.changes.length) {
    forgetInstallInfo();
    achievementsLogger.log("Emulador configurado", game.title, result.changes);
  }
  if (result.problems.length) achievementsLogger.warn("Emulador: pendências", game.title, result.problems);
  return result;
}
