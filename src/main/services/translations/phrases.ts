/**
 * A Medusa — onde está cada frase dentro de um arquivo de textos do jogo, e qual é o nome dela.
 *
 * Lê JSON, XML, "nome = valor", tabelas e linhas soltas. Só aponta posições: o arquivo nunca é remontado, então
 * tudo o que não for frase fica idêntico. Testado em scripts/medusa/test-traducoes.mjs.
 */
import { quotedTexts, readAligned } from "./skeleton";

// ===== Codificação =====

type Encoding = "utf16le" | "utf16be" | "utf8" | "latin1";
export interface Decoded {
  text: string;
  encoding: Encoding;
  bom: boolean;
  /** Só letras sem acento: a codificação de 8 bits não faz diferença. */
  ascii: boolean;
}

const isUtf8 = (bytes: Buffer) => {
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return true;
  } catch {
    return false;
  }
};
/** Tabulação e quebra de linha são texto; o resto, não. */
// eslint-disable-next-line no-control-regex
const CONTROLS = /[\0-\x08\x0b\x0c\x0e-\x1f]/;

/** Bytes de 8 bits que não são UTF-8 ficam em latin1, que vai e volta sem perder nenhum. null = não é texto. */
export function decodeText(bytes: Buffer): Decoded | null {
  const wide = (encoding: Encoding, bom: boolean): Decoded | null => {
    const body = bytes.subarray(bom ? 2 : 0);
    if (body.length % 2) return null;
    const ordered = encoding === "utf16be" ? Buffer.from(body).swap16() : body;
    const text = ordered.toString("utf16le");
    // Muitos formatos binários também têm zeros intercalados.
    if (CONTROLS.test(text)) return null;
    return { text, encoding, bom, ascii: false };
  };
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return wide("utf16le", true);
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return wide("utf16be", true);

  const start = bytes.subarray(0, 4096);
  const zeros = start.filter((byte, at) => at % 2 === 1 && !byte).length;
  if (start.length > 8 && zeros > start.length * 0.4)
    return wide("utf16le", false);

  if (CONTROLS.test(bytes.toString("latin1"))) return null;
  const bom = bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf;
  const body = bom ? bytes.subarray(3) : bytes;
  const encoding = isUtf8(body) ? "utf8" : "latin1";
  return {
    text: body.toString(encoding),
    encoding,
    bom,
    ascii: !bom && body.every((byte) => byte < 128),
  };
}

const BOMS: Record<Encoding, number[]> = {
  utf16le: [0xff, 0xfe],
  utf16be: [0xfe, 0xff],
  utf8: [0xef, 0xbb, 0xbf],
  latin1: [],
};

export function encodeText(
  text: string,
  { encoding, bom }: Pick<Decoded, "encoding" | "bom">
) {
  const body =
    encoding === "utf16be"
      ? Buffer.from(text, "utf16le").swap16()
      : Buffer.from(text, encoding);
  return bom ? Buffer.concat([Buffer.from(BOMS[encoding]), body]) : body;
}

// ===== Frases =====

export interface Entry {
  /** Nome da frase no arquivo, com o caminho até ela. Repetido = só a ordem diferencia. */
  key: string;
  /** Onde o valor está no texto. */
  start: number;
  end: number;
}
export interface Phrases {
  format: string;
  /** Os dois arquivos têm as mesmas linhas: nenhuma frase entrou nem saiu. */
  isWhole?: boolean;
  entries: Entry[];
}

/** Um nível do JSON ou do XML, com o que o identifica entre os irmãos. */
interface Level {
  name: string;
  id: string | null;
}
interface Found extends Omit<Entry, "key"> {
  levels: Level[];
  name: string;
}
const withKeys = (format: string, found: Found[]): Phrases => ({
  format,
  // Montado no fim: o identificador de um nível pode vir depois das frases dele.
  entries: found.map(({ levels, name, start, end }) => ({
    key: [
      ...levels.map((level) => `${level.name}#${level.id ?? ""}`),
      name,
    ].join("/"),
    start,
    end,
  })),
});

/** "id", "text_id" e "textID", mas não "grid" nem "valid". */
const ID_FIELD = /^(?:(?:.*_)?(?:id|ID|Id)|.*[a-z]I[dD]|[Kk]ey|KEY|hash|code)$/;
const isIdAttribute = (name: string) =>
  ID_FIELD.test(name) || /^(?:name|label|tag|ref)$/i.test(name);

function readJson(text: string): Phrases | null {
  try {
    JSON.parse(text);
  } catch {
    return null;
  }
  const found: Found[] = [];
  const levels: (Level & { isArray: boolean })[] = [];
  let field = "";
  for (const token of text.matchAll(
    /("(?:[^"\\]|\\.)*")(\s*:)?|[{}[\]]|[^\s{}[\],:"]+/g
  )) {
    const [value, quoted, isField] = token;
    const top = levels.at(-1);
    const name = top && !top.isArray ? field : "";
    if (isField) field = quoted.slice(1, -1);
    else if (value === "{" || value === "[")
      levels.push({ name, id: null, isArray: value === "[" });
    else if (value === "}" || value === "]") levels.pop();
    else if (top) {
      if (ID_FIELD.test(name)) top.id ??= value;
      if (quoted) {
        const start = token.index + 1;
        found.push({
          levels: [...levels],
          name,
          start,
          end: start + quoted.length - 2,
        });
      }
    }
  }
  return withKeys("json", found);
}

const XML_TOKENS =
  /<!--[\s\S]*?-->|<!\[CDATA\[[\s\S]*?\]\]>|<[?!][^>]*>|<\/?[^\s<>/]+(?:\s+[^\s=<>/]+\s*=\s*(?:"[^"]*"|'[^']*'))*\s*\/?>|[^<]+|</g;

function readXml(text: string): Phrases | null {
  if (!/^\s*</.test(text)) return null;
  const found: Found[] = [];
  const levels: (Level & { isLeaf: boolean })[] = [];

  for (const { 0: value, index } of text.matchAll(XML_TOKENS)) {
    if (value === "<") return null;
    const isData = value.startsWith("<![CDATA[");
    if (!isData && /^<[?!]/.test(value)) continue;

    if (value.startsWith("</")) {
      const level = levels.pop();
      if (level?.name !== value.slice(2, -1).trim()) return null;
      const parent = levels.at(-1);
      const last = found.at(-1);
      // <Entry><ID>5</ID><Text>…</Text></Entry>
      const isId = parent && level.isLeaf && ID_FIELD.test(level.name);
      if (isId && last?.levels.at(-1) === level)
        parent.id ??= text.slice(last.start, last.end);
      continue;
    }

    if (value.startsWith("<") && !isData) {
      const name = /^<([^\s/>]+)/.exec(value)![1];
      const attributes = [
        ...value.matchAll(/\s([^\s=<>/]+)\s*=\s*("[^"]*"|'[^']*')/g),
      ];
      const ids = attributes.filter(([, own]) => isIdAttribute(own));
      const id = ids.map(([, , quoted]) => quoted.slice(1, -1)).join("|");
      const level = { name, id: id || null, isLeaf: true };
      const parent = levels.at(-1);
      if (parent) parent.isLeaf = false;
      for (const attribute of attributes) {
        if (ids.includes(attribute)) continue;
        const [all, own, quoted] = attribute;
        const end = index + attribute.index + all.length - 1;
        found.push({
          levels: [...levels, level],
          name: `@${own}`,
          start: end - quoted.length + 2,
          end,
        });
      }
      if (!value.endsWith("/>")) levels.push(level);
      continue;
    }

    if (!value.trim() || !levels.length) continue;
    const lead = isData ? 9 : value.length - value.trimStart().length;
    const tail = isData ? 3 : value.length - value.trimEnd().length;
    found.push({
      levels: [...levels],
      name: "",
      start: index + lead,
      end: index + value.length - tail,
    });
  }
  return levels.length || !found.length ? null : withKeys("xml", found);
}

const COMMENT = /^\s*(?:;|\/\/|#(?!\w+\s*=))/;
const SECTION = /^\s*\[([^\]]+)\]\s*$/;
/** nome = valor, nome: valor ou "nome" "valor". */
const NAMED =
  /^(\s*(?:"([^"]{1,200})"|([>*!%]?[\w.$&@()[\]-][\w.$&@()[\] :/\\-]{0,199}?))(?:\s*=\s*|\s*:\s+|(?<=")\s+(?=")))(\S.*?)?\s*$/;

function linesOf(text: string) {
  let start = 0;
  return text.split("\n").map((raw) => {
    const line = { text: raw.replace(/\r$/, ""), start };
    start += raw.length + 1;
    return line;
  });
}

function readNamed(text: string): Phrases | null {
  const entries: Entry[] = [];
  let section = "";
  let others = 0;
  for (const line of linesOf(text)) {
    if (!line.text.trim() || COMMENT.test(line.text)) continue;
    if (/^\s*[{}],?\s*$/.test(line.text)) continue;
    const title = SECTION.exec(line.text)?.[1];
    if (title) {
      section = title.trim().toLowerCase();
      continue;
    }
    const [, lead, quoted, plain, value = ""] = NAMED.exec(line.text) ?? [];
    if (!lead) {
      others++;
      continue;
    }
    const start = line.start + lead.length;
    const name = (quoted ?? plain).trim();
    // FIELD_ID="Frase 1", seguido de TEXT="…".
    if (ID_FIELD.test(name)) {
      section = value.toLowerCase();
      continue;
    }
    entries.push({
      key: `${section}/${name.toLowerCase()}`,
      start,
      end: start + value.length,
    });
  }
  return entries.length >= 3 && others <= entries.length * 0.15
    ? { format: "nomes", entries }
    : null;
}

type Cell = Pick<Entry, "start" | "end">;

function splitTable(text: string, delimiter: string) {
  const rows: Cell[][] = [[]];
  let start = 0;
  let isQuoted = false;
  for (let at = 0; at <= text.length; at++) {
    const char = text[at];
    if (char === '"' && (isQuoted || at === start)) isQuoted = !isQuoted;
    const isEnd =
      at === text.length ||
      (!isQuoted && (char === delimiter || char === "\n"));
    if (!isEnd) continue;
    const end = char !== delimiter && text[at - 1] === "\r" ? at - 1 : at;
    rows.at(-1)!.push({ start, end: Math.max(start, end) });
    if (char === "\n") rows.push([]);
    start = at + 1;
  }
  return rows.filter((row) =>
    row.some((cell) => text.slice(cell.start, cell.end).trim())
  );
}

/** Tabela com o nome da frase na primeira coluna. */
function readTable(text: string, delimiter: string): Phrases | null {
  const rows = splitTable(text, delimiter);
  const sizes = rows.map((row) => row.length).sort((a, b) => a - b);
  const columns = sizes[Math.floor(sizes.length / 2)] ?? 0;
  const table = rows.filter((row) => row.length === columns);
  if (columns < 2 || table.length < 3 || table.length < rows.length * 0.85)
    return null;

  const names = table.map(([cell]) => text.slice(cell.start, cell.end).trim());
  const valid = names.filter((name) => /^\S{1,200}$/.test(name)).length;
  if (new Set(names).size < names.length * 0.95 || valid < names.length * 0.9) {
    return null;
  }
  return {
    format: `tabela ${delimiter}${columns}`,
    entries: table.flatMap((row, at) =>
      row.slice(1).map((cell, column) => ({
        key: `${String.fromCharCode(97 + column)}:${names[at]}`,
        ...cell,
      }))
    ),
  };
}

/** Uma linha só com o nome (IDS_MENU_1) e, abaixo dela, a frase. */
const NAME_LINE = /^\s*[#@&$[]?[A-Za-z][\w.-]*[_\d][\w.-]*\]?\s*$/;

function readTitled(text: string): Phrases | null {
  const lines = linesOf(text);
  const titles = lines.filter((line) => NAME_LINE.test(line.text));
  const names = new Set(titles.map((line) => line.text.trim()));
  if (titles.length < 5 || names.size < titles.length * 0.95) return null;
  const used = lines.filter((line) => line.text.trim()).length;
  if (titles.length < used * 0.1) return null;
  return {
    format: "titulos",
    entries: titles.map((title, at) => {
      const start = title.start + title.text.length;
      const body = text.slice(start, titles[at + 1]?.start);
      const lead = body.length - body.trimStart().length;
      return {
        key: `${title.text.trim()}`,
        start: start + lead,
        end: start + Math.max(lead, body.trimEnd().length),
      };
    }),
  };
}

/** XML com erros, que muitos jogos aceitam: só os elementos simples que têm nome. */
function readLooseXml(text: string): Phrases | null {
  const elements = [
    ...text.matchAll(
      /<(\w+)\b[^<>]*?\s(?:id|name|key)\s*=\s*"([^"]*)"[^<>]*>([^<]*)<\/\1>/gi
    ),
  ];
  if (elements.length < 5) return null;
  return {
    format: "xml solto",
    entries: elements.map(({ 0: all, 1: tag, 2: id, 3: value, index }) => {
      const end = index + all.length - tag.length - 3;
      return { key: `${tag}#${id}`, start: end - value.length, end };
    }),
  };
}

/** Uma frase por linha, sem nome: só servem quando os dois arquivos têm as mesmas linhas. */
const readLines = (text: string): Phrases => ({
  format: "linhas",
  entries: linesOf(text)
    .filter((line) => line.text.trim())
    .map(({ text: line, start }) => ({
      key: "",
      start,
      end: start + line.length,
    })),
});

const READERS: ((text: string) => Phrases | null)[] = [
  readJson,
  readXml,
  readLooseXml,
  readNamed,
  ...["\t", ";", ",", "|"].map(
    (delimiter) => (text: string) => readTable(text, delimiter)
  ),
  readTitled,
];

export const readPhrases = (text: string): Phrases =>
  READERS.reduce<Phrases | null>(
    (found, reader) => found ?? reader(text),
    null
  ) ?? readLines(text);

/** Lê os dois arquivos do mesmo jeito. */
export function readBoth(own: string, other: string): [Phrases, Phrases] {
  for (const reader of READERS) {
    const [a, b] = [reader(own), reader(other)];
    if (a && b && a.format === b.format) return [a, b];
  }
  return readAligned(own, other) ?? [readLines(own), readLines(other)];
}

const quotedOnly = (text: string): Phrases => ({
  format: "roteiro",
  entries: quotedTexts(text).map((entry, at) => ({ ...entry, key: `${at}` })),
});
/** Dois roteiros: fora das aspas é código. */
export const readScripts = (own: string, other: string): [Phrases, Phrases] =>
  readAligned(own, other) ?? [
    quotedOnly(own),
    { format: "roteiro", entries: [] },
  ];
