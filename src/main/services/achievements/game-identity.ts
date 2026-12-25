/**
 * Medusa — identificação da instalação de um jogo para as conquistas.
 *
 * Lê só arquivos que a própria instalação traz (nunca altera nada): AppID Steam em
 * steam_appid.txt / steam_settings / .ini de emulador, dados da GOG (goggame-*.info),
 * presença do SDK da Steam (steam_api) e do SDK da GOG Galaxy (Galaxy*.dll).
 * Funciona a partir do executável, de um atalho .lnk ou de um lançador numa subpasta:
 * procura na pasta do executável, em até 2 pastas acima e nas pastas de plugins da Unity.
 */
import fs from "node:fs";
import path from "node:path";
import { shell } from "electron";
import type { Game } from "@types";
import { bitsOf, bitsOfFile, valveSignature, type Bits, type SteamDll } from "./steam-dll";

export interface InstallInfo {
  /** Executável real (atalho .lnk resolvido). */
  executable: string | null;
  /** Pasta do executável e até 2 acima (onde emuladores e lojas guardam arquivos). */
  folders: string[];
  /** AppIDs Steam encontrados, na ordem de confiança, sem repetição. */
  appIds: string[];
  /** De onde veio cada AppID (para o diagnóstico). */
  appIdSources: Record<string, string>;
  /** `clientId`: o número com que o jogo se apresenta ao GOG Galaxy. */
  gog: { gameId: string; name: string | null; clientId?: string | null } | null;
  galaxySdk: boolean;
  /** Emulador no lugar da DLL da GOG (UniverseLAN, Nemirtingas). */
  galaxyEmulator: string | null;
  steamApi: boolean;
  /** Emuladores/cracks reconhecidos pelos arquivos de configuração. */
  emulators: string[];
  /** Pastas com a steam_api do Goldberg/GSE (ou o ColdClientLoader) — onde fica o steam_settings. */
  goldbergDirs: string[];
  /** Pastas com uma steam_api que não é de emulador conhecido (parece a original). */
  originalSteamApiDirs: string[];
  /** Cada steam_api(64).dll do jogo, pelo que há dentro dela. */
  steamDlls: SteamDll[];
  /** De quantos bits são os programas da pasta do jogo: o escolhido primeiro, sem repetição. */
  programBits: Bits[];
}

const readText = (file: string) => {
  try {
    return fs.readFileSync(file, "utf8").replace(/^﻿/, "");
  } catch {
    return null;
  }
};

const exists = (file: string) => {
  try {
    return fs.existsSync(file);
  } catch {
    return false;
  }
};

const listDir = (dir: string) => {
  try {
    return fs.readdirSync(dir);
  } catch {
    return [];
  }
};

/** Resolve atalhos .lnk do Windows (o "executável" do jogo pode ser um atalho). */
function resolveExecutable(executablePath: string | null | undefined): string | null {
  if (!executablePath) return null;
  if (process.platform === "win32" && executablePath.toLowerCase().endsWith(".lnk")) {
    try {
      const target = shell.readShortcutLink(executablePath).target;
      if (target) return target;
    } catch {
      /* atalho inválido: usa o caminho como está */
    }
  }
  return executablePath;
}

/** Arquivos de configuração que identificam cada emulador/crack (só para diagnóstico e caminhos). */
const EMULATOR_MARKERS: { label: string; files: string[]; dirs?: string[] }[] = [
  { label: "CODEX / RUNE", files: ["steam_emu.ini"] },
  { label: "OnlineFix", files: ["OnlineFix.ini", "OnlineFix64.dll", "OnlineFix.dll"] },
  { label: "CreamAPI", files: ["cream_api.ini"] },
  { label: "SmartSteamEmu", files: ["SmartSteamEmu.ini"], dirs: ["SmartSteamEmu"] },
  { label: "ALI213", files: ["ALI213.ini"] },
  { label: "3DM", files: ["3DMGAME.ini"], dirs: ["3DMGAME"] },
  { label: "SKIDROW", files: ["SKIDROW.ini"] },
  { label: "Steam emu (steam_api.ini)", files: ["steam_api.ini"] },
];

/** Na Unreal, a steam_api fica em Engine\\Binaries\\ThirdParty\\Steamworks\\<versão>\\Win64, longe do programa. */
function unrealFolders(exeDir: string) {
  return [exeDir, path.resolve(exeDir, "..", "..", "..")].flatMap((root) => {
    const base = path.join(root, "Engine", "Binaries", "ThirdParty", "Steamworks");
    return listDir(base).flatMap((version) =>
      ["Win64", "Win32"].map((system) => path.join(base, version, system)).filter(exists)
    );
  });
}

const isUnrealProgram = (exeDir: string) => /[\\/]Binaries[\\/]Win(?:64|32)$/i.test(exeDir);

/** Na Unreal, a DLL da GOG fica nos plugins do projeto: <Projeto>\\Plugins\\<plugin>\\Source\\ThirdParty\\<sdk>\\Libraries. */
function unrealPlugins(exeDir: string) {
  const root = isUnrealProgram(exeDir) ? path.resolve(exeDir, "..", "..", "..") : exeDir;
  const projects = listDir(root).map((name) => path.join(root, name)).filter((dir) => exists(path.join(dir, "Binaries")) && exists(path.join(dir, "Plugins")));
  return projects.flatMap((project) => {
    const plugins = listDir(path.join(project, "Plugins")).map((name) => path.join(project, "Plugins", name));
    const kits = plugins.flatMap((plugin) => listDir(path.join(plugin, "Source", "ThirdParty")).map((kit) => path.join(plugin, "Source", "ThirdParty", kit)));
    return [path.join(project, "Binaries", "Win64"), path.join(project, "Binaries", "Win32"), ...kits, ...kits.map((kit) => path.join(kit, "Libraries"))].filter(exists);
  });
}

/** Pastas de plugins da Unity (onde ficam steam_api/Galaxy em jogos Unity). */
function pluginFolders(exeDir: string) {
  const result: string[] = [];
  for (const entry of listDir(exeDir)) {
    if (!entry.toLowerCase().endsWith("_data")) continue;
    const plugins = path.join(exeDir, entry, "Plugins");
    if (!exists(plugins)) continue;
    result.push(plugins);
    for (const arch of ["x86_64", "x86"]) {
      const sub = path.join(plugins, arch);
      if (exists(sub)) result.push(sub);
    }
  }
  return result;
}

/**
 * O que a própria steam_api(64).dll revela: a da Valve não cita pastas de emulador; as de
 * Goldberg/GSE citam "steam_settings", as da CODEX "steam_emu.ini" etc. Lida uma vez por
 * arquivo (cache por caminho + data + tamanho).
 */
const DLL_MARKERS: { label: string; needles: string[] }[] = [
  { label: "Goldberg / GSE", needles: ["steam_settings", "Goldberg", "gbe_fork"] },
  { label: "CODEX / RUNE", needles: ["steam_emu.ini"] },
  { label: "SmartSteamEmu", needles: ["SmartSteamEmu"] },
  { label: "CreamAPI", needles: ["cream_api.ini", "CreamAPI"] },
  { label: "OnlineFix", needles: ["OnlineFix"] },
  { label: "UniverseLAN", needles: ["UniverseLAN"] },
  { label: "Nemirtingas Galaxy", needles: ["NemirtingasGalaxyEmu"] },
];
const DISGUISED = "Emulador da Steam";
/** Os que ficam no lugar da DLL da GOG, e não da Steam. */
const GALAXY_EMULATORS = ["UniverseLAN", "Nemirtingas Galaxy"];
interface DllFacts { emulators: string[]; bits: Bits | null; isValve: boolean }
const UNREAD: DllFacts = { emulators: [], bits: null, isValve: false };
const dllCache = new Map<string, DllFacts>();

const NOT_THE_GAME = /unins|setup|redist|crash|dotnet|dxwebsetup/i;

function programBitsOf(executable: string | null): Bits[] {
  if (!executable) return [];
  const folder = path.dirname(executable);
  const others = listDir(folder).filter((name) => /\.exe$/i.test(name) && !NOT_THE_GAME.test(name)).slice(0, 20);
  const bits = [executable, ...others.map((name) => path.join(folder, name))].map(bitsOfFile);
  return [...new Set(bits.filter((value) => value !== null))];
}

export function readDll(file: string): DllFacts {
  let stat: fs.Stats;
  try {
    stat = fs.statSync(file);
  } catch {
    return UNREAD;
  }
  if (!stat.isFile() || stat.size > 64 * 1024 * 1024) return UNREAD;
  const key = `${file}:${stat.mtimeMs}:${stat.size}`;
  const cached = dllCache.get(key);
  if (cached) return cached;
  let found = UNREAD;
  try {
    const data = fs.readFileSync(file);
    const ascii = data.toString("latin1");
    const wide = data.toString("utf16le");
    const emulators = DLL_MARKERS.filter((marker) => marker.needles.some((needle) => ascii.includes(needle) || wide.includes(needle))).map(
      (marker) => marker.label
    );
    const signature = emulators.length ? null : valveSignature(data);
    // Assinatura copiada: é um emulador se passando pela original. Qual deles, os arquivos ao lado dizem.
    if (signature === "disguised") emulators.push(DISGUISED);
    found = { emulators, bits: bitsOf(data), isValve: signature === "genuine" };
  } catch {
    return UNREAD;
  }
  dllCache.set(key, found);
  return found;
}

const cache = new Map<string, { at: number; info: InstallInfo }>();
const CACHE_MS = 60_000;

/** `fresh`: olha a pasta de novo, sem usar o que foi visto no último minuto. */
export function inspectInstall(game: Pick<Game, "shop" | "objectId" | "executablePath">, fresh = false): InstallInfo {
  const key = `${game.shop}:${game.objectId}:${game.executablePath ?? ""}`;
  const hit = cache.get(key);
  if (!fresh && hit && Date.now() - hit.at < CACHE_MS) return hit.info;
  const info = inspectNow(game);
  cache.set(key, { at: Date.now(), info });
  return info;
}

export function forgetInstallInfo() {
  cache.clear();
}

function inspectNow(game: Pick<Game, "shop" | "objectId" | "executablePath">): InstallInfo {
  const executable = resolveExecutable(game.executablePath);
  const folders: string[] = [];
  if (executable && path.isAbsolute(executable)) {
    let dir = path.dirname(executable);
    // Na Unreal, a pasta do jogo fica 3 acima do programa (<jogo>\\<Projeto>\\Binaries\\Win64).
    const levels = isUnrealProgram(dir) ? 4 : 3;
    for (let i = 0; i < levels && dir !== path.dirname(dir); i++) {
      folders.push(dir);
      dir = path.dirname(dir);
    }
  }

  const appIds: string[] = [];
  const appIdSources: Record<string, string> = {};
  const addId = (id: string | null | undefined, source: string) => {
    const value = (id ?? "").trim();
    if (!/^\d+$/.test(value) || value === "0") return;
    if (!appIds.includes(value)) {
      appIds.push(value);
      appIdSources[value] = source;
    }
  };

  if (game.shop === "steam") addId(game.objectId, "loja Steam");
  addId((game as { libreSteamAppId?: string }).libreSteamAppId, "título casado com a loja Steam");

  let gog: InstallInfo["gog"] = null;
  let galaxySdk = false;
  let galaxyEmulator: string | null = null;
  let steamApi = false;
  const emulators = new Set<string>();
  const goldbergDirs: string[] = [];
  const originalSteamApiDirs: string[] = [];
  const steamDlls: SteamDll[] = [];
  let isGoldbergNamed = false;
  const exeDir = folders[0];
  const scanDirs = exeDir ? [...new Set([...folders, ...pluginFolders(exeDir), ...unrealFolders(exeDir), ...unrealPlugins(exeDir)])] : [];

  for (const dir of scanDirs) {
    const entries = listDir(dir);
    const lower = new Set(entries.map((entry) => entry.toLowerCase()));
    const rel = exeDir ? path.relative(exeDir, dir) || "pasta do jogo" : dir;

    for (const candidate of ["steam_appid.txt", path.join("steam_settings", "steam_appid.txt")]) {
      addId(readText(path.join(dir, candidate))?.split(/\r?\n/)[0], `${candidate} (${rel})`);
    }
    for (const ini of ["steam_emu.ini", "cream_api.ini", "SmartSteamEmu.ini", "OnlineFix.ini", "steam_api.ini", "ALI213.ini", "3DMGAME.ini", "SKIDROW.ini", "ColdClientLoader.ini"]) {
      const text = readText(path.join(dir, ini));
      if (!text) continue;
      for (const match of text.matchAll(/^\s*(?:real_?app_?id|app_?id|fake_?app_?id)\s*=\s*(\d+)/gim)) {
        addId(match[1], `${ini} (${rel})`);
      }
    }

    for (const marker of EMULATOR_MARKERS) {
      if (marker.files.some((file) => lower.has(file.toLowerCase())) || marker.dirs?.some((sub) => lower.has(sub.toLowerCase()))) {
        emulators.add(marker.label);
      }
    }

    for (const dll of ["steam_api.dll", "steam_api64.dll"]) {
      const real = entries.find((entry) => entry.toLowerCase() === dll);
      if (!real) continue;
      steamApi = true;
      const { emulators: found, bits, isValve } = readDll(path.join(dir, real));
      steamDlls.push({ file: path.join(dir, real), bits, isValve, isGoldberg: found.includes("Goldberg / GSE") });
      for (const label of found) emulators.add(label);
      if (found.includes("Goldberg / GSE")) {
        if (!goldbergDirs.includes(dir)) goldbergDirs.push(dir);
      } else if (!found.length && !originalSteamApiDirs.includes(dir)) {
        originalSteamApiDirs.push(dir);
      }
    }
    // Variante "steamclient" do Goldberg/GSE (com loader): a DLL é steamclient(64).dll.
    for (const dll of ["steamclient.dll", "steamclient64.dll"]) {
      const real = entries.find((entry) => entry.toLowerCase() === dll);
      if (!real) continue;
      const { emulators: found } = readDll(path.join(dir, real));
      for (const label of found) emulators.add(label);
      if (found.includes("Goldberg / GSE") && !goldbergDirs.includes(dir)) goldbergDirs.push(dir);
    }
    // steam_settings ao lado de uma DLL da Steam é exclusivo do Goldberg/GSE — a não ser que a DLL seja a da Valve:
    // aí é só o que sobrou de um Goldberg que saiu, ou de um que ainda não foi colocado.
    if (lower.has("steam_settings") || lower.has("steam_interfaces.txt")) isGoldbergNamed = true;
    const here = steamDlls.filter(({ file }) => path.dirname(file) === dir);
    const hasSteamDll = here.length
      ? here.some(({ isValve }) => !isValve)
      : ["steamclient.dll", "steamclient64.dll"].some((dll) => lower.has(dll));
    if ((lower.has("coldclientloader.ini") || (lower.has("steam_settings") && hasSteamDll)) && !goldbergDirs.includes(dir)) {
      goldbergDirs.push(dir);
      emulators.add("Goldberg / GSE");
      const index = originalSteamApiDirs.indexOf(dir);
      if (index >= 0) originalSteamApiDirs.splice(index, 1);
    }
    for (const entry of entries) {
      if (!/^galaxy(?:64)?\.dll$/i.test(entry)) continue;
      galaxySdk = true;
      const label = readDll(path.join(dir, entry)).emulators.find((name) => GALAXY_EMULATORS.includes(name));
      if (!label) continue;
      galaxyEmulator = label;
      emulators.add(label);
    }

    if (!gog) {
      const info = entries.find((entry) => /^goggame-\d+\.info$/i.test(entry));
      if (info) {
        try {
          const data = JSON.parse(readText(path.join(dir, info)) ?? "{}") as { gameId?: string; rootGameId?: string; name?: string; clientId?: string };
          gog = { gameId: String(data.rootGameId ?? data.gameId ?? info.replace(/\D/g, "")), name: data.name ?? null, clientId: data.clientId ? String(data.clientId) : null };
        } catch {
          gog = { gameId: info.replace(/\D/g, ""), name: null };
        }
      }
    }
  }

  // Sem a DLL à vista (numa pasta que não é lida), os arquivos do emulador ainda valem como sinal.
  if (isGoldbergNamed && !steamDlls.some(({ isValve }) => isValve)) emulators.add("Goldberg / GSE");

  // O nome do emulador, visto num arquivo dele, vale mais que "um emulador qualquer".
  if (emulators.size > 1) emulators.delete(DISGUISED);

  return {
    executable, folders, appIds, appIdSources, gog, galaxySdk, galaxyEmulator, steamApi, emulators: [...emulators],
    goldbergDirs, originalSteamApiDirs, steamDlls, programBits: programBitsOf(executable),
  };
}
