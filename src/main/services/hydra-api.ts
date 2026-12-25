import { app, shell } from "electron";
import path from "node:path";
import { recordAllSavePlaytime, syncAccountQuietly } from "./libre-account";
import { Ludusavi } from "./ludusavi";
import { uniteLibraryDuplicates } from "./library-duplicates";
import { compatibilityReport, setCompatFix } from "./compatibility";
import * as GameVersions from "./game-versions";
import * as Translations from "./translations";
import { achievementOverview, getProgressionSummary, syncAllProgression } from "./progression";
import { applyAssistantRequest, publishDriveStatus, warmSteamCache, activeSources, matchUnknownTitles, notifyCatalogueUpdated, processPendingSaves, refreshSources, refreshSteamLanguage, driveKeyInfo, driveState, checkDriveKey, gameSave, saveInfo, saveVersions, relocateSaves, enrichCustomGames, locateSaves, prefetchArt, preferences, setPreference, store, testDrive, withArt } from "./libre-runtime";
import { getUserData } from "./user/get-user-data";
import { achievementTotals, getDriveAccount, getProfile, listUnlockedAchievements, pullProfile, saveProfile, syncProfileOnStart } from "./libre-profile";
import { downloadSourcesSublevel, gamesSublevel, levelKeys } from "@main/level";
import type { GameRepack, GameShop } from "@types";
import { logger } from "./logger";
import { releaseMemorySoon } from "./memory";
import { maintainLibraryArt } from "./art/library-art";
import { getRecommendations, type RecommendationKind } from "./recommendations";
import { isOnline, startConnectivityMonitor } from "./connectivity";
import { isLiteMode } from "./lite-mode";
import { diagnoseTracking, enableAllAutoSaveAchievements, forgetSaveProgress, restoreDll, reuseDll, syncSaveProgress } from "./achievements/achievement-tracking";
import { getAchievementSchema } from "./achievements/achievement-schema";
import { setupLocalAchievements } from "./achievements/local-achievements";
import { ensureEmulatorAchievements } from "./achievements/emulator-setup";
import { turnGalaxy } from "./achievements/galaxy-service";
import { removeDll, storeDll, storedDlls } from "./achievements/mod-dll";

export interface HydraApiOptions { needsAuth?: boolean; ifModifiedSince?: Date }
export class HydraApi {
  static async setupApi(){
    startConnectivityMonitor();
    await Promise.all([getUserData(), warmSteamCache()]);
    // Nível/XP: considera conquistas já desbloqueadas (offline, silencioso, idempotente).
    setTimeout(() => void syncAllProgression().catch((error) => logger.warn("Progressão", error)), 5000);
    void publishDriveStatus();
    // Entradas repetidas do mesmo jogo: junta antes de sincronizar (não depende de internet nem do Drive).
    const united = uniteLibraryDuplicates()
      .catch((error) => logger.warn("Repetidos", error))
      // Horas gravadas nos saves dos jogos (piso do tempo de jogo), antes de enviar a biblioteca.
      .then(() => recordAllSavePlaytime())
      .catch((error) => logger.warn("Tempo de jogo: horas dos saves", error));
    void (async () => {
      // Tarefas de rede só com internet; sem conexão ficam para a reconexão (ver libre-runtime).
      // No Modo Lite só o essencial: perfil e saves pendentes (as outras funções saem na hora).
      if (!(await isOnline())) return;
      void prefetchArt(); void enrichCustomGames().finally(() => refreshSteamLanguage()); void applyAssistantRequest().then(() => syncProfileOnStart()).then(() => united).then(() => syncAccountQuietly()); void processPendingSaves();
      // Onde cada jogo salva: manifesto do Ludusavi atualizado sozinho (no máximo 1x por semana).
      setTimeout(() => void Ludusavi.updateManifest().then((result) => logger.info("Manifesto de saves (Ludusavi):", result)), 60_000);
      // Conquistas pelo save: RPG Maker (ligado pela lista da Steam) e o registro que o próprio jogo grava.
      setTimeout(() => void enableAllAutoSaveAchievements(locateSaves).catch((error) => logger.warn("Conquistas pelo save", error)), 20_000);
      // Depois que o app assentar: casa aos poucos os títulos das fontes sem appid.
      setTimeout(() => void matchUnknownTitles(), 90_000);
    })();
    // Consumo de memória por tipo de processo no log (diagnóstico leve: 3 min após abrir, depois a cada 20 min).
    const logMemory = () => {
      try {
        const byType = new Map<string, { ws: number; priv: number; n: number }>();
        for (const metric of app.getAppMetrics()) {
          const entry = byType.get(metric.type) ?? { ws: 0, priv: 0, n: 0 };
          entry.ws += metric.memory.workingSetSize; entry.priv += metric.memory.privateBytes ?? 0; entry.n++;
          byType.set(metric.type, entry);
        }
        const heap = process.memoryUsage();
        // Total da própria Medusa (sem auxiliares como rclone/ludusavi, que o Electron também não contava).
        const own = [...byType].filter(([type]) => type !== "Auxiliar").reduce((acc, [, e]) => ({ ws: acc.ws + e.ws, priv: acc.priv + e.priv }), { ws: 0, priv: 0 });
        logger.info("Memória (MB, ws/privada)", [...byType].map(([type, e]) => `${type}×${e.n} ${Math.round(e.ws / 1024)}/${Math.round(e.priv / 1024)}`).join(" | "),
          `total ${Math.round(own.ws / 1024)}/${Math.round(own.priv / 1024)}`,
          `heap ${Math.round(heap.heapUsed / 1048576)}/${Math.round(heap.heapTotal / 1048576)} externo ${Math.round(heap.external / 1048576)}`);
      } catch { /* só diagnóstico */ }
    };
    setTimeout(() => { logMemory(); setInterval(logMemory, 20 * 60 * 1000); }, 3 * 60 * 1000);
    // Sobra da abertura (listas lidas, fontes, bancos): devolvida quando a Medusa assentar.
    setTimeout(() => releaseMemorySoon("abertura", 0), 60_000);
    // Capas da biblioteca: baixa as que faltam e limpa as de jogos removidos (sem atrasar a abertura).
    setTimeout(() => void maintainLibraryArt(), 20_000);
    // Fontes: confere atualizações (requisição condicional) a cada 6 h.
    setInterval(() => {
      if (isLiteMode()) return;
      void (async () => {
        const { DownloadSourcesChecker } = await import("./download-sources-checker");
        await DownloadSourcesChecker.checkForChanges();
      })().catch((error) => logger.error("Atualização periódica das fontes", error));
    }, 6 * 3600 * 1000);
  }
  static async get<T=any>(url:string,q:any={},_opts?:HydraApiOptions):Promise<T>{
    if(url==="/local/preferences") return await preferences() as T;
    if(url==="/local/profile") return await getProfile() as T;
    if(url==="/local/progression") return await getProgressionSummary() as T;
    if(url==="/local/achievements/overview") return await achievementOverview() as T;
    if(url==="/local/profile/achievements") return await listUnlockedAchievements() as T;
    if(url==="/local/profile/achievement-totals") return await achievementTotals() as T;
    if(url==="/local/drive/account") return await getDriveAccount() as T;
    if(url==="/local/drive/status") return await driveKeyInfo() as T;
    const catalogue=await store.catalogue(await activeSources());
    const game=/^\/games\/steam\/([\w-]+)\/(assets|download-sources|achievements|stats|how-long-to-beat|protondb|reviews)$/.exec(url);
    if(game){
      const [,id,kind]=game;
      if(kind==="download-sources") return catalogue.repacks(id).filter((r:GameRepack)=>!q?.downloadSourceIds || q.downloadSourceIds.includes(r.downloadSourceId)) as T;
      if(kind==="assets"){
        // Catálogo próprio (fontes do usuário + índice Steam); imagens de fontes públicas (CDN da Steam).
        const local=catalogue.item(id);
        return (local ? (await withArt([local]))[0] : local) as T;
      }
      if(kind==="stats") return {downloadCount:0,playerCount:0,averageScore:null,reviewCount:0} as T;
      if(kind==="how-long-to-beat"||kind==="protondb") return null as T;
      if(kind==="reviews") return {reviews:[],totalCount:0} as T;
      return [] as T;
    }
    // Página inicial: recomendações locais (só jogos com download nas fontes instaladas).
    const kinds:Record<string,RecommendationKind>={foryou:"foryou",popular:"popular",achievements:"achievements",featured:"featured",hot:"popular",weekly:"popular"};
    const list=/^\/catalogue\/(\w+)$/.exec(url);
    if(list && kinds[list[1]]){
      const skip=Math.max(0,Number(q?.skip)||0);
      const take=Math.min(150,Math.max(1,Number(q?.take??q?.limit)||12));
      return await getRecommendations(kinds[list[1]],{skip,take}) as T;
    }
    if(url==="/catalogue/search/suggestions"){
      return await withArt(catalogue.search(q??{}).edges,{searchTitles:false}) as T;
    }
    if(url==="/features") return [] as T;
    throw Error("Recurso indisponível no modo local: GET "+url);
  }
  static async post<T=any>(url:string,p:any={},_opts?:HydraApiOptions):Promise<T>{
    if(url==="/download-sources"){
      // Novas fontes só por arquivo .json local (links/URLs não são mais aceitos para adicionar).
      if(typeof p?.url!=="string" || !p.url.startsWith("file:")) throw Error("Importe a fonte a partir de um arquivo .json.");
      const added=await store.add(p.url);
      notifyCatalogueUpdated(); void prefetchArt().then(()=>matchUnknownTitles());
      return added as T;
    }
    if(url==="/download-sources/sync"){
      // Botão "Sincronizar": confere todas as fontes agora (só baixa as que mudaram).
      await refreshSources({force:true});
      const synced:unknown[]=[];
      for(const source of await downloadSourcesSublevel.values().all()){
        const info=await store.info(source.id);
        if(info) synced.push({...info,id:source.id});
      }
      notifyCatalogueUpdated();
      return synced as T;
    }
    if (url === "/local/saves/info" || url === "/local/saves/versions") {
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId));
      if (!game || game.isDeleted) throw Error("Adicione o jogo à biblioteca primeiro.");
      return (url.endsWith("/info") ? await saveInfo(game) : await saveVersions(game)) as T;
    }
    if (url === "/local/saves/relocate") {
      // Saves: "Procurar de novo" (search) ou "Usar detecção automática" (auto, desfaz a pasta escolhida).
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId));
      if (!game || game.isDeleted) throw Error("Adicione o jogo à biblioteca primeiro.");
      return await relocateSaves(game, p.mode === "auto" ? "auto" : "search") as T;
    }
    if (url === "/local/drive/sync" || url === "/local/drive/restore") {
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId));
      if (!game || game.isDeleted) throw Error("Adicione o jogo à biblioteca primeiro.");
      // revision: importar uma versão específica do histórico do Drive.
      const revision = typeof p?.revision === "string" && /^[0-9a-f]{32}$/.test(p.revision) ? p.revision : undefined;
      return await gameSave(game, url.endsWith("/restore") ? "restore" : "manual", undefined, revision) as T;
    }
    if (url === "/local/saves/choice") {
      const { saveChoiceRequest } = await import("./save-choice");
      return saveChoiceRequest(String(p?.token ?? "")) as T;
    }
    if (url === "/local/saves/choice/answer") {
      const { answerSaveChoice } = await import("./save-choice");
      return answerSaveChoice(String(p?.token ?? ""), typeof p?.choice === "string" ? p.choice : undefined) as T;
    }
    if (url === "/local/compat/report" || url === "/local/compat/set") {
      // A Medusa: compatibilidade do jogo (substitutos, ajustes de abertura, erros do registro).
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId)).catch(() => null);
      if (!game || game.isDeleted) return null as T;
      if (url.endsWith("/set")) {
        if (typeof p.fix !== "string" || typeof p.enabled !== "boolean") throw Error("Ajuste inválido.");
        return await setCompatFix(game, p.fix, p.enabled) as T;
      }
      return await compatibilityReport(game) as T;
    }
    if (url === "/local/achievements/tracking") {
      // Medusa: como as conquistas deste jogo são acompanhadas (e por que não, quando não dá).
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId)).catch(() => null);
      if (!game || game.isDeleted) return null as T;
      if (p.sync) await syncSaveProgress(game, false).catch(() => 0);
      // Goldberg/GSE já aplicado no jogo: completa o que falta para as conquistas funcionarem.
      const setup = await ensureEmulatorAchievements(game).catch(() => undefined);
      return await diagnoseTracking(game, setup) as T;
    }
    if (url === "/local/mod-dll") {
      // Medusa: a DLL do Goldberg que a pessoa guardou.
      if (typeof p?.add === "string") return storeDll(p.add) as T;
      if (p?.remove === 32 || p?.remove === 64) return removeDll(p.remove) as T;
      return storedDlls() as T;
    }
    if (url === "/local/mod-dll/game") {
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId)).catch(() => null);
      if (!game || game.isDeleted) throw Error("Jogo inválido.");
      if (p.use) await reuseDll(game);
      else restoreDll(game);
      return null as T;
    }
    if (url === "/local/galaxy/game") {
      // Medusa: receber ou não as conquistas deste jogo da GOG direto dele.
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId)).catch(() => null);
      if (!game || game.isDeleted) throw Error("Jogo inválido.");
      turnGalaxy(game, !!p.use);
      return null as T;
    }
    if (url === "/local/achievements/local-setup") {
      // Medusa: "Configurar conquistas locais" — analisa a instalação e habilita só com provas.
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const game = await gamesSublevel.get(levelKeys.game(p.shop as GameShop, p.objectId)).catch(() => null);
      if (!game || game.isDeleted) throw Error("Jogo não encontrado.");
      const schema = await getAchievementSchema(game.objectId, game.shop).catch(() => []);
      const names = new Map(schema.map((item) => [item.name.toUpperCase(), item.displayName || item.name] as [string, string]));
      const report = await setupLocalAchievements(game, names);
      if (report.enabled) {
        forgetSaveProgress(game);
        await syncSaveProgress(game, false).catch(() => 0);
      }
      return report as T;
    }
    if (url.startsWith("/local/versions")) {
      // Medusa: versões do mesmo jogo (menu ao lado do Jogar).
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const versions = GameVersions;
      const ref = { shop: p.shop as GameShop, objectId: p.objectId };
      if (url === "/local/versions") {
        await versions.syncVersionDownloads(ref).catch(() => undefined);
        return await versions.listVersions(ref) as T;
      }
      if (url === "/local/versions/download") {
        return await versions.registerVersionDownload(ref, {
          name: typeof p.name === "string" ? p.name : undefined,
          uri: String(p.uri ?? ""),
          sourceName: typeof p.sourceName === "string" ? p.sourceName : null,
          fileSize: typeof p.fileSize === "string" ? p.fileSize : null,
          copySaves: p.copySaves !== false,
        }) as T;
      }
      if (url === "/local/versions/download/finish") {
        return await versions.finishVersionDownload(ref, String(p.id), String(p.executablePath ?? "")) as T;
      }
      if (url === "/local/versions/download/discard") return await versions.discardVersionDownload(ref, String(p.id)) as T;
      if (url === "/local/versions/download/install") return await versions.openVersionInstaller(ref, String(p.id)) as T;
      if (url === "/local/versions/add") {
        return await versions.addVersion(ref, {
          name: typeof p.name === "string" ? p.name : undefined,
          executablePath: typeof p.executablePath === "string" ? p.executablePath : undefined,
          folder: typeof p.folder === "string" ? p.folder : undefined,
          copySaves: p.copySaves === true,
        }) as T;
      }
      if (url === "/local/versions/select") return await versions.selectVersion(ref, String(p.id)) as T;
      if (url === "/local/versions/rename") return await versions.renameVersion(ref, String(p.id), String(p.name ?? "")) as T;
      if (url === "/local/versions/remove") return await versions.removeVersion(ref, String(p.id)) as T;
    }
    if (url.startsWith("/local/translations")) {
      // Medusa: traduções feitas por fãs (Central de Traduções).
      if (typeof p?.shop !== "string" || typeof p?.objectId !== "string") throw Error("Jogo inválido.");
      const ref = { shop: p.shop as GameShop, objectId: p.objectId };
      if (url === "/local/translations") {
        return await Translations.getGameTranslations(ref, {
          title: String(p.title ?? ""),
          languages: typeof p.languages === "string" ? p.languages : null,
        }) as T;
      }
      if (url === "/local/translations/downloads") {
        return await Translations.translatableDownloads(
          ref,
          { title: String(p.title ?? ""), languages: typeof p.languages === "string" ? p.languages : null },
          Array.isArray(p.downloads) ? p.downloads : []
        ) as T;
      }
      if (url === "/local/translations/job") return Translations.getJob(ref) as T;
      if (url === "/local/translations/apply") {
        return await Translations.applyTranslation(ref, {
          id: String(p.id),
          file: typeof p.file === "string" ? p.file : undefined,
          installer: typeof p.installer === "string" ? p.installer : undefined,
          withoutBackup: p.withoutBackup === true,
          useInstaller: p.useInstaller === true,
          force: p.force === true,
        }) as T;
      }
      if (url === "/local/translations/verify") return await Translations.verifyAgain(ref) as T;
      if (url === "/local/translations/close") return await Translations.closeJob(ref) as T;
      if (url === "/local/translations/remove") return await Translations.removeTranslation(ref) as T;
    }
    if(url==="/local/drive/assistente"){
      const assistant=path.join(path.dirname(process.execPath),"Assistente-Google-Drive-Medusa.exe");
      const problem=await shell.openPath(assistant);
      if(problem) throw Error("Não encontrei o Assistente do Google Drive na pasta da Medusa.");
      return {ok:true} as T;
    }
    if (url === "/local/drive/state") {
      const isGame = typeof p?.shop === "string" && typeof p?.objectId === "string";
      return await driveState(isGame ? { shop: p.shop as GameShop, objectId: p.objectId } : undefined) as T;
    }
    if(url==="/local/drive/test") return await testDrive() as T;
    if(url==="/local/profile") return await saveProfile(p ?? {}) as T;
    if(url==="/local/profile/pull") return await pullProfile({ force: !!p?.force }) as T;
    if(url==="/local/drive/credentials"){
      if(typeof p.clientId!=="string"||typeof p.clientSecret!=="string"||!p.clientId.trim()||!p.clientSecret.trim()) throw Error("Informe Client ID e Client secret");
      const clientId=p.clientId.trim(), clientSecret=p.clientSecret.trim();
      // Confere o formato antes de abrir o navegador: um segredo colado com sobras do JSON só falharia no fim.
      const invalid=checkDriveKey(clientId,clientSecret);
      if(invalid) throw Error(invalid);
      return await setPreference("drive",true,{clientId,clientSecret}) as T;
    }
    if(url==="/local/drive"){
      if(typeof p.enabled!=="boolean") throw Error("Opção inválida");
      return await setPreference("drive",p.enabled) as T;
    }
    if(url==="/catalogue/search"){
      const result=(await store.catalogue(await activeSources())).search(p);
      return {...result,edges:await withArt(result.edges,{searchTitles:false})} as T;
    }
    throw Error("Operação indisponível no modo local: POST "+url);
  }
  static async put<T=any>(url:string,_p?:any,_o?:HydraApiOptions):Promise<T>{
    if(url==="/debrid/check-availability") return {} as T;
    throw Error("Operação indisponível no modo local: PUT "+url);
  }
  static patch=this.put;
  static async delete<T=any>(url:string,_o?:HydraApiOptions):Promise<T>{throw Error("Operação indisponível no modo local: DELETE "+url);}
  /**
   * Equivalente local do /download-sources/changes do Hydra: atualiza as fontes (só o que mudou no
   * servidor) e conta, por jogo da biblioteca, quantos downloads novos apareceram.
   */
  static async checkDownloadSourcesChanges(ids:string[],games:Array<{shop:string;objectId:string}>,_since:string):Promise<Array<{shop:string;objectId:string;newDownloadOptionsCount:number;downloadSourceIds:string[]}>> {
    const added=await refreshSources({force:true});
    return games.filter((game)=>added.has(game.objectId)).map((game)=>({...game,newDownloadOptionsCount:added.get(game.objectId)??0,downloadSourceIds:ids}));
  }
}

