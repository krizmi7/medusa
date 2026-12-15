/**
 * Capas do Medusa: cache local das imagens dos jogos da biblioteca.
 *
 * O Hydra original recebe as URLs prontas do servidor central (/games/<loja>/<id>/assets),
 * guarda só as URLs no LevelDB e deixa o Chromium baixar as imagens a cada uso.
 * Aqui as URLs vêm de fontes públicas (CDN da Steam, resolvida por libre/steam-assets.cjs)
 * e, para os jogos da biblioteca, cada imagem é baixada uma vez para o disco e servida por
 * "local:". O banco continua guardando a URL original; a troca pelo arquivo local acontece
 * na leitura (localizeArt), então apagar o cache nunca quebra nada: a imagem volta a ser
 * baixada em segundo plano.
 */
import { net } from "electron";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { ASSETS_PATH } from "@main/constants";
import { logger } from "../logger";

export const ART_CACHE_PATH = path.join(ASSETS_PATH, "art-cache");

/** Campos de imagem que são cacheados. */
export const ART_FIELDS = [
  "coverImageUrl",
  "libraryImageUrl",
  "libraryHeroImageUrl",
  "logoImageUrl",
  "iconUrl",
] as const;
export type ArtField = (typeof ART_FIELDS)[number];
type ArtRecord = Partial<Record<ArtField, string | null>>;

const MAX_BYTES = 15 * 1024 * 1024;
const CONCURRENCY = 3;
const RETRY_AFTER_MS = 30 * 60 * 1000;
const EXTENSIONS: Record<string, string> = {
  "image/jpeg": ".jpg",
  "image/jpg": ".jpg",
  "image/png": ".png",
  "image/webp": ".webp",
  "image/gif": ".gif",
  "image/avif": ".avif",
};

const isRemote = (url: unknown): url is string =>
  typeof url === "string" && /^https:\/\//i.test(url);

const hashOf = (url: string) =>
  crypto.createHash("sha1").update(url).digest("hex").slice(0, 20);

/** Índice em memória: hash da URL -> caminho do arquivo no disco. */
let index: Map<string, string> | null = null;
function loadIndex() {
  if (index) return index;
  index = new Map();
  try {
    for (const name of fs.readdirSync(ART_CACHE_PATH)) {
      if (name.endsWith(".part")) continue;
      index.set(name.replace(/\.[^.]+$/, ""), path.join(ART_CACHE_PATH, name));
    }
  } catch {
    /* pasta ainda não existe */
  }
  return index;
}

const failures = new Map<string, number>();
const queued = new Set<string>();
const queue: string[] = [];
let running = 0;

async function download(url: string) {
  const key = hashOf(url);
  const response = await net.fetch(url, { signal: AbortSignal.timeout(30_000) });
  if (!response.ok) throw Error("HTTP " + response.status);
  const type = (response.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
  const extension = EXTENSIONS[type];
  if (!extension) throw Error("Tipo de arquivo inesperado: " + (type || "desconhecido"));
  const length = Number(response.headers.get("content-length") ?? 0);
  if (length > MAX_BYTES) throw Error("Imagem grande demais");
  const data = Buffer.from(await response.arrayBuffer());
  if (!data.length || data.length > MAX_BYTES) throw Error("Imagem vazia ou grande demais");
  await fs.promises.mkdir(ART_CACHE_PATH, { recursive: true });
  const file = path.join(ART_CACHE_PATH, key + extension);
  const temp = file + "." + process.pid + ".part";
  await fs.promises.writeFile(temp, data);
  await fs.promises.rename(temp, file);
  loadIndex().set(key, file);
}

function pump() {
  while (running < CONCURRENCY && queue.length) {
    const url = queue.shift()!;
    running++;
    download(url)
      .then(() => failures.delete(url))
      .catch((error) => {
        failures.set(url, Date.now());
        logger.warn("Capa não baixada", url, error instanceof Error ? error.message : error);
      })
      .finally(() => {
        running--;
        queued.delete(url);
        pump();
      });
  }
}

/** Agenda o download de uma imagem (sem esperar). */
export function prefetchArt(url: string | null | undefined) {
  if (!isRemote(url) || loadIndex().has(hashOf(url)) || queued.has(url)) return;
  const failedAt = failures.get(url);
  if (failedAt && Date.now() - failedAt < RETRY_AFTER_MS) return;
  queued.add(url);
  queue.push(url);
  pump();
}

/** URL local da imagem, se já estiver no cache; senão a própria URL (e agenda o download). */
export function localArtUrl(url: string | null | undefined): string | null | undefined {
  if (!isRemote(url)) return url;
  const file = loadIndex().get(hashOf(url));
  if (file) return "local:" + file;
  prefetchArt(url);
  return url;
}

/** Só o que já está no cache local (sem baixar nada): usado pelo Modo Lite. */
export function cachedArtUrl(url: string | null | undefined): string | null {
  if (!url) return null;
  if (!isRemote(url)) return url;
  const file = loadIndex().get(hashOf(url));
  return file ? "local:" + file : null;
}

const VERTICAL = /library_600x900|library_capsule/i;
/**
 * Versões antigas do Medusa gravavam a capa vertical em libraryImageUrl e o cabeçalho
 * horizontal em coverImageUrl (o contrário do Hydra). Corrige registros antigos na leitura.
 */
export function fixArtOrientation<T extends ArtRecord>(record: T): T {
  const { libraryImageUrl, coverImageUrl } = record;
  if (libraryImageUrl && VERTICAL.test(libraryImageUrl) && !(coverImageUrl && VERTICAL.test(coverImageUrl))) {
    return { ...record, libraryImageUrl: coverImageUrl ?? null, coverImageUrl: libraryImageUrl };
  }
  return record;
}

/** Troca as URLs de imagem de um registro pelas cópias locais (sem alterar o original). */
export function localizeArt<T extends ArtRecord>(record: T): T;
export function localizeArt<T extends ArtRecord>(record: T | null | undefined): T | null | undefined;
export function localizeArt<T extends ArtRecord>(record: T | null | undefined) {
  if (!record) return record;
  const copy: ArtRecord = fixArtOrientation({ ...record });
  for (const field of ART_FIELDS) {
    if (field in copy) copy[field] = localArtUrl(copy[field]) ?? copy[field];
  }
  return copy as T;
}

/**
 * Remove do cache as imagens que nenhum jogo da biblioteca usa mais.
 * Arquivos recentes (menos de 1 dia) ficam, para não apagar algo que acabou de ser baixado.
 */
export async function pruneArtCache(usedUrls: Iterable<string | null | undefined>) {
  const keep = new Set<string>();
  for (const url of usedUrls) if (isRemote(url)) keep.add(hashOf(url));
  const cache = loadIndex();
  let removed = 0;
  for (const [key, file] of [...cache]) {
    if (keep.has(key)) continue;
    try {
      const info = await fs.promises.stat(file);
      if (Date.now() - info.mtimeMs < 24 * 3600 * 1000) continue;
      await fs.promises.unlink(file);
      cache.delete(key);
      removed++;
    } catch {
      cache.delete(key);
    }
  }
  if (removed) logger.info("Capas antigas removidas do cache", removed);
}
