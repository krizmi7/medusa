import { l, locale } from "@shared/l";

// ---------------------------------------------------------------------------------------------
// Leitura dos títulos das fontes (JSON): versão, edição e extras
// ---------------------------------------------------------------------------------------------

const VERSION =
  /\b(?:builds?\s*\d[\d.]*[a-z]?(?:\s*\/\s*\d[\d.]*)*|v\s?\d+(?:[._]\d+)+[a-z]?|v\d{2,}|(?:version|versão|ver\.)\s*\d+(?:[._]\d+)*|update\s*\d+(?:[._]\d+)*)\b/i;
const EDITION =
  /\b(?:(?:digital\s+)?(?:ultimate|deluxe|complete|definitive|gold|premium|anniversary|enhanced|collector'?s|special|standard|legendary|royal|game of the year|goty)(?:\s+edition)?|director'?s\s+cut|remastered)\b/i;

const escapeRegex = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const formatVersion = (token: string) => {
  const clean = token.replace(/\s+/g, " ").trim();
  if (/^build/i.test(clean)) return "Build " + clean.replace(/^builds?\s*/i, "").replace(/\s*\/\s*/g, "/");
  if (/^update/i.test(clean)) return "Update " + clean.replace(/^update\s*/i, "");
  if (/^(version|versão|ver\.)/i.test(clean)) return "v" + clean.replace(/^(version|versão|ver\.)\s*/i, "");
  return "v" + clean.replace(/^v\s?/i, "");
};

const titleCase = (text: string) =>
  text
    .toLowerCase()
    .replace(/(^|\s)(\S)/g, (_, space: string, letter: string) => space + letter.toUpperCase())
    .replace(/\bGoty\b/, "GOTY");

/** Tira parênteses sobrando ou que embrulham o texto todo ("(extras)" → "extras"). */
function balance(text: string) {
  let out = text;
  if (/^\([^()]*\)$/.test(out)) out = out.slice(1, -1);
  let depth = 0;
  out = [...out]
    .filter((char) => {
      if (char === "(") depth++;
      if (char === ")") {
        if (depth === 0) return false;
        depth--;
      }
      return true;
    })
    .join("");
  while (depth-- > 0) out = out.replace(/\((?!.*\()/, "");
  return out.replace(/\s+/g, " ").trim();
}

export function readRepackTitle(title: string, gameTitle: string) {
  let rest = ` ${title} `;
  if (gameTitle.trim()) {
    const words = gameTitle
      .trim()
      .split(/[^\p{L}\p{N}]+/u)
      .filter(Boolean)
      .map(escapeRegex);
    // O nome do jogo sai junto com a pontuação colada nele ("Plus!", "2:").
    if (words.length) rest = rest.replace(new RegExp(words.join("[^\\p{L}\\p{N}]*") + "[^\\p{L}\\p{N}\\s(]*", "iu"), " ");
  }
  const versionMatch = rest.match(VERSION);
  if (versionMatch) rest = rest.replace(versionMatch[0], " ");
  const editionMatch = rest.match(EDITION);
  if (editionMatch) rest = rest.replace(editionMatch[0], " ");

  const cleaned = rest
    .replace(/\[[^\]]*\]/g, " ") // [FitGirl Repack], [DODI] — a fonte já aparece na janela
    .replace(/\bfree\s+download\b/gi, " ")
    .replace(/\(\s*[+&,]\s*/g, "(")
    .replace(/\(\s*\)/g, " ")
    .replace(/\s*[–—:|,]\s*/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[^\p{L}\p{N}(]+|[^\p{L}\p{N})]+$/gu, "")
    .replace(/^\)+|\(+$/g, "")
    .trim();
  const detail = balance(cleaned);

  const version = versionMatch ? formatVersion(versionMatch[0]) : null;
  const edition = editionMatch ? titleCase(editionMatch[0].trim()) : null;
  if (version) return { headline: version, edition, detail };
  if (edition) return { headline: edition, edition: null, detail };
  // Título é só o nome do jogo: não há o que destacar além de ser a versão padrão da fonte.
  return { headline: detail || l("Versão padrão"), edition: null, detail: "" };
}

export function readSize(fileSize: string | null) {
  const match = fileSize?.replace(",", ".").match(/(\d+(?:\.\d+)?)\s*(TB|GB|MB|KB)/i);
  if (!match) return { bytes: null, size: null };
  const number = Number.parseFloat(match[1]);
  const unit = match[2].toUpperCase();
  const scale = { KB: 1e3, MB: 1e6, GB: 1e9, TB: 1e12 }[unit] ?? 1;
  const value = number.toLocaleString(locale(), { maximumFractionDigits: number >= 100 ? 0 : 1 });
  return { bytes: number * scale, size: { value, unit } };
}

export const shortDate = (time: number | null) => {
  if (!time) return null;
  return new Date(time)
    .toLocaleDateString(locale(), { day: "numeric", month: "short", year: "numeric" })
    .replace(/\./g, "")
    .replace(/ de /g, " ");
};
