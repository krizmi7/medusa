/**
 * Esquema de conquistas (nome, descrição, ícones, oculta, % global) sem serviços pagos.
 *
 * Fontes, na ordem:
 *  1. Steam pública, sem chave: IPlayerService/GetGameAchievements (a mesma usada pelo cliente Steam).
 *  2. Esquema local de emulador (Goldberg/GSE: steam_settings/achievements.json ao lado do jogo).
 *  3. Cache local (LevelDB) — usado offline e quando as fontes acima falham.
 *
 * Os ícones são baixados para uma pasta local e servidos pelo protocolo local:, para que
 * a lista e a notificação funcionem offline.
 */
import { net } from "electron";
import fs from "node:fs";
import fsp from "node:fs/promises";
import path from "node:path";
import { db, gameAchievementsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { ASSETS_PATH } from "@main/constants";
import type { Game, GameAchievement, GameShop, SteamAchievement } from "@types";
import { achievementsLogger } from "../logger";
import { withAchievementLock } from "./achievement-lock";

/** Versão do formato salvo; aumentar força o recarregamento dos esquemas antigos. */
export const SCHEMA_VERSION = 2;
const SCHEMA_TTL = 7 * 24 * 60 * 60 * 1000;
const FAILURE_RETRY = 30 * 60 * 1000;
/** A Steam não respondeu: logo pode responder. */
const NETWORK_RETRY = 60 * 1000;
const STEAM_CDN = "https://shared.fastly.steamstatic.com/community_assets/images/apps/";
const ICONS_PATH = path.join(ASSETS_PATH, "achievement-icons");

/** Idioma do launcher → idioma da API da Steam. */
const STEAM_LANGUAGES: Record<string, string> = {
  "pt-BR": "brazilian", pt: "portuguese", "pt-PT": "portuguese", en: "english", es: "spanish", "es-419": "latam",
  fr: "french", de: "german", it: "italian", ru: "russian", pl: "polish", tr: "turkish", uk: "ukrainian",
  ja: "japanese", ko: "koreana", "zh-CN": "schinese", zh: "schinese", "zh-TW": "tchinese", nl: "dutch",
  cs: "czech", hu: "hungarian", ro: "romanian", sv: "swedish", da: "danish", fi: "finnish", nb: "norwegian",
  ar: "arabic", th: "thai", vi: "vietnamese", id: "indonesian", el: "greek", bg: "bulgarian",
};

export type SchemaSource = "steam" | "emulator" | "none";

interface StoredSchema extends GameAchievement {
  schemaSource?: SchemaSource;
  schemaVersion?: number;
  schemaAppId?: string | null;
  schemaFailedAt?: number;
}

const inflight = new Map<string, Promise<SteamAchievement[]>>();
/** Quando tentar de novo, e o que se sabia do jogo: com outro AppID ou executável, tenta na hora. */
const failures = new Map<string, { until: number; facts: string }>();
/** Jogos para os quais a Steam respondeu que não há conquista nenhuma. */
const empty = new Set<string>();

export const hasNoAchievements = (game: Pick<Game, "shop" | "objectId">) =>
  empty.has(levelKeys.game(game.shop, game.objectId));

/** "ACH_CHAPTER62_CLEAR" → "Chapter 62 Clear" (usado só enquanto não há esquema). */
export function prettifyAchievementName(name: string) {
  const text = name
    .replace(/^(?:ach(?:ievement)?|trophy|new_achievement)[_\-\s]*/i, "")
    .replace(/[_\-.]+/g, " ")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .replace(/([A-Za-z])(\d)/g, "$1 $2")
    .trim()
    .toLowerCase();
  const pretty = text.replace(/\b\p{L}/gu, (c) => c.toUpperCase());
  return pretty || name;
}

export async function steamLanguage(): Promise<string> {
  const language = await db.get<string, string>(levelKeys.language, { valueEncoding: "utf8" }).catch(() => "en");
  return STEAM_LANGUAGES[language || "en"] ?? STEAM_LANGUAGES[(language || "en").split("-")[0]] ?? "english";
}

const readText = (file: string) => {
  try { return fs.readFileSync(file, "utf8").replace(/^﻿/, ""); } catch { return null; }
};

/** Pastas do jogo onde emuladores costumam guardar arquivos (pasta do .exe e até 2 acima). */
function gameFolders(game: Pick<Game, "executablePath">) {
  if (!game.executablePath || !path.isAbsolute(game.executablePath)) return [];
  const folders: string[] = [];
  let dir = path.dirname(game.executablePath);
  for (let i = 0; i < 3 && dir !== path.dirname(dir); i++) {
    folders.push(dir);
    dir = path.dirname(dir);
  }
  return folders;
}

/**
 * AppID Steam do jogo, de forma persistente (não depende do nome do .exe):
 * loja Steam → appid salvo do jogo personalizado → steam_appid.txt / steam_settings / ini de emulador.
 */
export function resolveSteamAppId(game: Pick<Game, "shop" | "objectId" | "executablePath">): string | null {
  if (game.shop === "steam" && /^\d+$/.test(game.objectId)) return game.objectId;
  const saved = (game as { libreSteamAppId?: string }).libreSteamAppId;
  if (saved && /^\d+$/.test(saved)) return saved;
  for (const dir of gameFolders(game)) {
    for (const candidate of [path.join(dir, "steam_appid.txt"), path.join(dir, "steam_settings", "steam_appid.txt")]) {
      const id = readText(candidate)?.trim();
      if (id && /^\d+$/.test(id)) return id;
    }
    for (const ini of ["steam_emu.ini", "cream_api.ini", "SmartSteamEmu.ini", "OnlineFix.ini", "steam_api.ini", "ALI213.ini"]) {
      const match = /^\s*app_?id\s*=\s*(\d+)/im.exec(readText(path.join(dir, ini)) ?? "");
      if (match) return match[1];
    }
  }
  return null;
}

const timeoutFetch = (url: string, ms = 15000) => {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), ms);
  return net.fetch(url, { signal: controller.signal }).finally(() => clearTimeout(timer));
};

interface SteamApiAchievement {
  internal_name: string;
  localized_name?: string;
  localized_desc?: string;
  icon?: string;
  icon_gray?: string;
  hidden?: boolean;
  player_percent_unlocked?: string;
}

export async function fetchSteamSchema(appId: string, language: string): Promise<SteamAchievement[] | null> {
  const load = async (lang: string) => {
    const response = await timeoutFetch(
      `https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid=${appId}&language=${lang}`
    );
    if (!response.ok) throw Error("Steam HTTP " + response.status);
    const body = (await response.json()) as { response?: { achievements?: SteamApiAchievement[] } };
    return body.response?.achievements ?? [];
  };
  const list = await load(language);
  if (!list.length) return null;
  // Textos ausentes no idioma escolhido caem para o inglês.
  const missing = language !== "english" && list.some((item) => !item.localized_name);
  const english = missing
    ? new Map<string, SteamApiAchievement>(
        (await load("english").catch((): SteamApiAchievement[] => [])).map((item) => [item.internal_name, item] as const)
      )
    : null;
  return list.map((item) => {
    const fallback = english?.get(item.internal_name);
    const percent = Number.parseFloat(item.player_percent_unlocked ?? "");
    const icon = item.icon ? STEAM_CDN + appId + "/" + item.icon : "";
    return {
      name: item.internal_name,
      displayName: item.localized_name || fallback?.localized_name || prettifyAchievementName(item.internal_name),
      description: item.localized_desc || fallback?.localized_desc || undefined,
      icon,
      icongray: item.icon_gray ? STEAM_CDN + appId + "/" + item.icon_gray : icon,
      hidden: !!item.hidden,
      percent: Number.isFinite(percent) ? percent : undefined,
    };
  });
}

/** Lê steam_settings/achievements.json (Goldberg/GSE) ao lado do jogo, com ícones locais. */
function readEmulatorSchema(game: Pick<Game, "executablePath">, language: string): SteamAchievement[] | null {
  for (const dir of gameFolders(game)) {
    const settings = path.join(dir, "steam_settings");
    const raw = readText(path.join(settings, "achievements.json"));
    if (!raw) continue;
    try {
      const list = JSON.parse(raw) as Record<string, unknown>[];
      if (!Array.isArray(list) || !list.length) continue;
      const text = (value: unknown) => {
        if (typeof value === "string") return value;
        if (value && typeof value === "object") {
          const map = value as Record<string, string>;
          return map[language] ?? map.english ?? Object.values(map)[0] ?? "";
        }
        return "";
      };
      const iconOf = (value: unknown) => {
        if (typeof value !== "string" || !value) return "";
        if (/^https?:\/\//.test(value)) return value;
        const file = path.join(settings, value);
        return fs.existsSync(file) ? "local:" + file : "";
      };
      return list
        .filter((item) => typeof item.name === "string" && item.name)
        .map((item) => {
          const icon = iconOf(item.icon);
          return {
            name: item.name as string,
            displayName: text(item.displayName) || prettifyAchievementName(item.name as string),
            description: text(item.description) || undefined,
            icon,
            icongray: iconOf(item.icon_gray ?? item.icongray) || icon,
            hidden: item.hidden === 1 || item.hidden === "1" || item.hidden === true,
          };
        });
    } catch (error) {
      achievementsLogger.error("Esquema de emulador inválido", settings, error);
    }
  }
  return null;
}

/** Baixa os ícones para a pasta local e troca as URLs por local: (sem bloquear quem chamou). */
async function cacheIcons(key: string, appId: string, schema: SteamAchievement[]) {
  const dir = path.join(ICONS_PATH, appId);
  await fsp.mkdir(dir, { recursive: true });
  const localOf = async (url: string) => {
    if (!url.startsWith("https://")) return url;
    const file = path.join(dir, path.basename(new URL(url).pathname));
    if (!fs.existsSync(file)) {
      const response = await timeoutFetch(url, 20000);
      if (!response.ok) return url;
      const temp = file + ".part";
      await fsp.writeFile(temp, Buffer.from(await response.arrayBuffer()));
      await fsp.rename(temp, file);
    }
    return "local:" + file;
  };
  const queue = [...schema];
  const result = new Map<string, { icon: string; icongray: string }>();
  await Promise.all(Array.from({ length: 6 }, async () => {
    for (let item = queue.shift(); item; item = queue.shift()) {
      try {
        result.set(item.name, { icon: await localOf(item.icon), icongray: await localOf(item.icongray) });
      } catch { /* fica a URL remota */ }
    }
  }));
  await withAchievementLock(key, async () => {
    const stored = (await gameAchievementsSublevel.get(key).catch(() => null)) as StoredSchema | null;
    if (!stored || stored.schemaAppId !== appId) return;
    await gameAchievementsSublevel.put(key, {
      ...stored,
      achievements: stored.achievements.map((item) => ({ ...item, ...(result.get(item.name) ?? {}) })),
    } as GameAchievement);
  });
}

/**
 * Esquema de conquistas do jogo, com cache. Nunca lança erro: sem rede devolve o cache.
 * force = ignora a validade do cache (ainda usa o cache se a rede falhar).
 */
export async function getAchievementSchema(objectId: string, shop: GameShop, force = false): Promise<SteamAchievement[]> {
  const key = levelKeys.game(shop, objectId);
  const running = inflight.get(key);
  if (running) return running;
  const job = loadSchema(key, objectId, shop, force).finally(() => inflight.delete(key));
  inflight.set(key, job);
  return job;
}

async function loadSchema(key: string, objectId: string, shop: GameShop, force: boolean): Promise<SteamAchievement[]> {
  const stored = (await gameAchievementsSublevel.get(key).catch(() => null)) as StoredSchema | null;
  const language = await steamLanguage();
  const game = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
  const appId = game ? resolveSteamAppId(game) : shop === "steam" ? objectId : null;
  // Esquema de outro AppID (jogo identificado de novo, ou identificado depois): não vale.
  const sameApp = !appId || !stored?.schemaAppId || stored.schemaAppId === appId;
  const valid = stored?.schemaVersion === SCHEMA_VERSION && stored.language === language && stored.achievements?.length && sameApp;
  if (valid && !force && Date.now() - (stored.updatedAt ?? 0) < SCHEMA_TTL) return stored.achievements;
  const facts = `${appId ?? ""}|${game?.executablePath ?? ""}`;
  const failure = failures.get(key);
  if (!force && failure?.facts === facts && Date.now() < failure.until) return sameApp ? stored?.achievements ?? [] : [];
  let schema: SteamAchievement[] | null = null;
  let source: SchemaSource = "none";
  let retry = FAILURE_RETRY;
  if (appId) {
    try {
      schema = await fetchSteamSchema(appId, language);
      if (schema) source = "steam";
      if (schema) empty.delete(key);
      else empty.add(key);
    } catch (error) {
      retry = NETWORK_RETRY;
      achievementsLogger.warn("Esquema da Steam indisponível", appId, error instanceof Error ? error.message : error);
    }
  }
  if (!schema && game) {
    schema = readEmulatorSchema(game, language);
    if (schema) source = "emulator";
  }
  if (!schema) {
    failures.set(key, { until: Date.now() + retry, facts });
    // Esquema antigo (de outra versão/idioma) ainda é melhor que nada.
    return stored?.achievements ?? [];
  }
  failures.delete(key);
  // Mantém ícones já baixados quando a URL remota não mudou.
  const previous = new Map((stored?.achievements ?? []).map((item) => [item.name, item]));
  const merged = schema.map((item) => {
    const old = previous.get(item.name);
    if (old?.icon?.startsWith("local:") && path.basename(old.icon) === path.basename(item.icon)) {
      return { ...item, icon: old.icon, icongray: old.icongray };
    }
    return item;
  });
  await withAchievementLock(key, async () => {
    // Relê dentro da fila: os desbloqueios podem ter mudado durante o download.
    const current = (await gameAchievementsSublevel.get(key).catch(() => null)) as StoredSchema | null;
    const record: StoredSchema = {
      achievements: merged,
      unlockedAchievements: current?.unlockedAchievements ?? [],
      updatedAt: Date.now(),
      language,
      schemaSource: source,
      schemaVersion: SCHEMA_VERSION,
      schemaAppId: appId,
      ...(current?.resetAt ? { resetAt: current.resetAt } : {}),
      ...(current?.progress ? { progress: current.progress } : {}),
    };
    await gameAchievementsSublevel.put(key, record as GameAchievement);
  });
  achievementsLogger.log("Esquema de conquistas", objectId, source, merged.length, "conquistas");
  if (source === "steam" && appId) {
    void cacheIcons(key, appId, merged).catch((error) => achievementsLogger.warn("Ícones de conquistas", error));
  }
  return merged;
}

/** Nomes e descrições das conquistas guardados em outro idioma: busca de novo, um jogo por vez. */
export async function refreshAchievementLanguage(shouldContinue: () => boolean): Promise<number> {
  const language = await steamLanguage();
  const entries = (await gameAchievementsSublevel.iterator().all()) as unknown as [string, StoredSchema][];
  let updated = 0;
  for (const [key, stored] of entries) {
    if (!stored?.achievements?.length || stored.language === language) continue;
    if (!shouldContinue() || (await steamLanguage()) !== language) break;
    const game = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
    if (!game || game.isDeleted) continue;
    await getAchievementSchema(game.objectId, game.shop).catch(() => null);
    updated++;
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
  if (updated) achievementsLogger.log("Conquistas no idioma escolhido", language, updated, "jogos");
  return updated;
}
