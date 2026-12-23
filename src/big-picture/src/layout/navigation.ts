import { msg } from "@shared/l";
import { IS_DESKTOP } from "../constants";
import { GAME_ACHIEVEMENTS_LIST_REGION_ID } from "../components/pages/game-achievements/navigation";
import { GAMES_LIST_REGION_ID } from "../pages/games/navigation";
import { DOWNLOADS_PAGE_REGION_ID } from "../components/pages/downloads/navigation";
import { GAME_PAGE_REGION_ID } from "../components/pages/game/navigation";
import { CATALOGUE_GRID_REGION_ID } from "../pages/catalogue/navigation";
import { HOME_PAGE_REGION_ID } from "../pages/home/navigation";
import { SETTINGS_PAGE_REGION_ID } from "../pages/settings/navigation";
import { LIBRARY_PAGE_REGION_ID } from "../components/pages/library/navigation";
import { ACHIEVEMENTS_STATS_LIST_REGION_ID } from "../pages/achievements-stats/navigation";

export const BIG_PICTURE_APP_LAYER_ID = "big-picture-app-layer";
export const BIG_PICTURE_SHELL_REGION_ID = "big-picture-shell";
export const BIG_PICTURE_CONTENT_REGION_ID = "big-picture-content";
export const BIG_PICTURE_HEADER_REGION_ID = "header";

/** Abas do topo, na ordem em que LB e RB passam por elas. */
export const BIG_PICTURE_TABS = [
  { key: "games", path: "/", label: msg("Jogos") },
  {
    key: "achievements",
    path: "/achievements-stats",
    label: msg("Conquistas"),
  },
  { key: "downloads", path: "/downloads", label: msg("Downloads") },
  { key: "catalogue", path: "/catalogue", label: msg("Catálogo") },
] as const;

export type BigPictureTabKey = (typeof BIG_PICTURE_TABS)[number]["key"];

export const getBigPictureTabFocusId = (key: BigPictureTabKey) =>
  `big-picture-tab-${key}`;

export const getBigPicturePath = (path: string) =>
  `${IS_DESKTOP ? "/big-picture" : ""}${path === "/" ? "" : path}` || "/";

export interface BigPictureGameRouteMatch {
  shop: string;
  objectId: string;
}

export function normalizeBigPicturePathname(pathname: string) {
  let end = pathname.length;
  while (end > 0 && pathname[end - 1] === "/") end--;
  const withoutTrailingSlash = end === 0 ? "/" : pathname.slice(0, end);

  if (withoutTrailingSlash === "/big-picture") return "/";

  if (withoutTrailingSlash.startsWith("/big-picture/")) {
    return withoutTrailingSlash.slice("/big-picture".length) || "/";
  }

  return withoutTrailingSlash;
}

export function getBigPictureGameRouteMatch(
  pathname: string
): BigPictureGameRouteMatch | null {
  const normalizedPathname = normalizeBigPicturePathname(pathname);
  const match = normalizedPathname.match(/^\/game\/([^/]+)\/([^/]+)$/);

  if (!match) return null;

  return {
    shop: decodeURIComponent(match[1]),
    objectId: decodeURIComponent(match[2]),
  };
}

/** Aba da tela atual, ou null nas telas que não têm aba (Ajustes, Biblioteca…). */
export function getBigPictureTabFromPathname(
  pathname: string
): BigPictureTabKey | null {
  const current = normalizeBigPicturePathname(pathname);

  if (/^\/game\/[^/]+\/[^/]+\/achievements$/.test(current)) {
    return "achievements";
  }

  if (current.startsWith("/game/")) return "games";

  return BIG_PICTURE_TABS.find((tab) => tab.path === current)?.key ?? null;
}

export function getBigPictureContentEntryRegionIdFromPathname(
  pathname: string
) {
  const normalizedPathname = normalizeBigPicturePathname(pathname);

  if (normalizedPathname === "/") {
    return GAMES_LIST_REGION_ID;
  }

  if (normalizedPathname.startsWith("/discover")) {
    return HOME_PAGE_REGION_ID;
  }

  if (normalizedPathname.startsWith("/catalogue")) {
    return CATALOGUE_GRID_REGION_ID;
  }

  if (normalizedPathname.startsWith("/achievements-stats")) {
    return ACHIEVEMENTS_STATS_LIST_REGION_ID;
  }

  if (normalizedPathname.startsWith("/library")) {
    return LIBRARY_PAGE_REGION_ID;
  }

  if (normalizedPathname.startsWith("/downloads")) {
    return DOWNLOADS_PAGE_REGION_ID;
  }

  if (normalizedPathname.startsWith("/settings")) {
    return SETTINGS_PAGE_REGION_ID;
  }

  if (getBigPictureGameRouteMatch(normalizedPathname)) {
    return GAME_PAGE_REGION_ID;
  }

  if (normalizedPathname.startsWith("/game/")) {
    return GAME_ACHIEVEMENTS_LIST_REGION_ID;
  }

  return null;
}
