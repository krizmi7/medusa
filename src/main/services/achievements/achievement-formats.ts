/**
 * Medusa — o que está escrito em cada arquivo de conquistas de emulador.
 *
 * Contas puras sobre o conteúdo (sem disco nem banco). Um pedaço estranho do arquivo não derruba o resto, e o que não
 * está escrito como desbloqueado não é marcado: progresso completo, sozinho, não prova a conquista.
 * O formato binário do SmartSteamEmu foi conhecido pelo projeto Achievements, de JokerVerse (MIT).
 * Testado em scripts/medusa/test-conquistas.mjs.
 */
import { Cracker } from "@shared";
import type { AchievementProgress } from "@types";

export interface FileAchievement {
  name: string;
  /** Em ms; 0 = desbloqueada sem data; null = ainda bloqueada. */
  unlockTime: number | null;
  progress?: AchievementProgress;
}

/** O arquivo guarda só um código do nome; `namesFromCodes` troca pelo nome de verdade. */
const CODE = "crc:";

export function decodeText(data: Buffer) {
  if (data[0] === 0xfe && data[1] === 0xff) {
    const size = data.length - (data.length % 2);
    return Buffer.from(data.subarray(0, size))
      .swap16()
      .toString("utf16le")
      .replace(/^\uFEFF/, "");
  }
  const isWide =
    (data[0] === 0xff && data[1] === 0xfe) || data.subarray(0, 512).includes(0);
  return data.toString(isWide ? "utf16le" : "utf8").replace(/^\uFEFF/, "");
}

type Section = Record<string, string>;

/** Seções de um .ini. Linhas soltas, antes de qualquer seção, são ignoradas. */
export function iniSections(text: string) {
  const sections = new Map<string, Section>();
  let current: Section | null = null;
  for (const raw of text.split(/[\r\n]+/)) {
    const line = raw.trim();
    if (!line || line.startsWith("###") || line.startsWith(";")) continue;
    if (line.startsWith("[") && line.endsWith("]")) {
      const name = line.slice(1, -1);
      current = sections.get(name) ?? {};
      sections.set(name, current);
      continue;
    }
    const at = line.indexOf("=");
    if (current && at > 0)
      current[line.slice(0, at).trim()] = line.slice(at + 1).trim();
  }
  return sections;
}

/** O mesmo campo aparece com maiúsculas diferentes de um emulador para outro. */
function field(section: Section, ...names: string[]) {
  const wanted = names.map((name) => name.toLowerCase());
  const key = Object.keys(section).find((name) =>
    wanted.includes(name.toLowerCase())
  );
  return key === undefined ? undefined : section[key];
}

const isYes = (value: unknown) =>
  value === true ||
  ["1", "true", "yes"].includes(
    String(value ?? "")
      .trim()
      .toLowerCase()
  );

const seconds = (value: unknown) => {
  const time = Number(value);
  return Number.isFinite(time) && time > 0 ? time * 1000 : 0;
};

/** Alguns gravam só os milhares de segundos (7 algarismos). */
const looseSeconds = (value: string | undefined) =>
  value?.length === 7 ? seconds(value) * 1000 : seconds(value);

/** Número de 32 bits escrito em hexadecimal, byte menos importante primeiro ("01000000" = 1). */
function littleEndian(value: string | undefined) {
  return value && /^[0-9a-f]{8}/i.test(value)
    ? Buffer.from(value.slice(0, 8), "hex").readUInt32LE(0)
    : null;
}

function progressOf(
  value: unknown,
  max: unknown
): Pick<FileAchievement, "progress"> {
  if (value === undefined || value === null || value === "" || !max) return {};
  const progress = { value: Number(value), max: Number(max) };
  const isValid =
    Number.isFinite(progress.value) &&
    Number.isFinite(progress.max) &&
    progress.max > 0 &&
    progress.value >= 0;
  return isValid
    ? {
        progress: {
          ...progress,
          value: Math.min(progress.value, progress.max),
        },
      }
    : {};
}

function fromSections(
  text: string,
  read: (section: Section) => Omit<FileAchievement, "name"> | null
) {
  const list: FileAchievement[] = [];
  for (const [name, section] of iniSections(text)) {
    const found = read(section);
    if (found) list.push({ name, ...found });
  }
  return list;
}

/** CODEX, RUNE, OnlineFix, CreamAPI: uma seção por conquista, com o estado por extenso. */
const plain = (section: Section) => {
  const state = field(section, "achieved", "unlocked");
  if (state === undefined) return null;
  return {
    unlockTime: isYes(state)
      ? looseSeconds(
          field(
            section,
            "unlocktime",
            "timeunlocked",
            "unlockedtime",
            "timestamp",
            "time"
          )
        )
      : null,
    ...progressOf(field(section, "curprogress"), field(section, "maxprogress")),
  };
};

/** RLD!: uma seção por conquista, com os números em hexadecimal. */
const hexadecimal = (section: Section) => {
  const state = littleEndian(field(section, "state"));
  if (state === null) return null;
  return {
    unlockTime:
      state === 1 ? (littleEndian(field(section, "time")) ?? 0) * 1000 : null,
    ...progressOf(
      littleEndian(field(section, "curprogress")),
      littleEndian(field(section, "maxprogress"))
    ),
  };
};

const either = (section: Section) => plain(section) ?? hexadecimal(section);

interface JsonEntry {
  name?: string;
  earned?: unknown;
  earned_time?: unknown;
  progress?: unknown;
  max_progress?: unknown;
}

function goldberg(data: unknown): FileAchievement[] {
  if (!data || typeof data !== "object") return [];
  const entries: [string | undefined, JsonEntry][] = Array.isArray(data)
    ? data.map((item: JsonEntry) => [item?.name, item])
    : Object.entries(data as Record<string, JsonEntry>);
  const list: FileAchievement[] = [];
  for (const [name, item] of entries) {
    // Sem "earned" é a lista de definições do jogo, e não o que foi feito.
    if (!name || !item || typeof item !== "object" || item.earned === undefined)
      continue;
    list.push({
      name,
      unlockTime: isYes(item.earned) ? seconds(item.earned_time) : null,
      ...progressOf(item.progress, item.max_progress),
    });
  }
  return list;
}

/** Nemirtingas (GOG): { "NOME": { "unlock_time": 1700000000 } }, com -1 enquanto está bloqueada. */
function nemirtingas(data: unknown): FileAchievement[] {
  if (!data || typeof data !== "object" || Array.isArray(data)) return [];
  const entries = Object.entries(data as Record<string, unknown>);
  return entries.flatMap(([name, item]) => {
    const time = (item as { unlock_time?: unknown } | null)?.unlock_time;
    if (!name || time === undefined) return [];
    return [{ name, unlockTime: seconds(time) || null }];
  });
}

/** SKIDROW: [Achievements] NOME=1@...@data */
function skidrow(text: string): FileAchievement[] {
  const section = iniSections(text).get("Achievements") ?? {};
  return Object.entries(section).map(([name, value]) => {
    const parts = value.split("@");
    return {
      name,
      unlockTime: parts[0] === "1" ? seconds(parts[parts.length - 1]) : null,
    };
  });
}

/** 3DM: [State] NOME=0101 e [Time] NOME=data em hexadecimal */
function threeDm(text: string): FileAchievement[] {
  const sections = iniSections(text);
  const times = sections.get("Time") ?? {};
  return Object.entries(sections.get("State") ?? {}).map(([name, state]) => ({
    name,
    unlockTime:
      state === "0101" ? (littleEndian(times[name]) ?? 0) * 1000 : null,
  }));
}

/** Tenoke: [ACHIEVEMENTS] "NOME" = {unlocked = true, time = 1700000000} */
function tenoke(text: string): FileAchievement[] {
  return Object.entries(iniSections(text).get("ACHIEVEMENTS") ?? {}).map(
    ([name, value]) => {
      const inside: Section = {};
      for (const part of value.replace(/^\{|\}$/g, "").split(",")) {
        const [key, content] = part.split("=");
        if (content !== undefined) inside[key.trim()] = content.trim();
      }
      return {
        name: name.replace(/"/g, ""),
        unlockTime: isYes(field(inside, "unlocked"))
          ? seconds(field(inside, "time"))
          : null,
      };
    }
  );
}

function razor(text: string): FileAchievement[] {
  return text
    .split(/[\r\n]+/)
    .filter(Boolean)
    .map((line) => {
      const [name, unlocked, time] = line.split(" ");
      return { name, unlockTime: unlocked === "1" ? seconds(time) : null };
    });
}

/** SmartSteamEmu (stats.bin): quantidade e, para cada item, 24 bytes — código do nome, data e estado. */
function smartSteamEmu(data: Buffer): FileAchievement[] {
  const count = data.length >= 4 ? data.readInt32LE(0) : -1;
  if (count < 0 || data.length !== 4 + count * 24)
    throw RangeError("stats.bin");
  return Array.from({ length: count }, (_, index) => {
    const at = 4 + index * 24;
    const state = data.readInt32LE(at + 20);
    return {
      name: `${CODE}${data.readUInt32LE(at).toString(16).padStart(8, "0")}`,
      unlockTime: state === 1 ? seconds(data.readInt32LE(at + 8)) : null,
      isStat: state !== 0 && state !== 1,
    };
  }).flatMap(({ isStat, ...item }) => (isStat ? [] : [item]));
}

interface SteamItem {
  bAchieved?: boolean;
  strID?: string;
  rtUnlocked?: number;
}

type SteamCache = [
  string,
  {
    data?: {
      vecHighlight?: SteamItem[];
      vecAchievedHidden?: SteamItem[];
    };
  },
][];

function steamCache(data: unknown): FileAchievement[] {
  if (!Array.isArray(data)) return [];
  const lists = (data as SteamCache).find(([key]) => key === "achievements")?.[1]
    ?.data;
  // As secretas já desbloqueadas ficam numa lista à parte; a mesma conquista pode estar nas duas.
  const list = new Map(
    [...(lists?.vecAchievedHidden ?? []), ...(lists?.vecHighlight ?? [])].map(
      (item) => [item.strID, item]
    )
  );
  return [...list.values()].flatMap((item) =>
    item.strID
      ? [
          {
            name: item.strID,
            unlockTime: item.bAchieved ? seconds(item.rtUnlocked) : null,
          },
        ]
      : []
  );
}

/** null = tipo que não é lido por arquivo. Lança erro quando o conteúdo não faz sentido. */
export function readFormat(
  type: Cracker,
  data: Buffer,
  fileName = ""
): FileAchievement[] | null {
  if (!data.length) return [];
  if (type === Cracker.smartSteamEmu && /\.bin$/i.test(fileName))
    return smartSteamEmu(data);
  const text = decodeText(data);
  switch (type) {
    case Cracker.goldberg:
    case Cracker.empress:
      return goldberg(JSON.parse(text));
    case Cracker.nemirtingasGalaxy:
      return nemirtingas(JSON.parse(text));
    case Cracker.Steam:
      return steamCache(JSON.parse(text));
    case Cracker.codex:
    case Cracker.rune:
    case Cracker.onlineFix:
    case Cracker.creamAPI:
    case Cracker.universeLan:
      return fromSections(text, plain);
    case Cracker.rld:
      return fromSections(text, hexadecimal);
    case Cracker.smartSteamEmu:
    case Cracker.rle:
      return fromSections(text, either);
    case Cracker.skidrow:
      return skidrow(text);
    case Cracker._3dm:
      return threeDm(text);
    case Cracker.userstats:
      return tenoke(text);
    case Cracker.razor1911:
      return razor(text);
    default:
      return null;
  }
}

function crc32(text: string) {
  let crc = ~0;
  for (const byte of Buffer.from(text, "utf8")) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++)
      crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
  }
  return (~crc >>> 0).toString(16).padStart(8, "0");
}

/** Troca os códigos pelos nomes da lista do jogo. Código que não bate com nenhum nome não vira conquista. */
export function namesFromCodes<T extends { name: string }>(
  list: T[],
  names: string[]
): T[] {
  if (!list.some((item) => item.name?.startsWith?.(CODE))) return list;
  const byCode = new Map(names.map((name) => [`${CODE}${crc32(name)}`, name]));
  return list.flatMap((item) => {
    if (!item.name.startsWith(CODE)) return [item];
    const name = byCode.get(item.name);
    return name ? [{ ...item, name }] : [];
  });
}
