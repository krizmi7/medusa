import { getSteamAppDetails, logger } from "@main/services";

import type { ShopDetails, GameShop, ShopDetailsWithAssets } from "@types";

import { registerEvent } from "../register-event";
import {
  gamesShopAssetsSublevel,
  gamesShopCacheSublevel,
  gamesSublevel,
  levelKeys,
} from "@main/level";
import { fixArtOrientation, localizeArt } from "@main/services/art/game-art";
import { activeSources, coverDetails, customGameSteamAppId, store } from "@main/services/libre-runtime";
import { l, locale } from "@shared/l";

const escapeHtml = (text: string) =>
  text.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] ?? c);
const emptyRequirements = () => ({ minimum: "", recommended: "" });
/** A Steam devolve [] (e não um objeto) quando o jogo não informa requisitos. */
const requirementsOf = (value: unknown) =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as { minimum: string; recommended: string })
    : emptyRequirements();

/**
 * A Medusa: página de um jogo que não é um app da Steam — pacote/bundle (ex.: GTA: The Trilogy,
 * pacote 817628) ou jogo fora da Steam (ex.: GTA VI). Monta os detalhes a partir do localizador de
 * capas: texto da loja do pacote (ou da Wikipédia), lista dos jogos incluídos e, deles, capturas,
 * requisitos e gêneros.
 */
const getFallbackDetails = async (
  objectId: string,
  language: string
): Promise<ShopDetails | null> => {
  const catalogue = await store.catalogue(await activeSources()).catch(() => null);
  const title: string = catalogue?.item(objectId)?.title ?? "";
  if (!title && !/^\d+$/.test(objectId)) return null;
  const info = await coverDetails(objectId, title, language).catch(() => null);
  if (!info) return null;

  const apps: { id: string; name: string | null }[] = info.apps ?? [];
  const included = (
    await Promise.all(apps.slice(0, 3).map((app) => getSteamAppDetails(app.id, language)))
  ).filter((details): details is NonNullable<typeof details> => !!details);
  const first = included[0];

  const paragraphs: string[] = String(info.description ?? "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  const names = apps.map((app, i) => app.name ?? included[i]?.name).filter(Boolean) as string[];
  const html = [
    ...paragraphs.map((line) => `<p>${escapeHtml(line)}</p>`),
    names.length ? `<h2>${l("Inclui")}</h2><ul>${names.map((name) => `<li>${escapeHtml(name)}</li>`).join("")}</ul>` : "",
    info.source === "wikipedia" ? `<p><small>${l("Texto: Wikipédia (CC BY-SA 4.0).")}</small></p>` : "",
  ].join("");
  const release = info.releaseDate
    ? info.releaseDate
    : info.release
      ? new Date(info.release * 1000).toLocaleDateString(locale(), { day: "numeric", month: "short", year: "numeric" })
      : "";

  return {
    objectId,
    name: info.name ?? title,
    steam_appid: /^\d+$/.test(objectId) ? Number(objectId) : 0,
    detailed_description: html,
    about_the_game: html,
    short_description: paragraphs[0]?.slice(0, 300) ?? "",
    developers: info.developers?.length ? info.developers : first?.developers ?? [],
    publishers: info.publishers?.length ? info.publishers : first?.publishers ?? [],
    genres: first?.genres ?? [],
    movies: included.flatMap((details) => details.movies?.slice(0, 1) ?? []),
    supported_languages: first?.supported_languages ?? "",
    // IDs renumerados: capturas de jogos diferentes começam todas do 0.
    screenshots: included
      .flatMap((details) => details.screenshots?.slice(0, 4) ?? [])
      .map((shot, index) => ({ ...shot, id: index })),
    pc_requirements: requirementsOf(first?.pc_requirements),
    mac_requirements: emptyRequirements(),
    linux_requirements: emptyRequirements(),
    release_date: { coming_soon: false, date: release },
    content_descriptors: {
      ids: [...new Set(included.flatMap((details) => details.content_descriptors?.ids ?? []))],
    },
  };
};

const getLocalizedSteamAppDetails = async (
  objectId: string,
  language: string
): Promise<ShopDetails | null> => {
  const details = await getSteamAppDetails(objectId, language);
  if (details) return details;
  return getFallbackDetails(objectId, language).catch((error) => {
    logger.warn("Detalhes alternativos indisponíveis", objectId, error);
    return null;
  });
};

/**
 * A Medusa: jogo personalizado (adicionado pelo executável) com o mesmo nome de um jogo da Steam —
 * a página mostra os detalhes desse jogo (descrição, capturas, idiomas, requisitos) com as imagens do
 * próprio jogo personalizado. Antes ela ficava vazia, só com a capa e as conquistas.
 */
const getCustomGameDetails = async (
  objectId: string,
  language: string
): Promise<ShopDetailsWithAssets | null> => {
  const key = levelKeys.game("custom", objectId);
  const [game, storedAssets] = await Promise.all([
    gamesSublevel.get(key).catch(() => null),
    gamesShopAssetsSublevel.get(key).catch(() => null),
  ]);
  if (!game || game.isDeleted) return null;
  const appid = await customGameSteamAppId(game).catch(() => null);
  if (!appid) return null;

  const cacheKey = levelKeys.gameShopCacheItem("steam", appid, language);
  const cached = await gamesShopCacheSublevel.get(cacheKey).catch(() => null);
  const details = cached ?? (await getLocalizedSteamAppDetails(appid, language).catch(() => null));
  if (!details) return null;
  if (!cached) {
    gamesShopCacheSublevel.put(cacheKey, details).catch((err) => {
      logger.error("Could not cache game details", err);
    });
  }
  return {
    ...details,
    objectId,
    name: game.title,
    assets: storedAssets ? localizeArt(storedAssets) : null,
  };
};

const getGameShopDetails = async (
  _event: Electron.IpcMainInvokeEvent,
  objectId: string,
  shop: GameShop,
  language: string
): Promise<ShopDetailsWithAssets | null> => {
  if (shop === "custom") return getCustomGameDetails(objectId, language);

  if (shop === "steam") {
    const [cachedData, storedAssets, libraryGame] = await Promise.all([
      gamesShopCacheSublevel.get(
        levelKeys.gameShopCacheItem(shop, objectId, language)
      ),
      gamesShopAssetsSublevel.get(levelKeys.game(shop, objectId)),
      gamesSublevel.get(levelKeys.game(shop, objectId)).catch(() => null),
    ]);
    // Jogo da biblioteca: imagens do cache local de capas.
    const cachedAssets =
      storedAssets && libraryGame && !libraryGame.isDeleted
        ? localizeArt(storedAssets)
        : storedAssets && fixArtOrientation(storedAssets);

    const appDetails = getLocalizedSteamAppDetails(objectId, language).then(
      (result) => {
        if (result) {
          result.name = cachedAssets?.title ?? result.name;

          gamesShopCacheSublevel
            .put(levelKeys.gameShopCacheItem(shop, objectId, language), result)
            .catch((err) => {
              logger.error("Could not cache game details", err);
            });

          return {
            ...result,
            assets: cachedAssets ?? null,
          };
        }

        return null;
      }
    );

    if (cachedData) {
      return {
        ...cachedData,
        assets: cachedAssets ?? null,
      };
    }

    return appDetails;
  }

  throw new Error("Not implemented");
};

registerEvent("getGameShopDetails", getGameShopDetails);
