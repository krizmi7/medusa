import { dropIconCovers, mergeArt } from "./art/cover-rules";
import { app, BrowserWindow, dialog, net, Notification } from "electron";
import YAML from "yaml";
import path from "node:path";
import fs from "node:fs/promises";
import crypto from "node:crypto";
import { createRequire } from "node:module";
import { db, levelKeys } from "@main/level";
import type { Game, ShopAssets } from "@types";
import { clearUserFolder, forgetDetectedLocation, isOriginalSteamGame, resolveSaveLocation } from "./save-locations";
import { logger } from "./logger";
import { releaseMemorySoon } from "./memory";
import { trackSaveWork } from "./save-work";
import { NativeAddon } from "./native-addon";
import { currentlyOnline, isOnline, onConnectivityChange, reportNetworkFailure } from "./connectivity";
import { isLiteMode } from "./lite-mode";
import { getAchievementSchema, refreshAchievementLanguage, steamLanguage } from "./achievements/achievement-schema";
import { identify, identifySignature, needsIdentify } from "./game-identification";
import { inspectInstall } from "./achievements/game-identity";
import { AchievementWatcherManager } from "./achievements/achievement-watcher-manager";
import { enableAutoSaveAchievements } from "./achievements/achievement-tracking";
import { recordSavePlaytime, syncAccount, syncAccountQuietly } from "./libre-account";
import { DriveError, DriveHealth, guardDrive, withExpiredToken } from "./drive-errors";
import { WindowManager } from "./window-manager";
import { DRIVE_FOLDER_NAME, DRIVE_ROOT, DRIVE_SAVES, LEGACY_DRIVE_FOLDER_NAME } from "./drive-folder";
import { l, lmsg, ln, locale, msg } from "@shared/l";

const resources = app.isPackaged ? process.resourcesPath : path.resolve(__dirname, "../..");
const files = path.join(resources,"libre");
const load = createRequire(path.join(files,"loader.cjs"));
/** Carrega um módulo da pasta libre (motor de saves, catálogo, recomendações). */
export const loadLibre = load;
export const titles: [string,string][] = load("./titles.json");
// Chave dos nomes de jogos em Rust (mesmo resultado do JS, mais rápida) para o catálogo e a busca.
{
  const native = NativeAddon.titles();
  if (native && !load("./title-match.cjs").useNativeKey(native.titleKey)) logger.warn("Chave de nomes em Rust diferente da do JS; usando o JS");
}
export const titleById = new Map(titles);
const data = path.join(app.getPath("userData"),"libre");
const steamAssets = load("./steam-assets.cjs");
/** Idioma/país das consultas à loja Steam (descrições e rótulos das análises no idioma do app). */
const steamContext = async () => {
  const language = await steamLanguage().catch(() => "english");
  return { language, country_code: language === "brazilian" ? "BR" : language === "portuguese" ? "PT" : "US" };
};
const artStore = steamAssets.assetStore(path.join(data, "steam-assets.json"), (url: string, init?: RequestInit) => net.fetch(url, init), steamContext);
/** Metadados Steam já em cache (imagens, tags, análises), sem rede. */
export const steamEntry = (appid: string | null | undefined) => (appid && /^\d+$/.test(appid) ? artStore.peek(appid) : null);
/** Ícone quadrado da Steam (comunidade) para um appid, se já conhecido. */
export function squareIcon(appid: string | null | undefined): string | null {
  const entry = steamEntry(appid);
  return entry?.v === 2 ? entry.icon ?? null : null;
}
/** Estatísticas públicas de conquistas da Steam (lista "Pra platinar"), com cache de 30 dias. */
export const achievementStats = load("./achievement-stats.cjs").achievementStats(
  path.join(data, "steam-achievements.json"),
  (url: string, init?: RequestInit) => net.fetch(url, init),
);
/** Garante metadados (em segundo plano) para estes appids. */
export const requestSteamMeta = (ids: string[]) => artStore.resolve(ids, { wait: false });
export const steamMetaVersion = () => artStore.version();
/** Carrega o cache de imagens/metadados da Steam do disco (vale também sem internet: ícones, capas). */
export const warmSteamCache = async (): Promise<void> => {
  // Modo Lite: nada de metadados da loja em memória (a biblioteca compacta usa só o cache de imagens).
  if (isLiteMode()) return;
  await Promise.all([artStore.ready(), steamTagNames().catch(() => null)]);
  // O índice de nomes é montado em segundo plano (≈1 s em lotes) para o catálogo abrir pronto.
  void nameIndex();
};

/** Nomes das tags da Steam no idioma do app (cache de 30 dias). */
let tagNames: Map<number, string> | null = null;
let tagLanguage: string | null = null;
export async function steamTagNames(): Promise<Map<number, string>> {
  const language = await steamLanguage().catch(() => "english");
  if (tagNames && tagLanguage === language) return tagNames;
  // Um arquivo por idioma: trocar e voltar não baixa de novo, e funciona sem internet.
  const file = path.join(data, `steam-tags-${language}.json`);
  const use = (tags: [number, string][]) => {
    tagLanguage = language;
    return (tagNames = new Map(tags));
  };
  try {
    const cached = JSON.parse(await fs.readFile(file, "utf8")) as { language: string; t: number; tags: [number, string][] };
    if (cached.language === language && Date.now() - cached.t < 30 * 24 * 3600 * 1000) return use(cached.tags);
  } catch { /* sem cache */ }
  if (!(await isOnline())) return new Map();
  try {
    const response = await net.fetch("https://api.steampowered.com/IStoreService/GetTagList/v1/?language=" + language, { signal: AbortSignal.timeout(15000) });
    const tags = ((await response.json())?.response?.tags ?? []).map((tag: { tagid: number; name: string }) => [tag.tagid, tag.name] as [number, string]);
    if (tags.length) {
      await fs.mkdir(data, { recursive: true });
      await fs.writeFile(file, JSON.stringify({ language, t: Date.now(), tags }));
      return use(tags);
    }
  } catch (error) {
    logger.warn("Nomes das tags da Steam indisponíveis", error);
  }
  return new Map();
}

/**
 * Idioma trocado: gêneros, descrições e nomes das conquistas que vieram da Steam no idioma anterior
 * são buscados de novo, em segundo plano. Também roda ao abrir (só refaz o que estiver em outro idioma).
 */
export async function refreshSteamLanguage({ changed = false } = {}): Promise<void> {
  if (isLiteMode()) return;
  try {
    if (changed) {
      await steamTagNames();
      notifyCatalogueUpdated();
      if (prefetching) await prefetching;
      void prefetchArt();
    }
    if (await isOnline()) await refreshAchievementLanguage(() => currentlyOnline() && !isLiteMode());
  } catch (error) {
    logger.warn("Textos da Steam no idioma novo", error);
  }
}

/** Avisa a página inicial que o catálogo/recomendações mudaram (agrupa avisos seguidos). */
let catalogueTimer: NodeJS.Timeout | null = null;
export function notifyCatalogueUpdated() {
  if (catalogueTimer) clearTimeout(catalogueTimer);
  catalogueTimer = setTimeout(() => {
    for (const window of BrowserWindow.getAllWindows()) {
      if (!window.isDestroyed()) window.webContents.send("on-catalogue-updated");
    }
  }, 1500);
}
/** Troca as URLs de imagem pelas resolvidas na loja Steam (com cache local). */
/**
 * Localizador de capas (libre/cover-resolver.cjs): para o que a loja Steam não resolve como app —
 * pacotes/bundles da Steam (ex.: GTA: The Trilogy, pacote 817628) e jogos fora da Steam (ex.: GTA VI,
 * capa da página do jogo na Wikipédia). Resultados em cache; listas buscam em segundo plano e
 * avisam a interface quando acham.
 */
export const coverResolver = load("./cover-resolver.cjs").createCoverResolver({
  file: path.join(data, "cover-resolver.json"),
  fetch: (url: string, init?: RequestInit) => net.fetch(url, init),
  context: steamContext,
  appArt: (ids: string[]) => artStore.resolve(ids),
  onUpdate: () => notifyCatalogueUpdated(),
  log: (...args: unknown[]) => logger.info("Capas:", ...args),
});
type ArtItem = { objectId?: string; id?: string; title?: string; libraryImageUrl?: string | null };
/** Itens que a loja Steam não resolveu: ID que a loja disse não ser app, ou sem ID e sem imagem. */
const needsCover = (item: ArtItem) => {
  const id = String(item.objectId ?? item.id ?? "");
  return /^\d+$/.test(id) ? artStore.isMiss(id) : !item.libraryImageUrl && !!item.title;
};
export const withArt = async <T>(items: T[], options?: { searchTitles?: boolean }): Promise<T[]> => {
  const resolved = await steamAssets.withArt(artStore, items, options);
  try {
    // Página de um jogo (searchTitles ≠ false): espera a capa; listas: segundo plano.
    return await coverResolver.apply(resolved, { needsArt: needsCover, wait: options?.searchTitles !== false });
  } catch (error) {
    logger.warn("Localizador de capas falhou", error);
    return resolved;
  }
};
/** Texto, ficha e capas para a página de um jogo que não tem "appdetails" na Steam. */
export const coverDetails = (objectId: string, title: string, language: string) => coverResolver.details(objectId, title, language);
/**
 * Índice de nomes da loja Steam para identificar os jogos das fontes sem rede: nomes da loja
 * (lista de jogos publicada no código aberto do Hydra Launcher, MIT — ver libre/THIRD-PARTY-HYDRA.txt)
 * + índice dos manifestos de saves (inclui jogos novos e retirados da loja). Montado uma vez, em lotes.
 */
type NameIndex = { size: number; name: (id: string) => string | null; has: (id: string) => boolean };
let nameIndexJob: Promise<NameIndex> | null = null;
export function nameIndex(): Promise<NameIndex> {
  if (!nameIndexJob) {
    nameIndexJob = (async () => {
      const started = Date.now();
      // Em Rust: lê as duas listas e monta o índice numa thread de trabalho (o processo principal
      // segue atendendo a interface). Mesma ordem de prioridade: nomes da loja, depois os títulos.
      const native = NativeAddon.titles();
      if (native) {
        try {
          const built = await native.buildNameIndex([path.join(files, "steam-names.json"), path.join(files, "titles.json")]);
          for (const warning of built.warnings) logger.warn("Lista de nomes da loja indisponível", warning);
          const index = load("./title-match.cjs").wrapNameIndex(built);
          logger.info("Índice de nomes da loja pronto (Rust)", index.size, Date.now() - started + " ms");
          return index;
        } catch (error) {
          logger.warn("Índice de nomes em Rust falhou; montando em JS", error);
        }
      }
      const lists: [string, string][][] = [];
      try { lists.push(JSON.parse(await fs.readFile(path.join(files, "steam-names.json"), "utf8"))); }
      catch (error) { logger.warn("Lista de nomes da loja indisponível", error); }
      lists.push(titles);
      const index = await load("./title-match.cjs").buildNameIndex(lists);
      logger.info("Índice de nomes da loja pronto", index.size, Date.now() - started + " ms");
      return index;
    })();
  }
  return nameIndexJob;
}

/**
 * Modo Lite: devolve a memória dos caches que só a interface completa usa — catálogo montado,
 * índice de ~130 mil nomes da loja, metadados/imagens da loja e recomendações. Tudo é refeito sob
 * demanda quando a interface completa volta.
 */
export async function releaseBackgroundMemory() {
  nameIndexJob = null;
  tagNames = null;
  tagLanguage = null;
  store.releaseCatalogue?.();
  await artStore.release?.();
  const { releaseRecommendations } = await import("./recommendations");
  releaseRecommendations();
}
/** Metadados da loja já em cache para um appid (nome, tags, análises, lançamento). */
const cachedMeta = (appid: string) => {
  const entry = steamEntry(appid);
  return entry?.v === 2 ? entry.meta ?? null : null;
};
export const store = load("./catalogue.cjs").sourceStore(path.join(data,"sources"), {
  index: nameIndex,
  aliases: () => artStore.aliases(),
  meta: cachedMeta,
  tagName: (tag: number) => tagNames?.get(tag) ?? null,
  // Imagens já em cache (sem rede): base da capa provisória de jogos sem arte própria.
  art: (appid: string) => {
    const entry = steamEntry(appid);
    return entry && (entry.hero || entry.capsule || entry.cover) ? { hero: entry.hero, capsule: entry.capsule, cover: entry.cover, library: entry.library } : null;
  },
  onBuilt: () => releaseMemorySoon("catálogo montado"),
});
/**
 * Em segundo plano: imagens e metadados (gêneros, análises, ícone) de todos os jogos das fontes
 * ativas e da biblioteca. Quando termina, avisa a página inicial para refazer as recomendações.
 */
let prefetching: Promise<void> | null = null;
export function prefetchArt(): Promise<void> {
  if (prefetching) return prefetching;
  prefetching = (async () => {
    try {
      if (isLiteMode() || !(await isOnline())) return;
      await artStore.ready();
      const before = artStore.version();
      const aliasesBefore = artStore.aliases().version;
      const catalogue = await store.catalogue(await activeSources());
      const { gamesSublevel } = await import("@main/level");
      const library = (await gamesSublevel.values().all())
        .filter((game) => !game.isDeleted)
        .map((game) => (game.shop === "steam" ? game.objectId : (game as Game & { libreSteamAppId?: string }).libreSteamAppId))
        .filter((id): id is string => !!id);
      const ids = [...new Set([...library, ...(catalogue.ids() as string[])])].filter((id) => /^\d+$/.test(id));
      if (ids.length) {
        await artStore.resolve(ids, { wait: false });
        await artStore.idle();
      }
      logger.info("Capas e metadados pré-carregados", ids.length);
      if (artStore.version() !== before || aliasesBefore !== artStore.aliases().version) notifyCatalogueUpdated();
    } catch (e) { logger.error("Falha ao pré-carregar capas", e); }
    finally { prefetching = null; }
  })();
  return prefetching;
}

/**
 * Títulos das fontes que não casaram com nenhum appid pelo nome (ex.: jogos fora do índice local):
 * busca um por vez na loja Steam, devagar e em segundo plano, com cache (inclusive dos "não achou").
 * A cada 50 encontrados a página inicial é avisada para incluir os novos jogos nas recomendações.
 */
let matchingTitles = false;
export async function matchUnknownTitles() {
  if (matchingTitles || isLiteMode()) return;
  matchingTitles = true;
  try {
    if (!(await isOnline())) return;
    const catalogue = await store.catalogue(await activeSources());
    const titles: string[] = catalogue.unmatched?.() ?? [];
    if (!titles.length) return;
    logger.info("Casando títulos das fontes com a loja Steam", titles.length);
    let notified = 0;
    const result = await artStore.searchSlowly(titles, {
      delayMs: 1500,
      shouldContinue: () => currentlyOnline() && !isLiteMode(),
      onFound: (found: number) => {
        if (found - notified >= 50) {
          notified = found;
          void prefetchArt();
        }
      },
    });
    logger.info("Títulos das fontes casados com a Steam", result);
    if (result.found) {
      // Junta de vez os títulos recém-casados ao catálogo (durante a busca ele é refeito no máximo a cada 3 min).
      await store.catalogue(await activeSources(), { fresh: true });
      notifyCatalogueUpdated();
      void prefetchArt();
    }
  } catch (error) {
    logger.warn("Casamento de títulos interrompido", error);
  } finally {
    matchingTitles = false;
  }
}

/**
 * Atualiza as fontes instaladas (requisição condicional: só baixa o que mudou).
 * Devolve, por jogo (appid/ID do catálogo), quantos downloads novos apareceram.
 */
let lastSourcesRefresh = 0;
let refreshingSources: Promise<Map<string, number>> | null = null;
export function refreshSources({ force = false } = {}): Promise<Map<string, number>> {
  if (refreshingSources) return refreshingSources;
  refreshingSources = (async () => {
    const added = new Map<string, number>();
    // Modo Lite: as fontes só são relidas quando o usuário pede (botão Sincronizar).
    if (isLiteMode() && !force) return added;
    if (!force && Date.now() - lastSourcesRefresh < 60 * 60 * 1000) return added;
    // Sem internet ainda dá para reler as fontes importadas de arquivo.
    const online = await isOnline();
    const { downloadSourcesSublevel } = await import("@main/level");
    let changed = false;
    const newRows: { title: string; steamId: string | null; downloadSourceId: string }[] = [];
    for (const source of await downloadSourcesSublevel.values().all()) {
      if (!online && !String(source.url).startsWith("file:")) continue;
      try {
        const result = await store.refresh(source.url);
        if (result.meta) {
          await downloadSourcesSublevel.put(source.id, {
            ...source,
            name: result.meta.name ?? source.name,
            downloadCount: result.meta.downloadCount ?? source.downloadCount,
            status: source.status,
          });
        }
        if (result.changed) {
          changed = true;
          newRows.push(...result.added);
        }
      } catch (error) {
        logger.warn("Fonte não atualizada", source.url, error instanceof Error ? error.message : error);
      }
    }
    if (online) lastSourcesRefresh = Date.now();
    if (changed) {
      // Conta as opções novas por jogo usando o catálogo já atualizado.
      const catalogue = await store.catalogue(await activeSources(), { fresh: true });
      const fresh = new Set(newRows.map((row) => row.downloadSourceId + ":" + row.title));
      for (const id of catalogue.ids() as string[]) {
        const count = (catalogue.rows(id) as { title: string; downloadSourceId: string }[])
          .filter((row) => fresh.has(row.downloadSourceId + ":" + row.title)).length;
        if (count) added.set(id, count);
      }
      notifyCatalogueUpdated();
      void prefetchArt();
      // Jogos novos nas fontes: tenta casar com a loja já (sem esperar o próximo início do app).
      if (online) setTimeout(() => void matchUnknownTitles(), 30_000);
    }
    return added;
  })().finally(() => { refreshingSources = null; });
  return refreshingSources;
}

const cloud = load("./cloud.cjs");
const rclone = path.join(files,"rclone.exe");
const config = path.join(data,"rclone.conf");
export const driveConfigPath = config;
/**
 * Rclone em segundo plano compartilhado por saves, perfil e conta: mantém login e pastas em
 * memória (0,3–1 s por operação em vez de 1,3–17 s). Volta sozinho ao modo antigo se falhar.
 */
const rcloneRc = load("./rclone-rc.cjs").createRclone({
  rclone, config,
  flags: ["--tpslimit", "8", "--low-level-retries", "5", "--contimeout", "15s", "--timeout", "60s"],
  log: (message: string) => logger.info("Rclone:", message),
});
app.on("will-quit", () => rcloneRc.stop());

const RENEW_INTERVAL = 5 * 60 * 1000;
let lastRenewal = 0;
let renewing: Promise<boolean> | null = null;
/** Faz o Rclone pedir outro acesso ao Google com a autorização que a pessoa já deu. */
function renewDriveAccess(): Promise<boolean> {
  if (renewing) return renewing;
  if (Math.abs(Date.now() - lastRenewal) < RENEW_INTERVAL) return Promise.resolve(false);
  lastRenewal = Date.now();
  renewing = (async () => {
    // O processo em segundo plano guarda o acesso antigo na memória e regravaria o arquivo.
    rcloneRc.stop();
    const fresh = withExpiredToken(await fs.readFile(config, "utf8"));
    if (!fresh) return false;
    const temp = config + "." + crypto.randomUUID() + ".tmp";
    try {
      await fs.writeFile(temp, fresh, { mode: 0o600 });
      await fs.rename(temp, config);
    } finally {
      await fs.rm(temp, { force: true });
    }
    logger.info("Drive: acesso recusado pelo Google; pedindo outro");
    return true;
  })()
    .catch((error) => {
      logger.warn("Drive: renovar o acesso", error);
      return false;
    })
    .finally(() => { renewing = null; });
  return renewing;
}

let lastDriveNotice = 0;
const driveHealth = new DriveHealth((state, before) => {
  WindowManager.sendToAppWindows("on-drive-state");
  // Falhas que passam sozinhas aparecem no cartão; as que precisam da pessoa também avisam.
  if (state.message && state.problem !== "rede" && state.problem !== "limite" && currentlyOnline()) {
    lastDriveNotice = Date.now();
    new Notification({ title: "Google Drive", body: l(state.message) }).show();
  }
  // Voltou a funcionar: envia o que ficou para trás.
  if (state.status === "ok" && before.status === "erro") void processPendingSaves();
});
/** Todo pedido ao Drive passa por aqui: o resultado aparece nas telas, e o erro sai explicado. */
const driveClient = {
  cli: guardDrive({
    run: (args) => rcloneRc.cli(args),
    renew: renewDriveAccess,
    health: driveHealth,
    log: (text, error) => logger.error(text, error),
  }),
};
/** Situação do Drive e, se pedido, se o save deste jogo ainda não subiu. */
export async function driveState(game?: Pick<Game, "shop" | "objectId">) {
  const enabled = process.platform === "win32" && (await preferences()).drive;
  const pending = game ? (await readPending())[levelKeys.game(game.shop, game.objectId)] : undefined;
  const { status, message } = driveHealth.state;
  return { enabled, online: currentlyOnline(), status, message, isPending: enabled && pending?.phase === "after" };
}
// O cache de imagens grava agrupado (15–60 s); ao sair, grava o que faltava.
app.on("will-quit", () => { artStore.flushSync?.(); coverResolver.flushSync?.(); });
/**
 * A pasta do Medusa no Drive é "Medusa Launcher" (versões de teste usavam outro nome). Na primeira operação
 * com o Drive de cada sessão: se só a antiga existe, ela é renomeada (no próprio Drive, instantâneo);
 * se as duas existem (ex.: outro PC ainda com o Medusa antigo), o conteúdo da antiga é juntado à
 * nova sem sobrescrever nada. Se falhar, a operação com o Drive falha também (e tenta de novo na
 * próxima), para os saves nunca irem para uma pasta nova e vazia enquanto a antiga tem o histórico.
 */
let driveFolderReady: Promise<void> | null = null;
export function ensureDriveFolder(): Promise<void> {
  driveFolderReady ??= migrateDriveFolder().catch((error) => {
    driveFolderReady = null;
    if (error instanceof DriveError) throw error;
    const detail = (error instanceof Error ? error.message : String(error)).split("\n")[0];
    throw Error(`Não foi possível renomear a pasta "${LEGACY_DRIVE_FOLDER_NAME}" para "${DRIVE_FOLDER_NAME}" no Google Drive: ${detail}`);
  });
  return driveFolderReady;
}
/** A conta do Drive mudou: confere de novo a pasta antiga na próxima operação. */
function resetDriveFolderCheck() {
  driveFolderReady = null;
  lastRenewal = 0;
  driveHealth.forget();
}
async function migrateDriveFolder() {
  const listing = await driveClient.cli(["lsf", "pessoal:", "--dirs-only"]);
  const folders = new Set(listing.split(/\r?\n/).map((name: string) => name.replace(/\/$/, "")).filter(Boolean));
  if (!folders.has(LEGACY_DRIVE_FOLDER_NAME)) return;
  const legacy = "pessoal:" + LEGACY_DRIVE_FOLDER_NAME;
  if (!folders.has(DRIVE_FOLDER_NAME)) {
    logger.info(`Drive: renomeando a pasta ${LEGACY_DRIVE_FOLDER_NAME} para ${DRIVE_FOLDER_NAME}`);
    await driveClient.cli(["moveto", legacy, DRIVE_ROOT]);
  } else {
    logger.info(`Drive: juntando a pasta ${LEGACY_DRIVE_FOLDER_NAME} à ${DRIVE_FOLDER_NAME}`);
    // Nada na pasta nova é sobrescrito; o que já existe nela fica, e a cópia antiga continua na pasta antiga.
    await driveClient.cli(["move", legacy, DRIVE_ROOT, "--ignore-existing"]);
    // Remove só as pastas que ficaram vazias (a antiga inteira, se tudo foi movido).
    await driveClient.cli(["rmdirs", legacy]).catch(() => undefined);
  }
  await rcloneRc.call("fscache/clear", {}).catch(() => undefined);
  logger.info("Drive: pasta do Medusa pronta em " + DRIVE_ROOT);
}
/** Executa um comando do Rclone na conta "pessoal" do Medusa (via processo em segundo plano). */
export const driveRun = async (args: string[]): Promise<string> => {
  await ensureDriveFolder();
  return driveClient.cli(args);
};
const prefs = () => db.get<string,{drive:boolean; catalogue:boolean}>("libre.preferences",{valueEncoding:"json"});
export async function preferences() { return (await prefs()) ?? { drive:false, catalogue:false }; }
export async function setPreference(field:"drive"|"catalogue", value:boolean, credentials?: { clientId?: string; clientSecret?: string }) {
  const p=await preferences();
  if(field==="drive" && value) {
    await fs.mkdir(data,{recursive:true});
    const names: string = await cloud.run(rclone, ["listremotes", "--config", config]);
    const existing = names.split(/\s+/).includes("pessoal:");
    const clientId = credentials?.clientId?.trim();
    const secret = credentials?.clientSecret?.trim();
    const remoteRoot = DRIVE_SAVES;
    if (!clientId || !secret) {
      if (!existing) throw Error("Configure seu próprio Client ID do Google Drive nas opções abaixo.");
      await ensureDriveFolder();
      await cloud.run(rclone, ["mkdir", remoteRoot, "--config", config]);
    } else {
      const candidate = path.join(data, "rclone-" + crypto.randomUUID() + ".conf");
      try {
        try { await fs.copyFile(config, candidate); }
        catch (error) { if ((error as NodeJS.ErrnoException).code !== "ENOENT") throw error; }
        if (existing) await cloud.run(rclone, ["config", "delete", "pessoal", "--config", candidate]);
        try {
          await cloud.run(rclone, ["config", "create", "pessoal", "drive", "scope", "drive.file",
            "client_id", clientId, "client_secret", secret, "--config", candidate]);
        } catch { throw Error("A autorização do Google Drive falhou ou expirou. A conexão anterior foi preservada."); }
        // Confere o acesso sem criar nada (a pasta é criada depois da migração da pasta antiga).
        await cloud.run(rclone, ["lsf", "pessoal:", "--dirs-only", "--config", candidate]);
        rcloneRc.stop();
        await fs.rename(candidate, config);
      } finally { await fs.rm(candidate, { force: true }); }
      resetDriveFolderCheck();
      await ensureDriveFolder();
      await cloud.run(rclone, ["mkdir", remoteRoot, "--config", config]);
    }
  }
  await db.put("libre.preferences",{...p,[field]:value},{valueEncoding:"json"});
  if (field === "drive") {
    if (!value) driveHealth.forget();
    // Ligado ou desligado aqui: um pedido antigo do assistente não vale mais.
    await driveLink.clearRequest(data).catch(() => undefined);
    await publishDriveStatus();
  }
  if (field === "drive" && value) {
    // Conta conectada: procura o PERFIL.json no Drive e aplica (ou envia o perfil local, se não houver).
    const profile = await import("./libre-profile");
    if (credentials?.clientId) await profile.forgetDriveAccount();
    try { await profile.pullProfile(); } catch (e) { logger.error("Perfil: ao conectar o Google Drive", e); }
    // Conta conectada: traz do Drive a biblioteca, as conquistas e as fontes (juntando com as deste PC).
    try { await syncAccount({ force: true }); } catch (e) { logger.error("Conta: ao conectar o Google Drive", e); }
    // Em segundo plano: os saves dos jogos jogados com o Drive desligado.
    void processPendingSaves();
  }
  return preferences();
}
const driveLink = load("./drive-link.cjs") as {
  pendingRequest(dir: string): Promise<boolean>;
  clearRequest(dir: string): Promise<void>;
  writeStatus(dir: string, enabled: boolean): Promise<boolean>;
};
/** Deixa o Assistente do Google Drive saber se a opção está ligada (sem dados da conta). */
export async function publishDriveStatus() {
  await driveLink.writeStatus(data, (await preferences()).drive)
    .catch((error) => logger.warn("Drive: estado para o assistente", error));
}
/**
 * O Assistente do Google Drive conectou uma conta com a Medusa fechada: liga a opção e junta os dados,
 * como se a conexão tivesse sido feita nos Ajustes. Sem internet, o pedido fica para a próxima vez.
 */
export async function applyAssistantRequest() {
  try {
    if (!(await driveLink.pendingRequest(data))) return;
    if (!(await driveKeyInfo()).configured) return await driveLink.clearRequest(data);
    const { forgetDriveAccount } = await import("./libre-profile");
    await forgetDriveAccount();
    resetDriveFolderCheck();
    await setPreference("drive", true);
    new Notification({ title: l("Google Drive conectado"), body: l("Os saves agora são guardados no seu Google Drive.") }).show();
  } catch (error) {
    logger.warn("Drive: pedido do assistente fica para a próxima abertura", error);
  }
}
const norm = (x: string) => x.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
const compact = (x: string) => norm(x).replace(/ /g, "");
let manifestIndex: Map<string, string> | null = null;
/** Nome do jogo no manifesto do Ludusavi (onde ficam os saves). */
export async function resolveSaveTitle(game: Pick<Game, "shop" | "objectId" | "title">): Promise<string | null> {
  const direct = game.shop === "steam" ? titleById.get(game.objectId) : undefined;
  if (direct) return direct;
  if (!manifestIndex) {
    manifestIndex = new Map();
    for (const [, name] of titles) { manifestIndex.set(norm(name), name); manifestIndex.set(compact(name), name); }
  }
  const t = game.title ?? "";
  const split = t.replace(/[_.]+/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
  const byName = manifestIndex.get(norm(t)) ?? manifestIndex.get(compact(t)) ?? manifestIndex.get(norm(split));
  if (byName) return byName;
  // Ultimo recurso: acha o jogo na loja Steam pelo nome e usa o appid.
  try {
    const appid = (game as { libreSteamAppId?: string }).libreSteamAppId ?? (await artStore.resolveTitles([t]))[t];
    if (appid && titleById.has(appid)) return titleById.get(appid)!;
  } catch { /* offline */ }
  return null;
}
const warned = new Set<string>();
function notifyOnce(key: string, body: string) {
  if (warned.has(key)) return;
  warned.add(key);
  new Notification({ title: "Cloud Save", body }).show();
}
/** Pasta remota estavel por jogo (mesmo nome em qualquer PC/loja). */
const remoteKey = (saveTitle: string) => {
  const slug = norm(saveTitle).replace(/ /g, "-").slice(0, 60) || "jogo";
  return slug + "-" + crypto.createHash("sha1").update(saveTitle).digest("hex").slice(0, 8);
};
type SaveChoice = {
  heads: { id: string; date?: string }[];
  hasLocal: boolean;
  options?: import("./save-choice").SaveOption[];
};
// Só é lido na primeira sincronização de saves (~4 MB na memória).
let pathRulesCache: Record<string, Record<string, string[]>> | null = null;
const pathRules = () => (pathRulesCache ??= load("./save-rules.json") as Record<string, Record<string, string[]>>);

/** Conflito: janela com um cartão por versão (data, tamanho, progresso), como a da Steam. */
async function chooseSave(game: Pick<Game, "title" | "shop" | "objectId">, choice: SaveChoice) {
  if (choice.options?.length) {
    const { askSaveChoice } = await import("./save-choice");
    return askSaveChoice(game, choice.options);
  }
  return chooseSaveDialog(game.title, choice);
}

async function chooseSaveDialog(gameTitle: string, { heads, hasLocal }: SaveChoice) {
  const choices = [
    ...(hasLocal ? [{ id: "local", label: l("Usar o save deste PC") }] : []),
    ...heads.map((head) => ({ id: head.id, label: "Drive · " + (head.date ? new Date(head.date).toLocaleString(locale()) : head.id.slice(0, 8)) + " (" + head.id.slice(0, 6) + ")" })),
  ];
  const { response } = await dialog.showMessageBox({
    type: "warning", title: l("Conflito de saves"),
    message: l("Há versões diferentes de “{{jogo}}”.", { jogo: gameTitle }),
    detail: l("Escolha a versão que deve valer. O Medusa vai manter uma cópia de recuperação e as versões anteriores no Drive."),
    buttons: [l("Decidir depois"), ...choices.map((choice) => choice.label)], defaultId: 0, cancelId: 0, noLink: true,
  });
  return choices[response - 1]?.id;
}

/** Textos das etapas mostradas na janela de abertura/fechamento do jogo. */
export const saveStepText: Record<string, string> = {
  local: msg("Lendo o save deste PC"),
  drive: msg("Consultando o Google Drive"),
  download: msg("Baixando o save do Google Drive"),
  compare: msg("Comparando o save local com o da nuvem"),
  apply: msg("Aplicando o save do Drive no jogo"),
  upload: msg("Enviando o save para o Google Drive"),
  verify: msg("Conferindo o envio no Google Drive"),
};
/** Resultado final em uma frase, para a janela de abertura/fechamento. */
export const saveResultText: Record<string, string> = {
  enviado: msg("Save enviado e conferido no Google Drive"),
  restaurado: msg("Save do Google Drive aplicado"),
  "restaurado-arquivos": msg("Save do Google Drive aplicado (sem Registro)"),
  "em-dia": msg("Save em dia com o Google Drive"),
  mesclado: msg("Save do Drive combinado com o deste PC"),
  "remoto-novo": msg("O Drive tem uma versão mais nova: será combinada ao abrir o jogo"),
  local: msg("Primeira vez: o save será enviado ao fechar o jogo"),
  "local-novo": msg("O save deste PC é o mais novo — será enviado ao fechar o jogo"),
  "sem-save": msg("Nenhum save ainda — será enviado ao fechar o jogo"),
  "sem-backup": msg("O Drive ainda não tem backup deste jogo"),
  conflito: msg("Versões diferentes guardadas para você escolher"),
  adiado: msg("Escolha adiada — nada foi alterado"),
  offline: msg("Sem internet: o save será conferido com o Drive quando a conexão voltar"),
  desligado: msg("Google Drive desligado"),
  "sem-manifesto": msg("Pasta de saves desconhecida"),
};
type SavePhase = "before" | "after" | "manual" | "restore";
/** Sincroniza o save de um jogo. Fechar a Medusa no meio espera terminar (save-work.ts). */
export function gameSave(game: Pick<Game, "shop" | "objectId" | "title" | "executablePath">, phase: SavePhase,
  onStep?: (text: string) => void, revision?: string, isQuiet = false): Promise<string> {
  return trackSaveWork(syncGameSave(game, phase, onStep, revision, isQuiet));
}
async function syncGameSave(game: Pick<Game, "shop" | "objectId" | "title" | "executablePath">, phase: SavePhase,
  onStep?: (text: string) => void, revision?: string, isQuiet = false): Promise<string> {
  if (process.platform !== "win32") return "desligado";
  if (!(await preferences()).drive) {
    // Jogado com o Drive desligado: o save sobe quando a pessoa ligar.
    if (phase === "after") await markPendingSave(game, phase);
    return "desligado";
  }
  // Sem internet: não tenta o Drive (nada de esperar timeouts nem mostrar erro). O jogo abre/fecha
  // normalmente e a sincronização fica pendente para quando a conexão voltar.
  if (phase === "before" || phase === "after") {
    if (!(await isOnline())) {
      await markPendingSave(game, phase);
      return "offline";
    }
  } else if (!(await isOnline())) {
    throw Error("Sem internet. A sincronização com o Google Drive volta sozinha quando a conexão retornar.");
  }
  const canonical = await resolveSaveTitle(game);
  const location = await resolveSaveLocation(game, canonical, manifestFilesCached);
  const custom = location.source !== "manifest" && location.globs.length ? location : null;
  const title = canonical ?? (custom ? game.title.trim() : null);
  if (!title) {
    if (phase === "after") notifyOnce("nf:" + game.objectId, l("A Medusa ainda não achou os saves de “{{jogo}}”. Ela procura de novo depois de cada partida; você também pode escolher a pasta na aba Saves.", { jogo: game.title }));
    // Sem saber onde o jogo salva, não há o que esperar para enviar.
    await clearPendingSave(game);
    return "sem-manifesto";
  }
  const folder = custom?.specs[0]?.dir;
  const home = app.getPath("home");
  const executable = game.executablePath;
  const roots = {
    roaming: app.getPath("appData"), local: process.env.LOCALAPPDATA || path.join(home, "AppData", "Local"),
    low: path.join(home, "AppData", "LocalLow"), documents: app.getPath("documents"), savedGames: path.join(home, "Saved Games"),
    install: executable && path.isAbsolute(executable) ? path.dirname(executable) : undefined,
    custom: folder && path.isAbsolute(folder) ? folder : undefined,
  };
  const specDirs = custom?.specs.map((spec) => path.resolve(spec.dir).toLowerCase()) ?? [];
  const allow = (kind: string, relative: string) => {
    const name = relative.replaceAll("\\", "/").toLowerCase();
    if ((pathRules()[title]?.[kind] ?? []).some((rule) => path.posix.matchesGlob(name, rule) || path.posix.matchesGlob(name, rule + "/**"))) return true;
    // Pastas achadas pela Medusa (motor do jogo, última partida, pasta escolhida): restaurar ali é seguro.
    const base = (roots as Record<string, string | undefined>)[kind];
    if (!base) return false;
    const target = path.resolve(base, relative).toLowerCase();
    return specDirs.some((dir) => target === dir || target.startsWith(dir + path.sep));
  };
  const idle = async () => {
    const { gamesPlaytime } = await import("./process-watcher");
    if (gamesPlaytime.has(levelKeys.game(game.shop, game.objectId))) return false;
    if (!executable) return true;
    const fullPath = path.normalize(executable).toLowerCase();
    const processes = await NativeAddon.listProcesses();
    if (!processes.length) throw Error("Não foi possível verificar os processos do Windows. Tente novamente.");
    return !processes.some((item) => item.exe && path.normalize(item.exe).toLowerCase() === fullPath);
  };
  const engine = cloud.newEngine({
    ludusavi: path.join(resources, "ludusavi", "ludusavi.exe"), rclone,
    config: path.join(app.getPath("userData"), "ludusavi"), storage: path.join(data, "saves"),
    remote: DRIVE_SAVES, rcloneConfig: config, rcloneClient: driveClient,
    parseYaml: YAML.parse, roots, allow, customFolder: roots.custom, customFiles: custom?.globs.map((glob) => glob.replaceAll("\\", "/")) ?? null, idle,
    choose: (options: SaveChoice) => chooseSave(game, options),
    progressOf: async (files: { path: string; original: string }[]) => {
      const { saveProgressOf } = await import("./save-choice");
      return saveProgressOf({ ...game, winePrefixPath: (game as Game).winePrefixPath ?? null }, files);
    },
    onStep: (name: string) => { logger.info("Cloud Save etapa", game.title, phase, name); onStep?.(saveStepText[name] ? l(saveStepText[name]) : name); },
  });
  let status: string;
  try {
    // Versões do mesmo jogo: cada uma sincroniza na própria pasta do Drive (a principal, na de sempre).
    const { cloudSaveSuffix } = await import("./game-versions");
    const suffix = await cloudSaveSuffix(game).catch(() => "");
    await ensureDriveFolder();
    status = await engine.sync({ shop: "jogo", id: remoteKey(title) + suffix, title, phase, revision: revision ?? null });
  } catch (error) {
    // A conexão caiu no meio: o save local não foi tocado; fica pendente para a reconexão.
    reportNetworkFailure();
    if ((phase === "before" || phase === "after") && !(await isOnline())) {
      logger.warn("Cloud Save sem internet no meio da sincronização", game.title, phase, error);
      await markPendingSave(game, phase);
      return "offline";
    }
    // Não subiu por outro motivo: também fica pendente, para a Medusa tentar de novo sozinha.
    if (phase === "after") {
      await markPendingSave(game, phase);
      WindowManager.sendToAppWindows("on-drive-state");
    }
    throw error;
  }
  logger.info("Cloud Save", game.title, title, phase, status);
  // Save trazido do Drive: as horas gravadas nele acompanham o progresso (piso; nunca soma).
  if (status.startsWith("restaurado") || status === "mesclado") {
    void recordSavePlaytime(game, location.files.map((file) => file.path))
      .catch((error) => logger.warn("Tempo de jogo: horas do save restaurado", game.title, error));
  }
  if (status !== "adiado" && status !== "conflito" && (await clearPendingSave(game))) {
    WindowManager.sendToAppWindows("on-drive-state");
  }
  const messages: Record<string, string> = {
    enviado: l("Save de “{{jogo}}” enviado para o Google Drive.", { jogo: game.title }),
    restaurado: l("Save de “{{jogo}}” aplicado neste PC.", { jogo: game.title }),
    mesclado: l("Save de “{{jogo}}”: mudanças do Drive combinadas com as deste PC.", { jogo: game.title }),
    "restaurado-arquivos": l("Os arquivos de “{{jogo}}” foram aplicados. Os dados do Registro ficaram no backup do Ludusavi.", { jogo: game.title }),
    conflito: l("Há versões diferentes de “{{jogo}}”. Abra o jogo pelo launcher ou use Sincronizar no Google Drive.", { jogo: game.title }),
  };
  if (messages[status] && !isQuiet) new Notification({ title: "Cloud Save", body: messages[status] }).show();
  return status;
}

type SaveGame = Pick<Game, "shop" | "objectId" | "title" | "executablePath">;
/** Arquivos que o manifesto do Ludusavi acha para este título (sem configuração personalizada). */
async function manifestFiles(title: string): Promise<{ path: string; bytes: number }[]> {
  manifestCache.delete(title);
  const output = JSON.parse(await cloud.run(path.join(resources, "ludusavi", "ludusavi.exe"), ["--config",
    path.join(app.getPath("userData"), "ludusavi"), "--no-manifest-update", "backup", "--api", "--force", "--preview", "--", title]));
  return Object.entries((output.games?.[title]?.files ?? {}) as Record<string, { bytes?: number; ignored?: boolean }>)
    .filter(([, info]) => !info.ignored)
    .map(([file, info]) => ({ path: path.normalize(file), bytes: info.bytes ?? 0 }));
}
// Antes de abrir o jogo, não roda o Ludusavi duas vezes: o resultado do manifesto vale por 10 min.
const manifestCache = new Map<string, { at: number; files: { path: string; bytes: number }[] }>();
async function manifestFilesCached(title: string) {
  const hit = manifestCache.get(title);
  if (hit && Date.now() - hit.at < 10 * 60 * 1000) return hit.files;
  const files = await manifestFiles(title);
  manifestCache.set(title, { at: Date.now(), files });
  return files;
}
async function saveIdentity(game: SaveGame) {
  const canonical = await resolveSaveTitle(game);
  const location = await resolveSaveLocation(game, canonical, manifestFiles);
  const custom = location.source !== "manifest" && location.globs.length ? location : null;
  const title = canonical ?? (custom ? game.title.trim() : null);
  const { cloudSaveSuffix } = await import("./game-versions");
  const suffix = await cloudSaveSuffix(game).catch(() => "");
  return { title, canonical, location, suffix, storage: title ? path.join(data, "saves", "jogo-" + remoteKey(title) + suffix) : null };
}

/** Painel "Saves": arquivos de save deste jogo neste PC (sem acessar a rede). */
export async function saveInfo(game: SaveGame) {
  let error: string | null = null;
  let identity: Awaited<ReturnType<typeof saveIdentity>> | null = null;
  try {
    identity = await saveIdentity(game);
  } catch (e) {
    error = (e instanceof Error ? e.message : String(e)).split("\n")[0];
  }
  const location = identity?.location;
  const files = [...(location?.files ?? [])].sort((a, b) => a.path.localeCompare(b.path));
  let lastSyncId: string | null = null;
  let recoveries = 0;
  const storage = identity?.storage ?? null;
  if (storage) {
    try { lastSyncId = JSON.parse(await fs.readFile(path.join(storage, "baseline.json"), "utf8")).id ?? null; } catch { /* nunca sincronizado */ }
    try { recoveries = (await fs.readdir(storage)).filter((name) => name.startsWith("recovery-")).length; } catch { /* sem pasta */ }
  }
  return {
    ...(await driveState(game).then(({ enabled, status, isPending }) => ({
      driveEnabled: enabled, driveFailed: enabled && status === "erro", isPending,
    }))),
    title: identity?.title ?? null,
    canonical: identity?.canonical ?? null,
    customFolder: location?.userFolder ?? null,
    source: location?.source ?? "none",
    reason: location?.reason ?? "",
    engine: location?.engine ?? null,
    note: location?.note ?? null,
    folders: [...new Set((location?.specs ?? []).map((spec) => spec.dir))],
    patterns: (location?.specs ?? []).map((spec) => (spec.pattern === "**" ? spec.dir : path.join(spec.dir, spec.pattern))),
    steamOriginal: isOriginalSteamGame(game),
    hasExecutable: !!game.executablePath,
    files, totalBytes: files.reduce((sum, file) => sum + file.bytes, 0),
    storage, lastSyncId, recoveries, error,
  };
}

/** Onde estão os saves deste jogo (para achar o registro de conquistas que o próprio jogo grava). */
export async function locateSaves(game: SaveGame) {
  const info = await saveInfo(game);
  const files = info.files.map((file) => file.path);
  return { files, folders: [...new Set([...info.folders, ...files.map((file) => path.dirname(file))])] };
}

/** Painel "Saves": "Procurar de novo" (esquece o que foi deduzido) e "Usar detecção automática". */
export async function relocateSaves(game: SaveGame, mode: "search" | "auto") {
  if (mode === "auto") await clearUserFolder(game);
  else await forgetDetectedLocation(game);
  return saveInfo(game);
}

/** Painel "Saves": versões guardadas no Google Drive (uma consulta ao Drive). */
export async function saveVersions(game: SaveGame) {
  if (!(await preferences()).drive) return { enabled: false, total: 0, conflicts: 0, versions: [] };
  const { title, storage, suffix } = await saveIdentity(game);
  if (!title) return { enabled: true, total: 0, conflicts: 0, versions: [] };
  let entries: { Name: string; ModTime: string }[] = [];
  try {
    entries = JSON.parse(await driveRun(["lsjson", DRIVE_SAVES + "/jogo-" + remoteKey(title) + suffix + "/commits", "--files-only"]));
  } catch (e) {
    if ((e as { code?: number }).code !== 3) throw Error("Não foi possível consultar o Google Drive: " + (e instanceof Error ? e.message : String(e)).split("\n")[0]);
  }
  let baselineId: string | null = null;
  try { baselineId = JSON.parse(await fs.readFile(path.join(storage!, "baseline.json"), "utf8")).id ?? null; } catch { /* nunca sincronizado */ }
  const parsed = entries.map((entry) => {
    const match = /^(root|[0-9a-f+]+)_([0-9a-f]{32})_[0-9a-f]{64}\.ok$/.exec(entry.Name);
    return match ? { id: match[2], parents: match[1] === "root" ? [] : match[1].split("+"), date: entry.ModTime } : null;
  }).filter((item): item is { id: string; parents: string[]; date: string } => !!item);
  const parents = new Set(parsed.flatMap((item) => item.parents));
  const versions = parsed.map((item) => ({ id: item.id, date: item.date, latest: !parents.has(item.id), thisPc: item.id === baselineId }))
    .sort((a, b) => b.date.localeCompare(a.date));
  return { enabled: true, total: versions.length, conflicts: versions.filter((v) => v.latest).length, versions: versions.slice(0, 8) };
}

/** true = a conta "pessoal" usa a credencial compartilhada do Rclone (lenta e limitada pelo Google). */
export async function driveUsesSharedClient() {
  return (await driveKeyInfo()).sharedClient;
}

/**
 * Situação da chave do Google no rclone.conf (sem ler o segredo):
 *  configured = existe a conta "pessoal"; sharedClient = ela não tem client_id próprio;
 *  clientId = o Client ID próprio, encurtado para exibir ("123456789012-ab…apps.googleusercontent.com").
 */
export async function driveKeyInfo(): Promise<{ configured: boolean; sharedClient: boolean; clientId: string | null }> {
  const conf = await fs.readFile(config, "utf8").catch(() => "");
  const pessoal = /(?:^|\n)\[pessoal\][ \t]*\r?\n([\s\S]*?)(?=\r?\n\[|$)/.exec(conf)?.[1];
  if (pessoal === undefined) return { configured: false, sharedClient: false, clientId: null };
  const id = /^[ \t]*client_id[ \t]*=[ \t]*(\S+)/m.exec(pessoal)?.[1] ?? null;
  const short = id && id.length > 40 ? id.slice(0, 15) + "…" + id.slice(id.indexOf(".apps.") + 1) : id;
  return { configured: true, sharedClient: !id, clientId: short };
}

/** Formato da chave "App para computador" do Google. Devolve a mensagem de erro, ou null se estiver certa. */
export function checkDriveKey(clientId: string, clientSecret: string): string | null {
  if (!/^\d{6,}-[a-z0-9]{16,}\.apps\.googleusercontent\.com$/.test(clientId)) {
    return "O Client ID não está no formato do Google (números-letras.apps.googleusercontent.com). Use o arquivo .json da chave.";
  }
  if (!/^GOCSPX-[A-Za-z0-9_-]{20,}$/.test(clientSecret)) {
    return "O Client secret não está no formato do Google (começa com GOCSPX-, sem aspas nem vírgulas). Use o arquivo .json da chave.";
  }
  return null;
}

/** Verificacao do Google Drive: binarios, remoto configurado e o que ja foi enviado. */
export async function testDrive() {
  const lines: string[] = [];
  const exists = async (p: string) => fs.access(p).then(() => true, () => false);
  const ludusaviExe = path.join(resources, "ludusavi", "ludusavi.exe");
  lines.push((await exists(ludusaviExe) ? "OK" : l("FALTA")) + " Ludusavi");
  lines.push((await exists(rclone) ? "OK" : l("FALTA")) + " Rclone");
  if (!(await preferences()).drive) { lines.push(l("Drive desativado nas configurações.")); return { ok: false, message: lines.join(" · ") }; }
  try {
    const remotes = await cloud.run(rclone, ["listremotes", "--config", config]);
    if (!remotes.split(/\s+/).includes("pessoal:")) throw Error(l("conta do Google não configurada"));
    const listing = await driveRun(["lsf", DRIVE_SAVES, "--dirs-only"]);
    const games = listing.split(/\r?\n/).filter(Boolean);
    lines.push(ln(games.length, "OK Google Drive conectado · {{count}} pasta encontrada · leitura verificada", "OK Google Drive conectado · {{count}} pastas encontradas · leitura verificada"));
    const conf = await fs.readFile(config, "utf8").catch(() => "");
    // [ \t]* (não \s*): \s atravessaria a quebra de linha e leria a linha seguinte como valor.
    const pessoal = /\[pessoal\]([\s\S]*?)(?:\n\[|$)/.exec(conf)?.[1] ?? "";
    if (!/^[ \t]*client_id[ \t]*=[ \t]*\S+/m.test(pessoal)) lines.push(l("AVISO: usando a credencial compartilhada do Rclone (limitada e sendo desativada pelo Google). Configure seu próprio Client ID abaixo."));
    return { ok: true, message: lines.join(" · ") };
  } catch (e) {
    lines.push(l("ERRO Google Drive: {{erro}}", { erro: lmsg((e instanceof Error ? e.message : String(e)).split("\n")[0]) }));
    return { ok: false, message: lines.join(" · ") };
  }
}
/** Capa vertical (600x900) da Steam; null quando o jogo só tem a imagem larga (o "library" cai nela). */
const portraitOf = (art: { library?: string | null; cover?: string | null }) =>
  art.library && art.library !== art.cover ? art.library : null;

/** Capa vertical quando a loja não informa uma: o endereço antigo da Steam e, por fim, a página do jogo na Wikipédia. */
const portraitMisses = new Map<string, number>();
async function findPortrait(appid: string | null, title: string): Promise<string | null> {
  const missed = appid ? portraitMisses.get(appid) : undefined;
  if (appid && !(missed && Date.now() - missed < 24 * 3600 * 1000)) {
    let answered = true;
    for (const name of ["library_600x900_2x.jpg", "library_600x900.jpg"]) {
      const url = `https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/${appid}/${name}`;
      const response = await net.fetch(url, { method: "HEAD", signal: AbortSignal.timeout(10000) }).catch(() => null);
      if (response?.ok && (response.headers.get("content-type") ?? "").startsWith("image/")) return url;
      if (!response) answered = false;
    }
    if (answered) portraitMisses.set(appid, Date.now());
  }
  // Jogo sem AppID e com nome de uma palavra só: o nome não basta para afirmar que é o mesmo jogo.
  if (!title || (!appid && title.trim().split(/\s+/).length < 2)) return null;
  const entry = await coverResolver.find("", title).catch(() => null);
  return entry?.art?.poster ? entry.art.library : null;
}

/** Identifica um jogo adicionado pelo .exe (arquivos da pasta e depois nomes na loja). Ver game-identification.ts. */
async function identifyCustom(game: Game) {
  let files: { id: string; source: string }[] = [];
  try {
    const info = inspectInstall({ ...game, libreSteamAppId: undefined } as Game);
    files = info.appIds.map((id) => ({ id, source: info.appIdSources[id] ?? "arquivos do jogo" }));
  } catch { /* sem executável */ }
  return identify(game, files, (term, strict) => artStore.searchTitleAll(term, { strict }), steamReleaseDate);
}

/** Data de lançamento na Steam (ms), para conferir com a data do .exe. Guardada por 30 dias. */
const releaseCache = new Map<string, number | null>();
async function steamReleaseDate(appid: string): Promise<number | null> {
  if (releaseCache.has(appid)) return releaseCache.get(appid)!;
  const response = await net.fetch(`https://store.steampowered.com/api/appdetails?appids=${appid}&filters=release_date&cc=us&l=english`,
    { signal: AbortSignal.timeout(15000) });
  if (!response.ok) return null;
  const body = (await response.json()) as Record<string, { data?: { release_date?: { coming_soon?: boolean; date?: string } } }>;
  const info = body?.[appid]?.data?.release_date;
  const time = info && !info.coming_soon && info.date ? Date.parse(info.date) : NaN;
  const value = Number.isFinite(time) ? time : null;
  releaseCache.set(appid, value);
  return value;
}

let enriching: Promise<void> | null = null;
let enrichAgain = false;
/**
 * Jogos adicionados pelo .exe: descobre qual é o jogo na Steam (qualquer jogo, por pistas da instalação)
 * e completa capa, fundo, logo e conquistas. Sem achar, guarda o motivo para a página do jogo.
 */
export function enrichCustomGames(): Promise<void> {
  if (enriching) {
    enrichAgain = true;
    return enriching;
  }
  enriching = runEnrich()
    .catch((e) => logger.error("Capas de jogos personalizados", e))
    .finally(() => {
      enriching = null;
      if (enrichAgain) {
        enrichAgain = false;
        void enrichCustomGames();
      }
    });
  return enriching;
}

async function runEnrich() {
  if (isLiteMode()) return;
  const { gamesSublevel, gamesShopAssetsSublevel } = await import("@main/level");
  let changed = false;
  const identified: Game[] = [];
  for (const [key, stored] of await gamesSublevel.iterator().all()) {
    let g = stored as Game & { libreArtChecked?: boolean };
    if (g.shop !== "custom" || g.isDeleted) continue;
    let newId = false;
    if (needsIdentify(g)) {
      const result = await identifyCustom(g);
      const current = (await gamesSublevel.get(key).catch(() => null)) as typeof g | null;
      if (!current || current.isDeleted) continue;
      g = current;
      const state = { status: result.status, source: result.source, term: result.term, reason: result.reason, at: Date.now(), sig: identifySignature(g) };
      newId = !!result.appid && result.appid !== g.libreSteamAppId;
      // Sem resposta da loja não apaga um AppID que já existia.
      g = { ...g, libreIdentify: state, ...(newId ? { libreSteamAppId: result.appid! } : {}) };
      await gamesSublevel.put(key, g);
      changed = true;
      if (newId) {
        identified.push(g);
        logger.info("Identificação: jogo da Steam achado", g.title, "->", result.appid, "por", result.source, result.term ?? "");
      } else if (result.status === "none") {
        logger.info("Identificação: não achado", g.title, JSON.stringify(result.tried));
      }
    }
    const appid = g.libreSteamAppId;
    const assets = await gamesShopAssetsSublevel.get(key).catch(() => null);
    const own = assets ? dropIconCovers(assets, g.iconUrl) : null;
    if (!newId && own?.coverImageUrl && own.libraryHeroImageUrl && own.logoImageUrl && own === assets) continue;
    const art = appid ? (await artStore.resolve([appid]).catch(() => ({})))[appid] : null;
    // Capa vertical: a da loja, a do endereço antigo da Steam ou a da Wikipédia (serve também para jogos fora da Steam).
    const portrait = art && portraitOf(art)
      ? portraitOf(art)
      : own?.coverImageUrl && !newId ? own.coverImageUrl : await findPortrait(appid ?? null, art?.meta?.name || g.title);
    if (!art && !portrait && own === assets) continue;
    const base = { objectId: g.objectId, shop: g.shop, title: g.title, logoPosition: null, downloadSources: [], ...(assets ?? {}) } as unknown as ShopAssets;
    const merged = mergeArt(base, { portrait, wide: art?.cover, hero: art?.hero, logo: art?.logo, icon: art?.icon }, { replace: newId, gameIcon: g.iconUrl });
    const same = !!assets && (["coverImageUrl", "libraryImageUrl", "libraryHeroImageUrl", "logoImageUrl", "iconUrl"] as const)
      .every((field) => (assets[field] || null) === (merged[field] || null));
    if (same && !newId) continue;
    await gamesShopAssetsSublevel.put(key, { ...merged, updatedAt: Date.now() } as ShopAssets & { updatedAt: number });
    changed = true;
    if (!art) continue;
    // Fundo da página: o do jogo, a menos que a pessoa tenha escolhido um.
    const ownHero = !!g.libraryHeroImageUrl && !g.libraryHeroImageUrl.startsWith("data:") && !g.libreArtChecked;
    if (!ownHero && art.hero && g.libraryHeroImageUrl !== art.hero) {
      await gamesSublevel.put(key, { ...g, libraryHeroImageUrl: art.hero, iconUrl: g.iconUrl || art.icon, libreArtChecked: true } as Game);
    }
    changed = true;
  }
  // Conquistas: o esquema da Steam do jogo recém-identificado (força, mesmo com falha recente).
  for (const game of identified) {
    await getAchievementSchema(game.objectId, game.shop, true).catch((error) => logger.warn("Conquistas do jogo identificado", game.title, error));
    void AchievementWatcherManager.firstSyncWithRemoteIfNeeded(game.shop, game.objectId);
    const fresh = (await gamesSublevel.get(levelKeys.game(game.shop, game.objectId)).catch(() => null)) as Game | null;
    if (fresh) await enableAutoSaveAchievements(fresh, locateSaves);
  }
  if (changed) {
    WindowManager.sendToAppWindows("on-library-batch-complete");
  }
}

/**
 * Jogo personalizado (adicionado pelo executável): o app da Steam dele, para a página do jogo mostrar
 * descrição, capturas, vídeos, idiomas e requisitos. Sem AppID ainda, identifica agora (e guarda).
 */
export async function customGameSteamAppId(game: Game): Promise<string | null> {
  if (game.libreSteamAppId) return game.libreSteamAppId;
  if (isLiteMode() || !game.title) return null;
  await enrichCustomGames();
  const { gamesSublevel } = await import("@main/level");
  const current = await gamesSublevel.get(levelKeys.game(game.shop, game.objectId)).catch(() => null);
  return current?.libreSteamAppId ?? null;
}
export function notifySaveError(e:unknown) {
  logger.error("Cloud Save",e);
  // Offline não é erro para o usuário: a sincronização fica pendente.
  if (!currentlyOnline()) return;
  // O mesmo problema acabou de ser avisado.
  if (e instanceof DriveError && Date.now() - lastDriveNotice < 60_000) return;
  new Notification({title:"Cloud Save",body:lmsg(e instanceof Error?e.message:String(e)).split("\n")[0].slice(0,240)}).show();
}
export async function activeSources() {
  const {downloadSourcesSublevel}=await import("@main/level");
  return (await downloadSourcesSublevel.values().all()).map(s=>s.id);
}


export const loadExecutables = () => load("./executables.json");

// ===== Saves pendentes (jogo aberto/fechado sem internet) =====
type PendingSave = { shop: Game["shop"]; objectId: string; phase: "before" | "after"; at: number };
const PENDING_KEY = "libre.pendingSaves";
async function readPending(): Promise<Record<string, PendingSave>> {
  return (await db.get<string, Record<string, PendingSave>>(PENDING_KEY, { valueEncoding: "json" }).catch(() => null)) ?? {};
}
async function markPendingSave(game: Pick<Game, "shop" | "objectId">, phase: "before" | "after") {
  const pending = await readPending();
  const key = levelKeys.game(game.shop, game.objectId);
  // "after" (houve jogo offline) prevalece sobre "before".
  if (pending[key]?.phase === "after" && phase === "before") return;
  pending[key] = { shop: game.shop, objectId: game.objectId, phase, at: Date.now() };
  await db.put<string, Record<string, PendingSave>>(PENDING_KEY, pending, { valueEncoding: "json" });
}
async function clearPendingSave(game: Pick<Game, "shop" | "objectId">) {
  const pending = await readPending();
  const key = levelKeys.game(game.shop, game.objectId);
  if (!(key in pending)) return false;
  delete pending[key];
  await db.put<string, Record<string, PendingSave>>(PENDING_KEY, pending, { valueEncoding: "json" });
  return true;
}
export const pendingSaves = async () => Object.values(await readPending());

/**
 * Depois de um período offline: confere com o Drive os jogos que foram abertos/fechados sem internet.
 * Usa a fase "after" do motor, que nunca sobrescreve nada às cegas: envia o save deste PC só se a
 * versão do Drive ainda for a última conhecida; se outro PC enviou algo nesse meio-tempo, devolve
 * "remoto-novo" e a combinação (ou a escolha, em conflito) acontece na próxima abertura do jogo.
 */
let processingPending: Promise<void> | null = null;
export function processPendingSaves(): Promise<void> {
  if (processingPending) return processingPending;
  processingPending = (async () => {
    const { gamesSublevel } = await import("@main/level");
    const { gamesPlaytime } = await import("./process-watcher");
    if (!(await preferences()).drive) return;
    let sent = 0;
    for (const item of Object.values(await readPending())) {
      if (!(await isOnline())) break;
      const key = levelKeys.game(item.shop, item.objectId);
      if (gamesPlaytime.has(key)) continue; // ainda aberto: sincroniza ao fechar
      const game = await gamesSublevel.get(key).catch(() => null);
      if (!game || game.isDeleted) { await clearPendingSave(item); continue; }
      try {
        const status = await gameSave(game, "after", undefined, undefined, true);
        if (status === "enviado") sent++;
        logger.info("Save pendente sincronizado", game.title, status);
      } catch (error) {
        logger.error("Save pendente", game.title, error);
      }
    }
    // Um aviso só, mesmo com muitos jogos.
    if (sent) {
      const body = ln(sent, "{{count}} save que faltava foi enviado para o Google Drive.", "{{count}} saves que faltavam foram enviados para o Google Drive.");
      new Notification({ title: "Cloud Save", body }).show();
    }
  })().finally(() => { processingPending = null; });
  return processingPending;
}

/** Ao voltar a conexão: saves pendentes, perfil, metadados e fontes. */
onConnectivityChange((online) => {
  if (!online) return;
  void (async () => {
    await applyAssistantRequest();
    await processPendingSaves();
    const { syncProfileOnStart } = await import("./libre-profile");
    await syncProfileOnStart();
    // Biblioteca, conquistas e fontes (backup da conta).
    syncAccountQuietly();
    // Modo Lite: só saves e perfil (o resto alimenta telas que não estão abertas).
    if (isLiteMode()) return;
    void prefetchArt();
    void refreshSources();
    void matchUnknownTitles();
    notifyCatalogueUpdated();
  })().catch((error) => logger.error("Retomada após reconexão", error));
});
