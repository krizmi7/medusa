import {
  DownloadSimpleIcon,
  FileIcon,
  GameControllerIcon,
  GearSixIcon,
  MagnifyingGlassIcon,
  PackageIcon,
  PlayIcon,
  PlusIcon,
  StopIcon,
} from "@phosphor-icons/react";
import medusaArt from "@renderer/assets/medusa-banner.svg?url";
import type { LibraryGame } from "@types";
import { l, ln } from "@shared/l";
import { AnimatePresence, motion } from "framer-motion";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  FocusItem,
  HorizontalFocusGroup,
  Input,
  matchesSearchQuery,
  useLibraryGameMenu,
  VerticalFocusGroup,
} from "../../components";
import {
  focusTextInput,
  getBigPictureGameDetailsPath,
  getDownloadStateText,
  getGameActionKind,
  getGameActionLabel,
  isDownloadPending,
} from "../../helpers";
import {
  useButtonHints,
  useGameAction,
  useGameCollections,
  useLibrary,
  useLiveDownloadProgress,
  useNavigationActions,
  useNavigationScreenActions,
  useRunningGames,
} from "../../hooks";
import { getBigPicturePath, isShellActive } from "../../layout";
import type { FocusOverrides } from "../../services";
import { useNavigationStore } from "../../stores";
import {
  getBackdropImage,
  getLastPlayedText,
  getPlaytimeText,
  getThumbnailImage,
} from "./game-text";
import {
  GAMES_ACTIONS_REGION_ID,
  GAMES_ADD_BUTTON_ID,
  GAMES_LIST_REGION_ID,
  GAMES_OPTIONS_BUTTON_ID,
  GAMES_PAGE_REGION_ID,
  GAMES_PLAY_BUTTON_ID,
  GAMES_SEARCH_INPUT_ID,
  getGameIdFromListItemId,
  getGamesListItemId,
} from "./navigation";
import { useAddGame } from "./use-add-game";
import { useSaveStatus } from "./use-save-status";
import "./games.scss";

const ACTION_ICONS = {
  close: <StopIcon weight="fill" />,
  play: <PlayIcon weight="fill" />,
  downloading: <DownloadSimpleIcon weight="bold" />,
  install: <PackageIcon weight="bold" />,
  locate: <FileIcon weight="bold" />,
  download: <DownloadSimpleIcon weight="bold" />,
};

/** Jogo escolhido por último, para voltar a ele ao sair e entrar na tela. */
let lastSelectedId: string | null = null;

function getRowNote(game: LibraryGame, isRunning: boolean) {
  if (isRunning) return l("Aberto");

  if (game.download && isDownloadPending(game.download)) {
    return getDownloadStateText(game.download);
  }

  if (getGameActionKind(game) === "install") return l("Pronto para instalar");

  return getPlaytimeText(game.playTimeInMilliseconds);
}

const getRecentTime = (game: LibraryGame) =>
  Math.max(
    new Date(game.lastTimePlayed ?? 0).getTime() || 0,
    new Date(game.addedToLibraryAt ?? 0).getTime() || 0
  );

/** Jogados ou adicionados há pouco primeiro: um jogo novo não some no fim da lista. */
const sortByRecent = (a: LibraryGame, b: LibraryGame) =>
  getRecentTime(b) - getRecentTime(a) || a.title.localeCompare(b.title);

export default function Games() {
  const navigate = useNavigate();
  const { setFocus } = useNavigationActions();
  const { library, updateLibrary } = useLibrary();
  const { loadCollections } = useGameCollections();
  const running = useRunningGames();
  const currentFocusId = useNavigationStore((state) => state.currentFocusId);
  const [selectedId, setSelectedId] = useState(lastSelectedId);
  const [isLoaded, setIsLoaded] = useState(false);
  const [isSearching, setIsSearching] = useState(false);
  const [search, setSearch] = useState("");
  const pendingFocusRef = useRef<string | null>(null);

  useEffect(() => {
    updateLibrary().finally(() => setIsLoaded(true));
  }, [updateLibrary]);

  const games = useMemo(
    () =>
      library
        .filter((game) => matchesSearchQuery(game, search))
        .sort(sortByRecent),
    [library, search]
  );
  const selected =
    games.find((game) => game.id === selectedId) ?? games[0] ?? null;
  const isRunning = !!selected && running.has(selected.id);
  const saveStatus = useSaveStatus(selected);

  // A lista manda no que aparece à direita: o item em foco é o jogo escolhido.
  const focusedGameId = getGameIdFromListItemId(currentFocusId);
  useEffect(() => {
    if (!focusedGameId) return;
    lastSelectedId = focusedGameId;
    setSelectedId(focusedGameId);
  }, [focusedGameId]);

  useEffect(() => {
    const pending = pendingFocusRef.current;
    if (pending && setFocus(getGamesListItemId(pending))) {
      pendingFocusRef.current = null;
    }
  }, [games, setFocus]);

  // Ao abrir a tela, o foco começa no último jogo escolhido (ou no primeiro da lista).
  const hasInitialFocusRef = useRef(false);
  const initialId = selected?.id;
  useEffect(() => {
    if (hasInitialFocusRef.current || !initialId) return;
    if (setFocus(getGamesListItemId(initialId))) {
      hasInitialFocusRef.current = true;
    }
  }, [initialId, setFocus]);
  useEffect(
    () => () => {
      hasInitialFocusRef.current = false;
    },
    []
  );

  const refresh = useCallback(async () => {
    await Promise.all([updateLibrary(), loadCollections()]);
    globalThis.window.dispatchEvent(new Event("library-update"));
  }, [loadCollections, updateLibrary]);

  const { elements, openDownload, openMenu } = useLibraryGameMenu({
    onLibraryChanged: refresh,
    fallbackFocusId: GAMES_ADD_BUTTON_ID,
  });
  const { runGameAction, locateExecutable } = useGameAction({
    onDownload: useCallback(
      (game: LibraryGame) => openDownload(game, getGamesListItemId(game.id)),
      [openDownload]
    ),
    onChanged: refresh,
  });
  const { addGame, isAdding } = useAddGame(async (gameId) => {
    setSearch("");
    setIsSearching(false);
    pendingFocusRef.current = gameId;
    await updateLibrary();
  });

  const playOrClose = useCallback(
    (game: LibraryGame) => void runGameAction(game, running.has(game.id)),
    [runGameAction, running]
  );

  const openOptions = useCallback(
    (game: LibraryGame, focusId: string) => {
      const rect = document.getElementById(focusId)?.getBoundingClientRect();

      openMenu(
        game,
        { x: (rect?.right ?? 0) + 16, y: rect?.top ?? 0 },
        focusId
      );
    },
    [openMenu]
  );

  const closeSearch = useCallback(() => {
    setSearch("");
    setIsSearching(false);
    if (selected) pendingFocusRef.current = selected.id;
  }, [selected]);

  const openSearch = useCallback(() => {
    if (!isShellActive()) return;

    setIsSearching(true);
    focusTextInput(GAMES_SEARCH_INPUT_ID);
  }, []);

  useNavigationScreenActions({
    press: {
      y: openSearch,
      x: () => {
        if (selected && isShellActive() && currentFocusId) {
          openOptions(selected, currentFocusId);
        }
      },
      ...(isSearching ? { b: closeSearch } : {}),
    },
  });

  const isOnGame = !!selected && currentFocusId !== GAMES_ADD_BUTTON_ID;
  const liveProgress = useLiveDownloadProgress(selected?.id);
  const actionKind = selected
    ? getGameActionKind(selected, isRunning)
    : "download";
  const primaryLabel = getGameActionLabel(
    actionKind,
    selected?.download,
    liveProgress
  );
  const canLocate = actionKind === "download" || actionKind === "install";
  useButtonHints([
    {
      button: "a",
      label:
        focusedGameId || currentFocusId === GAMES_PLAY_BUTTON_ID
          ? actionKind === "downloading"
            ? l("Ver o download")
            : primaryLabel
          : l("Selecionar"),
    },
    ...(isOnGame ? [{ button: "x" as const, label: l("Opções") }] : []),
    { button: "y", label: l("Buscar") },
    ...(isSearching
      ? [{ button: "b" as const, label: l("Fechar a busca") }]
      : []),
  ]);

  const backToList: FocusOverrides["left"] = selected
    ? { type: "item", itemId: getGamesListItemId(selected.id) }
    : { type: "block" };
  const backdrop = selected ? getBackdropImage(selected) : "";
  const isLibraryEmpty = isLoaded && library.length === 0;

  return (
    <HorizontalFocusGroup regionId={GAMES_PAGE_REGION_ID} asChild>
      <section className="games-page">
        <div className="games-page__backdrop" aria-hidden="true">
          <AnimatePresence initial={false}>
            {backdrop && (
              <motion.img
                key={backdrop}
                src={backdrop}
                alt=""
                draggable={false}
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.35 }}
              />
            )}
          </AnimatePresence>
        </div>

        <div className="games-page__list-column">
          <VerticalFocusGroup regionId={GAMES_LIST_REGION_ID} asChild>
            <div className="games-page__list">
              {isSearching && (
                <div
                  id={`${GAMES_SEARCH_INPUT_ID}-box`}
                  className="games-page__search"
                >
                  <Input
                    focusId={GAMES_SEARCH_INPUT_ID}
                    placeholder={l("Procurar na biblioteca")}
                    iconLeft={<MagnifyingGlassIcon size={24} />}
                    value={search}
                    spellCheck={false}
                    autoComplete="off"
                    onChange={(event) => setSearch(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") closeSearch();
                      if (event.key === "Enter" || event.key === "ArrowDown") {
                        event.preventDefault();
                        event.currentTarget.blur();
                        if (games[0]) setFocus(getGamesListItemId(games[0].id));
                      }
                    }}
                  />
                </div>
              )}

              {games.map((game) => {
                const focusId = getGamesListItemId(game.id);
                const thumbnail = getThumbnailImage(game);

                return (
                  <FocusItem
                    key={game.id}
                    id={focusId}
                    actions={{
                      primary: () => playOrClose(game),
                      press: { x: () => openOptions(game, focusId) },
                    }}
                    navigationOverrides={{
                      right: { type: "item", itemId: GAMES_PLAY_BUTTON_ID },
                    }}
                    asChild
                  >
                    <button
                      type="button"
                      className="games-row"
                      data-selected={game.id === selected?.id || undefined}
                      onClick={() => setFocus(focusId)}
                      onDoubleClick={() => playOrClose(game)}
                      onContextMenu={(event) => {
                        event.preventDefault();
                        setFocus(focusId);
                        openOptions(game, focusId);
                      }}
                    >
                      <span className="games-row__image">
                        {thumbnail ? (
                          <img src={thumbnail} alt="" loading="lazy" />
                        ) : (
                          <GameControllerIcon />
                        )}
                      </span>
                      <strong className="games-row__title">{game.title}</strong>
                      <span className="games-row__note">
                        {getRowNote(game, running.has(game.id))}
                      </span>
                    </button>
                  </FocusItem>
                );
              })}

              {search && games.length === 0 && (
                <p className="games-page__nothing">
                  {l("Nenhum jogo com esse nome.")}
                </p>
              )}

              {isLoaded && (
                <FocusItem
                  id={GAMES_ADD_BUTTON_ID}
                  navigationOverrides={{
                    right: { type: "item", itemId: GAMES_PLAY_BUTTON_ID },
                  }}
                  asChild
                >
                  <button
                    type="button"
                    className="games-row games-row--add"
                    disabled={isAdding}
                    onClick={() => void addGame()}
                  >
                    <span className="games-row__image">
                      <PlusIcon />
                    </span>
                    {l("Adicionar jogo")}
                  </button>
                </FocusItem>
              )}
            </div>
          </VerticalFocusGroup>
        </div>

        {isLibraryEmpty && (
          <div className="games-page__empty">
            <img src={medusaArt} alt="Medusa" />
            <h1>{l("Sua biblioteca está vazia")}</h1>
            <p>{l("Adicione um jogo pelo .exe ou escolha um no catálogo.")}</p>
            <VerticalFocusGroup regionId={GAMES_ACTIONS_REGION_ID} asChild>
              <div>
                <FocusItem id={GAMES_PLAY_BUTTON_ID} asChild>
                  <button
                    type="button"
                    className="games-action games-action--main"
                    onClick={() => navigate(getBigPicturePath("/catalogue"))}
                  >
                    {l("Abrir o catálogo")}
                  </button>
                </FocusItem>
              </div>
            </VerticalFocusGroup>
          </div>
        )}

        {selected && (
          <div className="games-page__details">
            <h1
              title={selected.title}
              data-long={selected.title.length > 24 || undefined}
            >
              {selected.title}
            </h1>

            <div className="games-page__facts">
              <span>
                {isRunning ? l("Aberto agora") : getLastPlayedText(selected)}
              </span>
              {!!selected.achievementCount && (
                <span>
                  {ln(
                    selected.achievementCount,
                    "{{done}} de {{count}} conquista",
                    "{{done}} de {{count}} conquistas",
                    { done: selected.unlockedAchievementCount ?? 0 }
                  )}
                </span>
              )}
              {saveStatus && (
                <span className="games-page__save">{saveStatus}</span>
              )}
            </div>

            <HorizontalFocusGroup regionId={GAMES_ACTIONS_REGION_ID} asChild>
              <div className="games-page__actions">
                <FocusItem
                  id={GAMES_PLAY_BUTTON_ID}
                  navigationOverrides={{ left: backToList }}
                  asChild
                >
                  <button
                    type="button"
                    className="games-action games-action--main"
                    onClick={() => playOrClose(selected)}
                  >
                    {ACTION_ICONS[actionKind]}
                    {primaryLabel}
                  </button>
                </FocusItem>

                {canLocate && (
                  <FocusItem id="games-locate-button" asChild>
                    <button
                      type="button"
                      className="games-action"
                      onClick={() => void locateExecutable(selected)}
                    >
                      <FileIcon />
                      {l("Escolher o .exe")}
                    </button>
                  </FocusItem>
                )}

                <FocusItem id="games-details-button" asChild>
                  <button
                    type="button"
                    className="games-action"
                    onClick={() =>
                      navigate(getBigPictureGameDetailsPath(selected))
                    }
                  >
                    {l("Página do jogo")}
                  </button>
                </FocusItem>

                <FocusItem
                  id={GAMES_OPTIONS_BUTTON_ID}
                  navigationOverrides={{ right: { type: "block" } }}
                  asChild
                >
                  <button
                    type="button"
                    className="games-action"
                    onClick={() =>
                      openOptions(selected, GAMES_OPTIONS_BUTTON_ID)
                    }
                  >
                    <GearSixIcon />
                    {l("Opções")}
                  </button>
                </FocusItem>
              </div>
            </HorizontalFocusGroup>
          </div>
        )}

        {elements}
      </section>
    </HorizontalFocusGroup>
  );
}
