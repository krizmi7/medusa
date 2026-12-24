/**
 * A Medusa — cópia local da lista do Central de Traduções, sempre em dia.
 *
 * Só é lida quando alguém abre a página de um jogo. Depois da primeira vez, pede ao site só as postagens
 * que mudaram; se a conta não fechar (postagem apagada) ou a cada semana, lê a lista inteira de novo.
 */
import fs from "node:fs/promises";
import path from "node:path";
import { logger } from "../logger";
import { SystemPath } from "../system-path";
import {
  parseEntry,
  readFeed,
  SITE_URL,
  type Feed,
  type Translation,
} from "./site";

const FORMAT = 1;
const PAGE = 150;
const CHECK_EVERY = 3 * 3_600_000;
const FULL_EVERY = 7 * 86_400_000;
const RETRY_AFTER = 5 * 60_000;

interface Catalog {
  format: number;
  checkedAt: number;
  fullAt: number;
  /** Data da postagem mais recente já vista. */
  latest: string;
  /** Todas as postagens do site, inclusive as que não são de PC (para conferir a conta). */
  ids: string[];
  items: Translation[];
}

let current: Catalog | null = null;
let working: Promise<Catalog> | null = null;
let lastFailure = 0;

const file = () => path.join(SystemPath.getPath("userData"), "traducoes.json");

async function getPage(query: string): Promise<Feed> {
  const response = await fetch(
    `${SITE_URL}/feeds/posts/default?alt=json&${query}`,
    {
      signal: AbortSignal.timeout(60_000),
    }
  );
  if (!response.ok)
    throw new Error(`Central de Traduções respondeu ${response.status}`);
  return readFeed(await response.json());
}

async function getAll(query: string) {
  const entries: Feed["entries"] = [];
  let total = 0;
  do {
    const page = await getPage(
      `max-results=${PAGE}&start-index=${entries.length + 1}${query}`
    );
    if (!page.entries.length) break;
    total = page.total;
    entries.push(...page.entries);
  } while (entries.length < total);
  return entries;
}

const latestOf = (entries: Feed["entries"], fallback = "") =>
  entries.reduce(
    (latest, { updated }) =>
      !latest || Date.parse(updated.$t) > Date.parse(latest)
        ? updated.$t
        : latest,
    fallback
  );

async function readFull(): Promise<Catalog> {
  const entries = await getAll("");
  const items = entries
    .map(parseEntry)
    .filter((item): item is Translation => !!item);
  // O site mudou de formato ou respondeu pela metade: melhor continuar com a lista que já se tem.
  if (!items.length)
    throw new Error("Nenhuma tradução reconhecida no Central de Traduções");
  logger.info(
    "Traduções: lista completa",
    entries.length,
    "postagens,",
    items.length,
    "para PC"
  );
  return {
    format: FORMAT,
    checkedAt: Date.now(),
    fullAt: Date.now(),
    latest: latestOf(entries),
    ids: [...new Set(entries.map((entry) => entry.id.$t))],
    items,
  };
}

async function readChanges(old: Catalog): Promise<Catalog> {
  const since = encodeURIComponent(old.latest);
  const [changed, { total }] = await Promise.all([
    getAll(`&orderby=updated&updated-min=${since}`),
    getPage("max-results=1"),
  ]);
  const ids = new Set([...old.ids, ...changed.map((entry) => entry.id.$t)]);
  if (total !== ids.size) return readFull();

  const changedIds = new Set(changed.map((entry) => entry.id.$t));
  const items = changed
    .map(parseEntry)
    .filter((item): item is Translation => !!item);
  logger.info(
    "Traduções: conferido,",
    changed.length,
    "postagens mudaram,",
    total,
    "no total"
  );
  return {
    ...old,
    checkedAt: Date.now(),
    latest: latestOf(changed, old.latest),
    ids: [...ids],
    items: [...items, ...old.items.filter((item) => !changedIds.has(item.id))],
  };
}

async function refresh(): Promise<Catalog> {
  const old = current;
  const next =
    old && Date.now() - old.fullAt < FULL_EVERY
      ? await readChanges(old)
      : await readFull();
  await fs.writeFile(`${file()}.novo`, JSON.stringify(next));
  await fs.rename(`${file()}.novo`, file());
  return next;
}

async function readSaved() {
  try {
    const saved = JSON.parse(await fs.readFile(file(), "utf8")) as Catalog;
    return saved.format === FORMAT ? saved : null;
  } catch {
    return null;
  }
}

function startRefresh() {
  working ??= refresh()
    .then((next) => (current = next))
    .catch((error) => {
      lastFailure = Date.now();
      throw error;
    })
    .finally(() => (working = null));
  return working;
}

/** A lista em dia. Sem internet, a última que foi lida; sem nenhuma, null. */
export async function getTranslations(): Promise<Translation[] | null> {
  current ??= await readSaved();
  const stale = !current || Date.now() - current.checkedAt > CHECK_EVERY;
  if (stale && Date.now() - lastFailure > RETRY_AFTER) {
    await startRefresh().catch((error) =>
      logger.warn("Traduções: não foi possível atualizar a lista", error)
    );
  }
  return current?.items ?? null;
}
