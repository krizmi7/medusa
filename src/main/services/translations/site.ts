/**
 * A Medusa — traduções feitas por fãs publicadas no Central de Traduções (centraldetraducoes.net.br).
 *
 * A lista vem do feed público do próprio site (Blogger). Nada é copiado nem hospedado pela Medusa: ela
 * guarda só os dados da postagem, mostra os créditos e baixa do endereço que a postagem indica.
 * Sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import type { TranslationFile, TranslationKind } from "@types";

export const SITE_URL = "https://www.centraldetraducoes.net.br";
export const SITE_DONATION_URL = `${SITE_URL}/p/doacao.html`;
/** Senha pública dos pacotes, escrita em todas as postagens. */
export const PACKAGE_PASSWORD = "centraldetraducoes.net.br";

/** Só o repositório oficial do site: um endereço diferente na postagem abre no navegador da pessoa. */
const PACKAGE_PREFIX = "/CentralDeTraducoes/";
const PACKAGE_HOST = "huggingface.co";

export interface Translation {
  id: string;
  title: string;
  /** Nome do jogo, tirado do título da postagem. */
  game: string;
  kind: TranslationKind;
  language: "pt-BR" | "pt-PT";
  /** Conteúdo adicional (DLC ou expansão), e não o jogo base. */
  addon: boolean;
  version: string;
  supported: string;
  sourceLanguage: string;
  size: string;
  /** Primeira data de lançamento da tradução (AAAA-MM-DD). */
  released: string | null;
  /** Última data que a postagem dá para a tradução: lançamento ou atualização. */
  revised: string | null;
  updated: string;
  link: string;
  credits: string;
  notes: string[];
  password: string;
  files: TranslationFile[];
}

interface FeedEntry {
  id: { $t: string };
  title: { $t: string };
  updated: { $t: string };
  category?: { term: string }[];
  link?: { rel: string; href: string }[];
  content?: { $t: string };
}

export interface Feed {
  total: number;
  entries: FeedEntry[];
}

export const readFeed = (json: unknown): Feed => {
  const feed = (json as { feed?: Record<string, unknown> })?.feed;
  if (!feed) throw new Error("Resposta inesperada do Central de Traduções");
  const total = feed.openSearch$totalResults as { $t: string } | undefined;
  return {
    total: Number(total?.$t ?? 0),
    entries: (feed.entry as FeedEntry[] | undefined) ?? [],
  };
};

const ENTITIES: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
  ndash: "–",
  mdash: "—",
};
const decodeEntities = (text: string) =>
  text.replace(/&(?:#(\d+)|#x([\da-f]+)|(\w+));/gi, (all, dec, hex, name) => {
    if (dec) return String.fromCodePoint(Number(dec));
    if (hex) return String.fromCodePoint(Number.parseInt(hex, 16));
    return ENTITIES[String(name).toLowerCase()] ?? all;
  });

const htmlToLines = (html: string) =>
  decodeEntities(
    html
      .replace(/<(script|style)[\s\S]*?<\/\1>/gi, "")
      .replace(/<br\s*\/?>|<\/(?:li|p|div|h\d|ul|ol)>/gi, "\n")
      .replace(/<[^>]+>/g, "")
  )
    .split("\n")
    .map((line) => line.replace(/\s+/g, " ").trim())
    .filter(Boolean);

const TITLE =
  /^(Tradução \+ Dublagem|Dublagem \+ Tradução|Tradução|Dublagem)\s+(?:d[aeo]s?\s+)?(.+?)\s*[–—-]\s*PC\s*\[(PT-BR|PT-PT)\]/i;
const readKind = (label: string): TranslationKind => {
  if (label.includes("+")) return "texto-dublagem";
  return /^dublagem/i.test(label) ? "dublagem" : "texto";
};
const ADDON = /\((?:DLC|Expans[aã]o)\)\s*$/i;

const TEAMS: Record<string, string> = {
  CDT: "Central de Traduções",
  TG: "Tribo Gamer",
  GV: "GameVicio",
  SCUMMBR: "ScummBR",
};

const readFile = (href: string): TranslationFile | null => {
  let url: URL;
  try {
    url = new URL(decodeEntities(href));
  } catch {
    return null;
  }
  if (
    url.protocol !== "https:" ||
    url.hostname !== PACKAGE_HOST ||
    !url.pathname.startsWith(PACKAGE_PREFIX) ||
    !/\.(?:rar|zip|7z)$/i.test(url.pathname)
  ) {
    return null;
  }

  const parts = url.pathname.split("/").map((part) => {
    try {
      return decodeURIComponent(part);
    } catch {
      return part;
    }
  });
  const folder = parts.find((part) => /^TRADUÇÕES /i.test(part)) ?? "";
  return {
    url: url.href,
    name: (parts.at(-1) ?? "")
      .replace(/\.\w+$/, "")
      .replace(/\s*\[CentralDeTraducoes\.net\.br\]/i, ""),
    team: TEAMS[folder.replace(/^TRADUÇÕES /i, "").toUpperCase()] ?? null,
  };
};

const isoDate = (text: string | undefined) => {
  const match = /(\d{1,2})\/(\d{1,2})\/(\d{4})/.exec(text ?? "");
  if (!match) return null;
  return `${match[3]}-${match[2].padStart(2, "0")}-${match[1].padStart(2, "0")}`;
};

/** Sem data de lançamento: o mês em que a postagem nasceu, que faz parte do endereço dela. */
const postDate = (link: string) => {
  const match = /\/(\d{4})\/(\d{2})\//.exec(link);
  return match ? `${match[1]}-${match[2]}-01` : null;
};

const lastDate = (lines: string[], link: string) =>
  [
    postDate(link),
    ...lines
      .filter((line) => /^(?:Lançamento|Atualização)\s*:/i.test(line))
      .map(isoDate),
  ]
    .filter((date): date is string => !!date)
    .sort()
    .at(-1) ?? null;

/** Uma postagem do feed → tradução para PC, ou null (consoles e postagens fora do padrão). */
export function parseEntry(entry: FeedEntry): Translation | null {
  const title = decodeEntities(entry.title.$t).replace(/\s+/g, " ").trim();
  const match = TITLE.exec(title);
  const link = entry.link?.find((item) => item.rel === "alternate")?.href;
  if (!match || !link) return null;

  const html = entry.content?.$t ?? "";
  const lines = htmlToLines(html);
  const field = (label: RegExp) => {
    for (const line of lines) {
      const found = label.exec(line);
      if (found) return line.slice(found[0].length).trim();
    }
    return "";
  };

  const notesStart = lines.findIndex((line) =>
    /^Observaç(?:ão|ões)\s*:/i.test(line)
  );
  const notes: string[] = [];
  if (notesStart >= 0) {
    for (const line of lines.slice(notesStart + 1)) {
      if (/^(?:Senha para Descompactar|DOWNLOAD|Cr[eé]ditos)/i.test(line))
        break;
      if (line.length > 3) notes.push(line);
      if (notes.length === 12) break;
    }
  }

  const creditTeams = lines
    .map((line) => /^Cr[eé]ditos\s+(.+?)\s*:$/i.exec(line)?.[1])
    .filter((team): team is string => !!team);
  const people = field(/^Tradutor(?:\(es\)|es)?\s*:/i);
  const files = new Map<string, TranslationFile>();
  for (const href of html.matchAll(/href\s*=\s*(?:"([^"]*)"|'([^']*)')/gi)) {
    const file = readFile(href[1] ?? href[2]);
    if (file) files.set(file.url, file);
  }

  return {
    id: entry.id.$t,
    title,
    game: match[2].replace(ADDON, "").trim(),
    kind: readKind(match[1]),
    language: match[3].toUpperCase() === "PT-PT" ? "pt-PT" : "pt-BR",
    addon: ADDON.test(match[2]),
    version: field(/^Versão\s*:/i),
    supported: field(/^Versão Suportada\s*:/i),
    sourceLanguage: field(/^Idioma Suportado\s*:/i),
    size: field(/^Tamanho\s*:/i),
    released:
      isoDate(lines.find((line) => /^Lançamento\s*:/i.test(line))) ??
      postDate(link),
    revised: lastDate(lines, link),
    updated: entry.updated.$t,
    link: link.replace(/^http:/, "https:"),
    credits: [creditTeams.join(", "), people].filter(Boolean).join(" · "),
    notes,
    password: field(/^Senha para Descompactar\s*:/i) || PACKAGE_PASSWORD,
    files: [...files.values()],
  };
}
