import path from "node:path";
import fs from "node:fs";

import type { Game, LibraryGame } from "@types";
import { registerEvent } from "../register-event";
import {
  downloadsSublevel,
  gameAchievementsSublevel,
  gamesShopAssetsSublevel,
  gamesSublevel,
} from "@main/level";
import { app } from "electron";
import {
  cachedArtUrl,
  localizeArt,
  prefetchArt,
} from "@main/services/art/game-art";
import { dropIconCovers } from "@main/services/art/cover-rules";
import { squareIcon } from "@main/services/libre-runtime";
import { syncInstalled } from "@main/services/game-versions";
import { isLiteMode } from "@main/services/lite-mode";
import type { LiteGame } from "@types";

/**
 * Ícones dos jogos da biblioteca como a interface completa os mostra: o Modo Lite usa os mesmos
 * (só os que já estão no cache de imagens) sem carregar os metadados da loja nem baixar nada.
 */
const liteIconsFile = () =>
  path.join(app.getPath("userData"), "libre", "lite-icons.json");
function rememberLiteIcons(
  games: { shop: string; objectId: string; iconUrl?: string | null }[]
) {
  const map: Record<string, string> = {};
  // Chave = shop:objectId (o "id" do item da biblioteca pode vir sobrescrito pelos dados da loja).
  for (const game of games)
    if (game.iconUrl) map[`${game.shop}:${game.objectId}`] = game.iconUrl;
  fs.promises
    .mkdir(path.dirname(liteIconsFile()), { recursive: true })
    .then(() => fs.promises.writeFile(liteIconsFile(), JSON.stringify(map)))
    .catch(() => null);
}

/**
 * Capa vertical nítida: a "library_600x900.jpg" da Steam tem só 300x450. Se a versão _2x (600x900)
 * já está no cache de capas, usa ela; senão agenda o download e mostra a atual até lá (se o _2x não
 * existir para o jogo, o download falha em silêncio e a capa atual continua).
 */
function sharperCover(url: string | null | undefined) {
  if (!url || !/library_600x900\.jpg/i.test(url)) return url;
  const sharp = url.replace(/library_600x900\.jpg/i, "library_600x900_2x.jpg");
  if (cachedArtUrl(sharp)) return sharp;
  prefetchArt(sharp);
  return url;
}

const HORIZONTAL_ART = /capsule_|header|library_hero|page_bg/i;
function libraryIcon(game: Game, assetIcon: string | null): string | null {
  // Ícone escolhido pelo usuário num jogo personalizado vem primeiro.
  if (game.shop === "custom" && game.iconUrl?.startsWith("local:"))
    return game.iconUrl;
  const appId = game.shop === "steam" ? game.objectId : game.libreSteamAppId;
  const steam = squareIcon(appId);
  if (steam) return steam;
  for (const url of [assetIcon, game.iconUrl]) {
    if (url && !HORIZONTAL_ART.test(url)) return url;
  }
  return null;
}

const getLibrary = async (): Promise<LibraryGame[]> => {
  const games = await collectLibrary();
  if (!isLiteMode()) rememberLiteIcons(games);
  return games;
};

const collectLibrary = async (): Promise<LibraryGame[]> => {
  return gamesSublevel
    .iterator()
    .all()
    .then((results) => {
      return Promise.all(
        results
          .filter(([_key, game]) => game.isDeleted === false)
          .map(async ([key, stored]) => {
            const game = await syncInstalled(stored);
            const download = await downloadsSublevel.get(key);
            const storedAssets = await gamesShopAssetsSublevel.get(key);
            const gameAssets = storedAssets
              ? dropIconCovers(storedAssets, game.iconUrl)
              : storedAssets;
            const achievements = await gameAchievementsSublevel
              .get(key)
              .catch(() => null);

            const validAchievementNames = new Set(
              achievements?.achievements?.map((a) =>
                (a.name ?? "").toUpperCase()
              ) || []
            );

            const unlockedAchievementNames = new Set(
              achievements?.unlockedAchievements
                ?.filter(
                  (unlocked) =>
                    validAchievementNames.has(
                      (unlocked.name ?? "").toUpperCase()
                    ) && unlocked.unlockTime > 0
                )
                .map((unlocked) => (unlocked.name ?? "").toUpperCase()) ?? []
            );

            const unlockedAchievementCount =
              unlockedAchievementNames.size ||
              game.unlockedAchievementCount ||
              0;

            const achievementsPointsTotal =
              achievements?.achievements?.reduce(
                (sum, a) => sum + (a.points ?? 0),
                0
              ) ?? 0;

            const achievementsPointsEarnedSum =
              achievements?.achievements?.reduce(
                (sum, a) =>
                  sum +
                  (unlockedAchievementNames.has((a.name ?? "").toUpperCase())
                    ? (a.points ?? 0)
                    : 0),
                0
              ) ?? 0;

            // Verify installer still exists, clear if deleted externally
            let installerSizeInBytes = game.installerSizeInBytes;
            if (installerSizeInBytes && download?.folderName) {
              const installerPath = path.join(
                download.downloadPath,
                download.folderName
              );

              if (!fs.existsSync(installerPath)) {
                installerSizeInBytes = null;
                gamesSublevel.put(key, { ...game, installerSizeInBytes: null });
              }
            }

            // Verify installed folder still exists, clear if deleted externally
            let installedSizeInBytes = game.installedSizeInBytes;
            if (installedSizeInBytes && game.executablePath) {
              const executableDir = path.dirname(game.executablePath);

              if (!fs.existsSync(executableDir)) {
                installedSizeInBytes = null;
                gamesSublevel.put(key, {
                  ...game,
                  installerSizeInBytes,
                  installedSizeInBytes: null,
                });
              }
            }

            // Imagens dos jogos da biblioteca vêm do cache local de capas (funcionam offline).
            return localizeArt({
              ...game,
              installerSizeInBytes,
              installedSizeInBytes,
              download: download ?? null,
              unlockedAchievementCount,
              achievementCount: game.achievementCount ?? 0,
              achievementsPointsEarnedSum,
              achievementsPointsTotal,
              // Spread gameAssets last to ensure all image URLs are properly set
              ...gameAssets,
              // Os dados da loja trazem um "id" próprio (só o número da Steam): sem isto, o jogo não
              // batia com o download, o progresso ao vivo nem a lista de jogos abertos.
              id: key,
              shop: game.shop,
              objectId: game.objectId,
              coverImageUrl:
                sharperCover(gameAssets?.coverImageUrl ?? null) ?? null,
              // Preserve custom image URLs from game if they exist
              customIconUrl: game.customIconUrl,
              customLogoImageUrl: game.customLogoImageUrl,
              customHeroImageUrl: game.customHeroImageUrl,
              customCoverImageUrl: game.customCoverImageUrl,
              // Miniatura da barra lateral: ícone quadrado da Steam (o antigo era uma cápsula
              // horizontal esticada num quadrado). Sem ícone conhecido, a interface gera um.
              iconUrl: libraryIcon(game, gameAssets?.iconUrl ?? null),
            });
          })
      );
    });
};

registerEvent("getLibrary", getLibrary);

/**
 * Modo Lite: a biblioteca com só o que a janela compacta mostra (sem conquistas, tamanhos, imagens
 * grandes nem metadados da loja). Jogados recentemente primeiro, depois favoritos e ordem alfabética.
 */
const getLiteLibrary = async (): Promise<LiteGame[]> => {
  const icons: Record<string, string> = await fs.promises
    .readFile(liteIconsFile(), "utf8")
    .then((text) => JSON.parse(text))
    .catch(() => ({}));
  const downloads = new Map(await downloadsSublevel.iterator().all());
  const games = (await gamesSublevel.iterator().all())
    .filter(([, game]) => !game.isDeleted)
    .map(([id, game]): LiteGame => {
      const download = downloads.get(id);
      const custom = game.customIconUrl?.startsWith("local:")
        ? game.customIconUrl
        : null;
      const own =
        game.shop === "custom" && game.iconUrl?.startsWith("local:")
          ? game.iconUrl
          : null;
      return {
        id,
        shop: game.shop,
        objectId: game.objectId,
        title: game.title,
        // Ícone remoto só se já estiver no cache de imagens (o Modo Lite não baixa nada).
        iconUrl: custom ?? own ?? cachedArtUrl(icons[id]) ?? null,
        executablePath: game.executablePath ?? null,
        launchOptions: game.launchOptions ?? null,
        playTimeInMilliseconds: game.playTimeInMilliseconds ?? 0,
        lastTimePlayed: game.lastTimePlayed
          ? new Date(game.lastTimePlayed).toISOString()
          : null,
        favorite: game.favorite === true,
        download:
          download && download.status !== "removed"
            ? {
                status: download.status,
                progress: download.progress,
                queued: download.queued,
                extracting: download.extracting,
                fileSize: download.fileSize,
              }
            : null,
      };
    });
  return games.sort(
    (a, b) =>
      (Date.parse(b.lastTimePlayed ?? "") || 0) -
        (Date.parse(a.lastTimePlayed ?? "") || 0) ||
      Number(b.favorite) - Number(a.favorite) ||
      a.title.localeCompare(b.title)
  );
};

registerEvent("getLiteLibrary", getLiteLibrary);
