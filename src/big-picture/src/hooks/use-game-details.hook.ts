import { l } from "@shared/l";
import { useCallback, useEffect, useState } from "react";
import { IS_DESKTOP } from "../constants";
import type {
  GameShop,
  GameStats,
  HowLongToBeatCategory,
  LibraryGame,
  ShopAssets,
  ProtonDBData,
  ShopDetailsWithAssets,
  UserAchievement,
} from "@types";
import {
  buildFavoriteToastOptions,
  buildGameToastVisualOptions,
  getSteamLanguage,
} from "../helpers";
import { useBigPictureToast } from "./use-big-picture-toast.hook";

const NO_REQUIREMENTS = { minimum: "", recommended: "" };

/** Página de um jogo sem ficha da Steam (adicionado pelo .exe, fora da loja ou sem internet). */
function buildLocalDetails(
  objectId: string,
  shop: GameShop,
  game: LibraryGame | null,
  assets: ShopAssets | null
): ShopDetailsWithAssets {
  const title = assets?.title ?? game?.title ?? "";

  return {
    objectId,
    name: title,
    steam_appid: 0,
    detailed_description: "",
    about_the_game: "",
    short_description: "",
    developers: [],
    publishers: [],
    genres: [],
    supported_languages: "",
    pc_requirements: NO_REQUIREMENTS,
    mac_requirements: NO_REQUIREMENTS,
    linux_requirements: NO_REQUIREMENTS,
    release_date: { coming_soon: false, date: "" },
    content_descriptors: { ids: [] },
    assets: assets ?? {
      objectId,
      shop,
      title,
      iconUrl: game?.iconUrl ?? null,
      libraryHeroImageUrl: game?.libraryHeroImageUrl ?? null,
      libraryImageUrl: game?.libraryImageUrl ?? null,
      logoImageUrl: game?.logoImageUrl ?? null,
      logoPosition: null,
      coverImageUrl: game?.coverImageUrl ?? null,
      downloadSources: [],
    },
  };
}

export function useGameDetails(objectId: string, shop: GameShop) {
  const { showSuccessToast, showErrorToast } = useBigPictureToast();
  const [shopDetails, setShopDetails] = useState<ShopDetailsWithAssets | null>(
    null
  );
  const [stats, setStats] = useState<GameStats | null>(null);
  const [game, setGame] = useState<LibraryGame | null>(null);
  const [isGameRunning, setIsGameRunning] = useState(false);
  const [howLongToBeat, setHowLongToBeat] = useState<
    HowLongToBeatCategory[] | null
  >(null);
  const [protonDBData, setProtonDBData] = useState<ProtonDBData | null>(null);
  const [achievements, setAchievements] = useState<UserAchievement[]>([]);
  const [isLoading, setIsLoading] = useState(true);

  const updateGame = useCallback(async () => {
    if (!IS_DESKTOP) return;
    const result = await globalThis.window.electron.getGameByObjectId(
      shop,
      objectId
    );
    setGame(result);
  }, [objectId, shop]);

  const fetchGameDetails = useCallback(async () => {
    if (!IS_DESKTOP) return;

    setIsLoading(true);

    const [userPreferences, statsResult, assets, libraryGame] =
      await Promise.all([
        globalThis.window.electron
          .getUserPreferences()
          .catch(() => ({ language: "en" })),
        shop === "custom"
          ? Promise.resolve(null)
          : globalThis.window.electron
              .getGameStats(objectId, shop)
              .catch(() => null),
        globalThis.window.electron
          .getGameAssets(objectId, shop)
          .catch(() => null),
        globalThis.window.electron
          .getGameByObjectId(shop, objectId)
          .catch(() => null),
      ]);

    // Jogo personalizado: detalhes do jogo da Steam com o mesmo nome (ou null), como no modo normal.
    const shopDetailsResult = await globalThis.window.electron
      .getGameShopDetails(
        objectId,
        shop,
        getSteamLanguage(userPreferences?.language ?? "en")
      )
      .catch(() => null);

    const localDetails = buildLocalDetails(objectId, shop, libraryGame, assets);

    // Fichas incompletas ganham os campos vazios, para nenhuma parte da página quebrar.
    setShopDetails(
      shopDetailsResult
        ? {
            ...localDetails,
            ...shopDetailsResult,
            assets: assets ?? shopDetailsResult.assets ?? localDetails.assets,
          }
        : localDetails
    );
    setStats(statsResult);
    setIsLoading(false);
  }, [objectId, shop]);

  useEffect(() => {
    fetchGameDetails();
    updateGame();

    if (IS_DESKTOP && shop !== "custom") {
      globalThis.window.electron.hydraApi
        .get<HowLongToBeatCategory[] | null>(
          `/games/${shop}/${objectId}/how-long-to-beat`,
          { needsAuth: false }
        )
        .then(setHowLongToBeat)
        .catch(() => setHowLongToBeat(null));

      globalThis.window.electron.hydraApi
        .get<ProtonDBData | null>(`/games/${shop}/${objectId}/protondb`, {
          needsAuth: false,
        })
        .then(setProtonDBData)
        .catch(() => setProtonDBData(null));
    } else {
      setHowLongToBeat(null);
      setProtonDBData(null);
    }

    // Conquistas também dos jogos personalizados (AppID da Steam ligado ao jogo ou da instalação).
    if (IS_DESKTOP) {
      globalThis.window.electron
        .getUnlockedAchievements(objectId, shop)
        .then((result) => {
          if (result) {
            setAchievements(result);
          }
        })
        .catch(() => setAchievements([]));
    } else {
      setAchievements([]);
    }
  }, [fetchGameDetails, updateGame, objectId, shop]);

  // O botão principal acompanha o download e as mudanças feitas em outras telas.
  useEffect(() => {
    if (!IS_DESKTOP) return;

    const refresh = () => void updateGame();
    const unsubscribe = globalThis.window.electron.onDownloadsUpdated(refresh);
    globalThis.window.addEventListener("library-update", refresh);

    return () => {
      unsubscribe();
      globalThis.window.removeEventListener("library-update", refresh);
    };
  }, [updateGame]);

  useEffect(() => {
    if (!IS_DESKTOP || !game?.id) return;

    const gameId = game.id;
    const unsubscribe = globalThis.window.electron.onGamesRunning(
      (gamesRunning) => {
        setIsGameRunning(gamesRunning.some((g) => g.id == gameId));
      }
    );

    return () => {
      unsubscribe();
    };
  }, [game?.id]);

  const toggleFavorite = useCallback(async () => {
    if (!game) return;

    const toastSource = {
      title: shopDetails?.assets?.title ?? game.title,
      iconUrl: shopDetails?.assets?.iconUrl ?? game.iconUrl ?? null,
      coverImageUrl:
        shopDetails?.assets?.coverImageUrl ?? game.coverImageUrl ?? null,
      libraryImageUrl:
        shopDetails?.assets?.libraryImageUrl ?? game.libraryImageUrl ?? null,
      libraryHeroImageUrl:
        shopDetails?.assets?.libraryHeroImageUrl ??
        game.libraryHeroImageUrl ??
        null,
    };

    try {
      if (game.favorite) {
        await globalThis.window.electron.removeGameFromFavorites(
          shop,
          objectId
        );
      } else {
        await globalThis.window.electron.addGameToFavorites(shop, objectId);
      }

      await updateGame();
      globalThis.window.dispatchEvent(new Event("library-update"));
      const { title, ...toastOptions } = await buildFavoriteToastOptions(
        toastSource,
        game.favorite ? "removed" : "added"
      );
      showSuccessToast(title, toastOptions);
    } catch {
      const toastOptions = await buildGameToastVisualOptions(toastSource);
      showErrorToast(l("Não foi possível mudar os favoritos"), {
        ...toastOptions,
        message: l("{{title}} não pôde ser atualizado agora.", {
          title: toastSource.title,
        }),
      });
    }
  }, [
    game,
    objectId,
    shop,
    shopDetails?.assets,
    showErrorToast,
    showSuccessToast,
    updateGame,
  ]);

  return {
    shopDetails,
    stats,
    game,
    isGameRunning,
    isLoading,
    howLongToBeat,
    protonDBData,
    achievements,
    toggleFavorite,
    updateGame,
  };
}
