/**
 * A Medusa — traduções para português do Brasil na página do jogo.
 *
 * Junta as partes: a lista do site (catalog), qual serve para o jogo (matching), o pacote (download e
 * package) e a troca dos arquivos com volta (game-files). Um trabalho por vez; a tela acompanha pelo job.
 */
import { clipboard } from "electron";
import { existsSync } from "node:fs";
import fs from "node:fs/promises";
import path from "node:path";
import { findGameRootFromExe } from "@main/events/helpers/find-game-root";
import { gamesSublevel, levelKeys } from "@main/level";
import type {
  Game,
  GameShop,
  GameTranslations,
  TranslatableDownloads,
  TranslationFile,
  TranslationJob,
  TranslationOption,
} from "@types";
import { msg } from "@shared/l";
import { SevenZip } from "../7zip";
import { isLiteMode } from "../lite-mode";
import { logger } from "../logger";
import { customGameSteamAppId } from "../libre-runtime";
import { getSteamAppDetails } from "../steam";
import { SystemPath } from "../system-path";
import { adaptPackage } from "./adapt";
import { findTranslationSign } from "./already";
import { getTranslations } from "./catalog";
import { downloadPackage, hashFile, packageInfo } from "./download";
import {
  climbToRoot,
  detectStore,
  executableVersions,
  isShared,
  versionsInName,
} from "./game-facts";
import { builtAt, compareFiles, findMismatch, type FilePair } from "./compat";
import {
  applyFiles,
  backUp,
  canWrite,
  discardBackup,
  hasRoomFor,
  isIntact,
  KEEP_FOLDER,
  readApplied,
  recordInstaller,
  recover,
  replacedPairs,
  startInstaller,
  takeSnapshot,
  undoTranslation,
  type AppliedTranslation,
  type Origin,
  type Snapshot,
} from "./game-files";
import { extractInno, innoBinary, readInno, type InnoContents } from "./inno";
import { runInstaller } from "./installer";
import { followNsis, type NsisResult } from "./nsis";
import {
  findTranslations,
  fitsDownload,
  judge,
  officialPortuguese,
  type GameFacts,
  type MatchedTranslation,
  type Store,
} from "./matching";
import {
  countExisting,
  extractArchive,
  findInstallers,
  listArchive,
  matchFolder,
  pickInstaller,
  planInstaller,
  type FolderMatch,
  type Installer,
  type InstallerPlan,
} from "./package";
import { SITE_DONATION_URL, type Translation } from "./site";

export interface GameRef {
  shop: GameShop;
  objectId: string;
}

/** Parte dos arquivos da tradução que precisa existir no jogo para aplicar sem o instalador. */
const SURE_MATCH = 0.9;
/** Para levar os textos a outra versão, que pode não ter todos os arquivos, basta a maior parte. */
const ADAPT_MATCH = 0.5;
/** Frases do jogo que a tradução não tem, a partir das quais ela é tratada como de outra versão. */
const NEW_PHRASES = 3;
const ACTIVE: TranslationJob["stage"][] = [
  "baixando",
  "conferindo",
  "guardando",
  "aplicando",
  "instalador",
];

const keyOf = (ref: GameRef) => levelKeys.game(ref.shop, ref.objectId);
const getGame = async (ref: GameRef): Promise<Game | null> => {
  const game = await gamesSublevel.get(keyOf(ref)).catch(() => null);
  return game && !game.isDeleted ? game : null;
};

// ===== Pasta do jogo =====

async function gameFolder(executable: string): Promise<string | null> {
  const found = await findGameRootFromExe(executable);
  return climbToRoot(found ?? path.dirname(executable));
}

/** A tradução pode ter partido de uma pasta acima da do executável. */
async function appliedFolder(root: string) {
  let folder = root;
  for (let level = 0; level < 3 && !isShared(folder); level++) {
    if (existsSync(path.join(folder, KEEP_FOLDER)) && !isBusy(folder)) {
      await recover(folder).catch((error) =>
        logger.warn("Traduções: retomar", error)
      );
    }
    if (await readApplied(folder)) return folder;
    folder = path.dirname(folder);
  }
  return null;
}

// ===== O que existe para um jogo =====

interface Details {
  name: string;
  released: number | null;
  languages: string;
  requirements: string;
}
const detailsCache = new Map<string, Details | null>();
async function steamDetails(id: string): Promise<Details | null> {
  if (!detailsCache.has(id)) {
    const details = await getSteamAppDetails(id, "english");
    if (!details) return null;
    const released = Date.parse(`${details.release_date?.date} UTC`);
    detailsCache.set(id, {
      name: details.name,
      released: Number.isNaN(released) ? null : released,
      languages: details.supported_languages ?? "",
      requirements: details.pc_requirements?.minimum ?? "",
    });
  }
  return detailsCache.get(id) ?? null;
}

const toOption = ({
  translation,
  verdict,
  reasons,
}: MatchedTranslation): TranslationOption => ({
  id: translation.id,
  title: translation.title,
  game: translation.game,
  kind: translation.kind,
  language: translation.language,
  version: translation.version,
  supported: translation.supported,
  size: translation.size,
  credits: translation.credits,
  notes: translation.notes,
  link: translation.link,
  verdict,
  reasons,
  files: translation.files.map(({ url, name, team }) => ({ url, name, team })),
});

const isNewer = (
  applied: AppliedTranslation,
  translation: Translation | undefined
) =>
  !!translation &&
  (translation.version !== applied.version ||
    !translation.files.some((file) => file.url === applied.file));

/** Título de download ("Jogo v1.2 [grupo]") → só o nome. */
const cleanTitle = (title: string) =>
  title.replace(/\s*[[(]?\bv\.?\s?\d+(?:\.\d+)+.*$/i, "").trim() || title;

/** Loja, versões e data da instalação, para comparar com o que cada tradução aceita. */
const installedFacts = (game: Game | null, root: string | null) => {
  const executable = game?.executablePath;
  if (!executable || !root) return { store: null, versions: [], builtAt: null };
  return {
    store: detectStore(root, executable),
    versions: [
      ...executableVersions(executable),
      ...versionsInName([root, game.title].join(" ")),
    ],
    builtAt: builtAt(executable),
  };
};

/** As traduções que o site tem para este jogo e o que a loja diz do português oficial. */
async function searchFor(
  ref: GameRef,
  game: Game | null,
  page: { title: string; languages: string | null },
  facts: Pick<GameFacts, "store" | "versions" | "builtAt">,
  list: Translation[]
) {
  const appId =
    game?.shop === "custom" ? await customGameSteamAppId(game) : ref.objectId;
  const titles = new Set(
    [game?.title, page.title].filter(Boolean).map((title) => cleanTitle(title!))
  );
  const search = (title: string, store?: Details | null) =>
    findTranslations(
      {
        title,
        releaseDate: store?.released ?? null,
        requirements: store?.requirements,
        ...facts,
      },
      list
    );

  let options: MatchedTranslation[] = [];
  let official = officialPortuguese(page.languages);
  // Jogo adicionado pelo .exe: o título pode ser só o nome do arquivo, então vale também o da Steam.
  // A data de lançamento (que separa um remake do original) só é pedida quando há o que separar.
  const isPossible = [...titles].some((title) => search(title).length);
  const details =
    appId &&
    /^\d+$/.test(appId) &&
    (isPossible || official === "desconhecido" || ref.shop === "custom")
      ? await steamDetails(appId)
      : null;
  if (details) {
    if (ref.shop === "custom") titles.add(details.name);
    if (official === "desconhecido")
      official = officialPortuguese(details.languages);
  }
  for (const title of titles) {
    options = search(title, details);
    if (options.length) break;
  }
  // O jogo já vem com textos em português do Brasil: só interessa a dublagem feita por fãs.
  if (official === "br") {
    options = options.filter(({ translation }) => translation.kind !== "texto");
  }
  return { official, options };
}

export interface DownloadOption {
  id: string;
  title: string;
  source: string;
}

/** Quais opções de download servem para a tradução que o site tem. null = não há tradução para o jogo. */
export async function translatableDownloads(
  ref: GameRef,
  page: { title: string; languages: string | null },
  downloads: DownloadOption[]
): Promise<TranslatableDownloads | null> {
  if (isLiteMode()) return null;
  const list = (await getTranslations()) ?? [];
  const facts = { store: null, versions: [], builtAt: null };
  const { options } = await searchFor(
    ref,
    await getGame(ref),
    page,
    facts,
    list
  );
  const candidates = options.filter(
    ({ verdict, translation }) =>
      verdict !== "improvavel" && translation.files.length
  );
  if (!candidates.length) return null;

  const compatible = downloads.filter(({ title, source }) => {
    const store: Store | null = /\bgog\b/i.test(`${title} ${source}`)
      ? "GOG"
      : null;
    const versions = versionsInName(title);
    return candidates.some(({ translation, verdict }) =>
      fitsDownload(translation, {
        versions,
        store,
        sameGame: verdict === "boa",
      })
    );
  });
  return {
    supported: candidates[0].translation.supported,
    compatible: compatible.map(({ id }) => id),
  };
}

export async function getGameTranslations(
  ref: GameRef,
  page: { title: string; languages: string | null }
): Promise<GameTranslations | null> {
  if (isLiteMode()) return null;
  const game = await getGame(ref);
  const executable = game?.executablePath ?? null;
  const root = executable ? await gameFolder(executable) : null;
  const folder = root ? await appliedFolder(root) : null;
  const applied = folder ? await readApplied(folder) : null;
  const list = await getTranslations();

  const facts = installedFacts(game, root);
  const { official, options } = await searchFor(
    ref,
    game,
    page,
    facts,
    list ?? []
  );

  const already =
    root && !applied
      ? await findTranslationSign({
          root,
          names: [
            game!.title,
            page.title,
            ...options.map(({ translation }) => translation.game),
          ],
          hasOfficial: official === "br" || official === "pt",
        }).catch((error) => {
          logger.warn("Traduções: procurar uma já aplicada", error);
          return null;
        })
      : null;
  const intact = applied ? await isIntact(folder!, applied) : false;
  const source = applied
    ? list?.find((item) => item.id === applied.id)
    : undefined;
  return {
    official,
    available: list !== null,
    installed: !!root,
    folder: folder ?? root,
    store: facts.store,
    options: options.map(toOption),
    applied: applied && {
      id: applied.id,
      title: applied.title,
      version: applied.version,
      link: applied.link,
      appliedAt: applied.appliedAt,
      undo: applied.undo,
      intact,
      mismatch:
        intact &&
        !applied.forced &&
        !!findMismatch(replacedPairs(folder!, applied)),
      adapted: applied.adapted ?? null,
      update: isNewer(applied, source) ? source!.version : null,
    },
    already,
    donationUrl: SITE_DONATION_URL,
    job: jobs.get(keyOf(ref))?.view ?? null,
  };
}

// ===== Trabalho em andamento =====

interface Job {
  view: TranslationJob;
  abort: AbortController;
  folder: string | null;
  /** O instalador fechou sem mudar nada: guarda o que é preciso para conferir de novo. */
  waiting: { before: Snapshot; backedUp: boolean; origin: Origin } | null;
}

const jobs = new Map<string, Job>();
const isActive = (job: Job | undefined) =>
  !!job && ACTIVE.includes(job.view.stage);
const isBusy = (folder: string) =>
  [...jobs.values()].some(
    (job) => job.folder === folder && (isActive(job) || job.waiting)
  );

export const getJob = (ref: GameRef) => jobs.get(keyOf(ref))?.view ?? null;

const workFolder = (id: string) =>
  path.join(
    SystemPath.getPath("temp"),
    "medusa-traducoes",
    id.replace(/\D/g, "").slice(-19) || "pacote"
  );

async function assertClosed(ref: GameRef) {
  const { gamesPlaytime } = await import("../process-watcher");
  if (gamesPlaytime.has(keyOf(ref)))
    throw new Error("Feche o jogo antes de mexer na tradução");
}

export interface ApplyRequest {
  /** Postagem do site. */
  id: string;
  file?: string;
  /** Instalador escolhido, quando o pacote traz um para cada loja. */
  installer?: string;
  /** A pessoa aceitou continuar sem cópia de segurança (falta de espaço). */
  withoutBackup?: boolean;
  /** A pessoa quis aplicar mesmo sabendo que a tradução é de outra versão. */
  force?: boolean;
  /** A pessoa quis abrir o instalador original. A Medusa nunca o abre por conta própria. */
  useInstaller?: boolean;
}

export async function applyTranslation(ref: GameRef, request: ApplyRequest) {
  const key = keyOf(ref);
  if ([...jobs.values()].some(isActive)) {
    throw new Error(
      "Já existe uma tradução sendo aplicada. Espere ela terminar."
    );
  }
  const game = await getGame(ref);
  if (!game?.executablePath) {
    throw new Error(
      "Instale o jogo e escolha o executável dele antes de traduzir"
    );
  }
  await assertClosed(ref);
  const root = await gameFolder(game.executablePath);
  if (!root)
    throw new Error("Não foi possível saber qual é a pasta deste jogo");

  const translation = (await getTranslations())?.find(
    (item) => item.id === request.id
  );
  const file =
    translation?.files.find((item) => item.url === request.file) ??
    translation?.files[0];
  if (!translation || !file)
    throw new Error("Esta tradução não está mais na lista do site");

  await discardWaiting(jobs.get(key));
  const job: Job = {
    view: {
      stage: "baixando",
      id: translation.id,
      progress: 0,
      message: null,
      folder: root,
      installers: [],
    },
    abort: new AbortController(),
    folder: root,
    waiting: null,
  };
  jobs.set(key, job);
  void run(job, { game, root, translation, file, request }).catch((error) => {
    if (error instanceof WrongVersion) {
      logger.info("Traduções:", translation.title, "recusada:", error.detail);
      update(job, { stage: "incompativel", message: error.message });
      return;
    }
    const cancelled = job.abort.signal.aborted;
    if (!cancelled) logger.error("Traduções", translation.title, error);
    update(job, {
      stage: cancelled ? "cancelado" : "erro",
      message: cancelled ? null : friendlyError(error),
    });
  });
  return job.view;
}

const update = (job: Job, change: Partial<TranslationJob>) => {
  job.view = { ...job.view, progress: 0, ...change };
};

/** A tradução é de outra versão do jogo. O jogo fica como estava. */
class WrongVersion extends Error {
  constructor(
    message: string,
    readonly detail: string
  ) {
    super(message);
  }
}

const PROVEN = msg(
  "Os arquivos dela não combinam com os do seu jogo e não dá para adaptar: ele daria erro."
);
const SUSPECTED = msg(
  "O seu jogo é de outra versão, e não deu para adaptar os textos com segurança."
);

const friendlyError = (error: unknown) => {
  const { code, message } = error as NodeJS.ErrnoException;
  if (code === "EBUSY")
    return msg("Um arquivo do jogo está em uso. Feche o jogo e tente de novo.");
  if (code === "EPERM" || code === "EACCES") {
    return msg(
      "O Windows não deixou mexer na pasta do jogo. Feche o jogo e confira se a pasta não está protegida."
    );
  }
  if (code === "ENOSPC")
    return msg("Falta espaço no disco para aplicar a tradução");
  if (/fetch failed|network|aborted|timeout/i.test(message ?? "")) {
    return msg(
      "Não foi possível baixar a tradução. Confira a internet e tente de novo."
    );
  }
  if (/^7-Zip/.test(message ?? ""))
    return msg("Não foi possível abrir o pacote desta tradução");
  return message || msg("Algo deu errado ao aplicar a tradução");
};

interface Work {
  game: Game;
  root: string;
  translation: Translation;
  file: TranslationFile;
  request: ApplyRequest;
}

async function run(job: Job, work: Work) {
  const { translation, file, request } = work;
  const { signal } = job.abort;
  const folder = workFolder(translation.id);

  const info = await packageInfo(file.url, signal);
  await fs.mkdir(folder, { recursive: true });
  // Pacote, conteúdo dele e conteúdo do instalador.
  if (!(await hasRoomFor(folder, info.size * 4))) {
    throw Object.assign(new Error("Falta espaço"), { code: "ENOSPC" });
  }
  const archive = path.join(
    folder,
    `pacote${path.extname(new URL(file.url).pathname)}`
  );
  await downloadPackage(
    file.url,
    archive,
    info,
    (received) => info.size && update(job, { progress: received / info.size }),
    signal
  );

  update(job, { stage: "conferindo" });
  const unpacked = path.join(folder, "pacote");
  await fs.rm(unpacked, { recursive: true, force: true });
  await extractArchive(
    SevenZip.binaryPath,
    archive,
    unpacked,
    translation.password,
    signal
  );

  const installers = findInstallers(unpacked);
  const nameOf = (item: Installer) => path.relative(unpacked, item.file);
  const installer =
    installers.find((item) => nameOf(item) === request.installer) ??
    pickInstaller(
      installers,
      detectStore(work.root, work.game.executablePath!)
    );
  if (!installer && installers.length) {
    update(job, { stage: "escolher", installers: installers.map(nameOf) });
    return;
  }

  // Tradução aplicada antes sai primeiro: a cópia de segurança é sempre do jogo original.
  const previous = await appliedFolder(work.root);
  if (previous && (await readApplied(previous))?.undo)
    await undoTranslation(previous);

  const origin: Origin = {
    id: translation.id,
    title: translation.title,
    version: translation.version,
    updated: translation.updated,
    link: translation.link,
    file: file.url,
    forced: request.force || undefined,
  };
  let applied = await applyDirectly(job, work, origin, installer, unpacked);
  if (!applied && installer) {
    if (!request.useInstaller) {
      update(job, { stage: "so-instalador" });
      return;
    }
    applied = await applyWithInstaller(job, work, origin, installer);
  }
  if (applied) {
    update(job, { stage: "pronto", message: null });
    await fs
      .rm(folder, { recursive: true, force: true })
      .catch(() => undefined);
  } else if (!installer) {
    // Pacote sem instalador que não se encaixa na pasta: a pessoa segue as instruções da postagem.
    update(job, { stage: "pasta", folder: unpacked });
  }
}

/** Troca os arquivos sem abrir instalador nenhum. null = não há certeza suficiente para isso. */
async function applyDirectly(
  job: Job,
  work: Work,
  origin: Origin,
  installer: Installer | null,
  unpacked: string
): Promise<AppliedTranslation | null> {
  const { signal } = job.abort;
  const { game, root } = work;
  const content = installer
    ? await openInstaller(work, installer, `${unpacked}-arquivos`, signal)
    : { source: unpacked, files: await listFolder(unpacked), simple: true };
  if (!content) {
    assertVersion(work, []);
    return null;
  }

  const { source, followed, refusal } = content;
  // O roteiro do instalador já disse exatamente o que muda; sem ele, a lista de arquivos é a única pista.
  const plan = followed
    ? { files: content.files, simple: true }
    : planInstaller(content.files);
  plan.simple &&= content.simple;
  if (!plan.files.length) {
    assertVersion(work, []);
    return null;
  }

  const match = followed
    ? {
        folder: followed.folder,
        existing: countExisting(followed.folder, plan.files),
        total: plan.files.length,
      }
    : bestFolder(root, game.executablePath!, plan.files);
  logger.info(
    "Traduções:",
    origin.title,
    `${match.existing}/${match.total} arquivos existem em`,
    match.folder,
    followed ? "(pelo roteiro)" : "",
    plan.simple ? "" : "(só com o instalador)"
  );
  const pairs = pairsOf(plan.files, source, match.folder);
  if (
    pairs.length >= match.total * SURE_MATCH &&
    (await areSame(pairs, signal))
  ) {
    throw new Error("Este jogo já está com esta tradução");
  }
  const wrong = versionProblem(work, pairs);
  const adapted =
    (plan.simple || wrong) && match.existing >= match.total * ADAPT_MATCH
      ? await adaptTexts(work, plan, pairs, source, signal)
      : null;
  if (wrong && !adapted) throw wrong;
  if (refusal !== undefined && !adapted && !work.request.force)
    throw new WrongVersion(PROVEN, refusal);
  const isAdapted = !!adapted && (!!wrong || adapted.missing >= NEW_PHRASES);
  if (!isAdapted) {
    const isSure = followed
      ? followed.isRightFolder
      : match.existing >= match.total * SURE_MATCH;
    if (!plan.simple || !isSure) return null;
  } else {
    logger.info(
      "Traduções:",
      origin.title,
      `adaptada: ${adapted.done}/${adapted.total} frases,`,
      `${adapted.missing} novas no jogo`
    );
  }
  if (!(await canWrite(match.folder))) {
    throw Object.assign(new Error("Sem permissão"), { code: "EPERM" });
  }

  // O registro e as cópias ficam sempre na pasta do jogo, mesmo quando os arquivos são de uma dentro dela.
  const base = match.folder.startsWith(root) ? root : match.folder;
  const prefix = path.relative(base, match.folder).split(path.sep).join("/");
  const chosen = isAdapted
    ? adapted.files
    : plan.files.map(({ path: name }) => ({
        from: path.join(source, name),
        name,
      }));
  const files = chosen.map(({ from, name }) => ({
    from,
    to: path.posix.join(prefix, name),
  }));
  // Tudo precisa ter saído do pacote antes de tocar no jogo.
  for (const { from } of files) await fs.access(from);
  signal.throwIfAborted();

  job.folder = base;
  let done = 0;
  update(job, { stage: "aplicando", folder: base });
  const record = isAdapted
    ? { ...origin, adapted: { done: adapted.done, total: adapted.total } }
    : origin;
  const removed = isAdapted ? [] : (followed?.removed ?? []);
  return applyFiles(
    base,
    files,
    record,
    () => update(job, { stage: "aplicando", progress: ++done / files.length }),
    removed.map((name) => path.posix.join(prefix, name))
  );
}

/** Todos os arquivos da tradução já estão no jogo, idênticos. */
async function areSame(pairs: FilePair[], signal: AbortSignal) {
  for (const { original, translated } of pairs) {
    signal.throwIfAborted();
    const sizes = await Promise.all(
      [original, translated].map(async (file) => (await fs.stat(file)).size)
    );
    if (sizes[0] !== sizes[1]) return false;
  }
  for (const { original, translated } of pairs) {
    signal.throwIfAborted();
    if ((await hashFile(original)) !== (await hashFile(translated)))
      return false;
  }
  return true;
}

interface InstallerContents extends InnoContents {
  /** O que o roteiro do instalador faria neste jogo. */
  followed?: NsisResult;
  /** O instalador recusaria este jogo: o aviso que ele daria. */
  refusal?: string;
}

/** O que há dentro do instalador, sem executá-lo. null = não dá para ver tudo. */
async function openInstaller(
  { game, root, translation }: Work,
  { file, kind }: Installer,
  destination: string,
  signal: AbortSignal
): Promise<InstallerContents | null> {
  await fs.rm(destination, { recursive: true, force: true });
  const { binaryPath } = SevenZip;
  try {
    if (kind === "nsis") {
      const extracted = path.join(destination, "instalador");
      await fs.mkdir(extracted, { recursive: true });
      const outcome = await followNsis({
        sevenZip: binaryPath,
        installer: file,
        work: destination,
        extracted,
        root,
        executable: game.executablePath!,
        signal,
      });
      if (outcome.kind === "pronto") {
        const { result } = outcome;
        return { ...result, simple: true, followed: result };
      }
      logger.info(
        "Traduções:",
        translation.title,
        `roteiro ${outcome.kind}:`,
        outcome.reason
      );
      return {
        source: extracted,
        files: await listArchive(binaryPath, file),
        simple: false,
        refusal: outcome.kind === "recusado" ? outcome.reason : undefined,
      };
    }
    if (kind === "inno") {
      await extractInno(innoBinary(binaryPath), file, destination, signal);
      return await readInno(destination);
    }
  } catch (error) {
    signal.throwIfAborted();
    logger.warn("Traduções: não abriu por dentro; fica o instalador", error);
  }
  return null;
}

/** Leva os textos da tradução para os arquivos do jogo instalado. null = não dá para fazer com segurança. */
async function adaptTexts(
  { translation, request }: Work,
  { files, simple }: InstallerPlan,
  pairs: FilePair[],
  source: string,
  signal: AbortSignal
) {
  if (request.force || translation.kind === "dublagem") return null;
  const existing = new Set(pairs.map(({ name }) => name));
  // Num instalador com opções, só ele sabe quais dos arquivos novos usar.
  const added = (simple ? files : [])
    .filter(({ path: name }) => !existing.has(name))
    .map(({ path: name }) => ({ name, file: path.join(source, name) }));
  const destination = `${source}-adaptados`;
  await fs.rm(destination, { recursive: true, force: true });
  try {
    return await adaptPackage(pairs, added, destination, signal);
  } catch (error) {
    signal.throwIfAborted();
    logger.warn("Traduções: adaptar", error);
    return null;
  }
}

/** Arquivos da tradução que existem no jogo. Dos repetidos (opções do instalador), fica o primeiro. */
function pairsOf(
  files: { path: string }[],
  source: string,
  folder: string
): FilePair[] {
  return [
    ...new Map(files.map((file) => [file.path.toLowerCase(), file])).values(),
  ]
    .map(({ path: name }) => ({
      name,
      original: path.join(folder, name),
      translated: path.join(source, name),
    }))
    .filter(
      ({ original, translated }) =>
        existsSync(original) && existsSync(translated)
    );
}

/** Por que a tradução não é da versão instalada, antes de mexer em qualquer coisa. null = pode ser. */
function versionProblem(
  { game, root, translation, request }: Work,
  pairs: FilePair[]
): WrongVersion | null {
  if (request.force) return null;
  const mismatch = findMismatch(pairs);
  if (mismatch) return new WrongVersion(PROVEN, mismatch.name);

  const reasons =
    judge(
      {
        title: translation.game,
        releaseDate: null,
        ...installedFacts(game, root),
      },
      translation
    )?.reasons ?? [];
  const suspect = reasons.find(
    (reason) => reason === "jogo-mais-novo" || reason === "versao-diferente"
  );
  const confirmed = pairs.some(
    ({ original, translated }) => compareFiles(original, translated) === "mesma"
  );
  return suspect && !confirmed ? new WrongVersion(SUSPECTED, suspect) : null;
}

function assertVersion(work: Work, pairs: FilePair[]) {
  const problem = versionProblem(work, pairs);
  if (problem) throw problem;
}

async function listFolder(
  folder: string,
  prefix = ""
): ReturnType<typeof listArchive> {
  const entries = await fs.readdir(folder, { withFileTypes: true });
  const lists = await Promise.all(
    entries.map(async (entry) =>
      entry.isDirectory()
        ? listFolder(path.join(folder, entry.name), `${prefix}${entry.name}/`)
        : [{ path: prefix + entry.name, size: 0, folder: false }]
    )
  );
  return lists.flat().filter((entry) => !/^SENHA\.txt$/i.test(entry.path));
}

/** A melhor pasta dentro do jogo ou, se os caminhos começarem antes, uma acima dela. */
function bestFolder(
  root: string,
  executable: string,
  files: Parameters<typeof matchFolder>[2]
) {
  let best: FolderMatch = matchFolder(root, executable, files);
  let folder = path.dirname(root);
  for (let level = 0; level < 2 && !isShared(folder); level++) {
    // Só a própria pasta de cima, nunca as outras que ela tem dentro (outros jogos).
    const existing = countExisting(folder, files);
    if (existing > best.existing)
      best = { folder, existing, total: files.length };
    folder = path.dirname(folder);
  }
  return best;
}

async function applyWithInstaller(
  job: Job,
  { root, request }: Work,
  origin: Origin,
  installer: Installer
): Promise<AppliedTranslation | null> {
  const { signal } = job.abort;
  if (!(await canWrite(root)))
    throw Object.assign(new Error("Sem permissão"), { code: "EPERM" });

  const before = await takeSnapshot(root);
  const backedUp = !request.withoutBackup;
  if (backedUp) {
    if (!(await hasRoomFor(root, before.bytes))) {
      update(job, { stage: "sem-espaco" });
      return null;
    }
    let copied = 0;
    update(job, { stage: "guardando" });
    try {
      await backUp(
        root,
        [...before.files.keys()],
        (relative) => {
          copied += before.files.get(relative)?.size ?? 0;
          update(job, { stage: "guardando", progress: copied / before.bytes });
        },
        signal
      );
    } catch (error) {
      await discardBackup(root);
      throw error;
    }
  }
  await startInstaller(root, origin, before, backedUp);

  clipboard.writeText(root);
  update(job, { stage: "instalador", folder: root });
  job.waiting = { before, backedUp, origin };
  const opened = await runInstaller(installer, root);
  return verify(
    job,
    opened
      ? null
      : "A permissão do Windows para abrir o instalador não foi dada"
  );
}

/** Vê o que o instalador mudou no jogo. */
async function verify(job: Job, reason: string | null = null) {
  if (!job.waiting) return null;
  const { before, backedUp, origin } = job.waiting;
  update(job, { stage: "conferindo" });
  const applied = await recordInstaller(job.folder!, before, backedUp, origin);
  if (!applied) {
    update(job, { stage: "nada-mudou", message: reason });
    return null;
  }
  job.waiting = null;
  // Só com o instalador fechado dá para ver o que ele pôs no jogo: se for de outra versão, volta tudo.
  const mismatch = origin.forced
    ? null
    : findMismatch(replacedPairs(job.folder!, applied));
  if (mismatch) {
    await undoTranslation(job.folder!);
    throw new WrongVersion(PROVEN, mismatch.name);
  }
  return applied;
}

async function discardWaiting(job: Job | undefined) {
  if (!job?.waiting || !job.folder) return;
  const { before, backedUp, origin } = job.waiting;
  // Algo pode ter mudado depois da última conferência: nesse caso a cópia continua valendo.
  if (!(await recordInstaller(job.folder, before, backedUp, origin)))
    await discardBackup(job.folder);
  job.waiting = null;
}

/** O instalador terminou depois de a Medusa ter conferido: confere de novo. */
export async function verifyAgain(ref: GameRef) {
  const job = jobs.get(keyOf(ref));
  if (!job || isActive(job)) return job?.view ?? null;
  try {
    if (await verify(job)) update(job, { stage: "pronto", message: null });
  } catch (error) {
    update(job, {
      stage: error instanceof WrongVersion ? "incompativel" : "erro",
      message: friendlyError(error),
    });
  }
  return job?.view ?? null;
}

/** Cancela o que está em andamento ou fecha o aviso do que terminou. */
export async function closeJob(ref: GameRef) {
  const key = keyOf(ref);
  const job = jobs.get(key);
  if (!job) return null;
  if (isActive(job)) {
    // Com os arquivos do jogo sendo trocados ou o instalador aberto, não há como parar no meio.
    if (job.view.stage !== "aplicando" && job.view.stage !== "instalador")
      job.abort.abort();
    return job.view;
  }
  await discardWaiting(job);
  jobs.delete(key);
  return null;
}

export async function removeTranslation(ref: GameRef) {
  if (isActive(jobs.get(keyOf(ref))))
    throw new Error("Espere a tradução terminar de ser aplicada");
  await assertClosed(ref);
  const game = await getGame(ref);
  const root = game?.executablePath
    ? await gameFolder(game.executablePath)
    : null;
  const folder = root ? await appliedFolder(root) : null;
  if (!folder)
    throw new Error("Nenhuma tradução aplicada pela Medusa neste jogo");
  try {
    return await undoTranslation(folder);
  } catch (error) {
    throw new Error(friendlyError(error));
  }
}
