import type { LibraryGame } from "@types";
import { l, locale } from "@shared/l";
import { resolveImageSource } from "../../helpers";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** "27 h", "35 min" ou vazio para quem nunca jogou. */
export function getPlaytimeText(milliseconds: number | null | undefined) {
  const value = milliseconds ?? 0;

  if (value < MINUTE) return "";
  if (value < HOUR) return `${Math.floor(value / MINUTE)} min`;

  return `${Math.floor(value / HOUR).toLocaleString(locale())} h`;
}

const startOfDay = (date: Date) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();

/** "hoje", "ontem", "há 3 dias"… no idioma escolhido. */
export function getDayText(value: Date | string | number) {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";

  const days = Math.max(
    0,
    Math.round((startOfDay(new Date()) - startOfDay(date)) / (24 * HOUR))
  );
  const format = new Intl.RelativeTimeFormat(locale(), { numeric: "auto" });

  if (days < 30) return format.format(-days, "day");
  if (days < 365) return format.format(-Math.floor(days / 30), "month");
  return format.format(-Math.floor(days / 365), "year");
}

export function getLastPlayedText(game: LibraryGame) {
  if (!game.lastTimePlayed) return l("Nunca jogado");

  return l("Última vez {{when}}", { when: getDayText(game.lastTimePlayed) });
}

/** Primeira imagem que existir, da mais larga para a mais estreita. */
export function getBackdropImage(game: LibraryGame) {
  return resolveImageSource(
    game.customHeroImageUrl ||
      game.libraryHeroImageUrl ||
      game.libraryImageUrl ||
      game.coverImageUrl
  );
}

export function getThumbnailImage(game: LibraryGame) {
  return resolveImageSource(
    game.customIconUrl ||
      game.libraryImageUrl ||
      game.coverImageUrl ||
      game.iconUrl
  );
}
