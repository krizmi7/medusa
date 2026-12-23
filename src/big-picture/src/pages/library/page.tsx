import { l } from "@shared/l";
import { AnimatePresence, motion } from "framer-motion";
import {
  useCallback,
  useDeferredValue,
  useEffect,
  useRef,
  useState,
} from "react";
import { useSearchParams } from "react-router-dom";
import { IS_DESKTOP } from "../../constants";
import { focusTextInput } from "../../helpers";
import {
  useButtonHints,
  useGameCollections,
  useLibrary,
  useNavigationScreenActions,
} from "../../hooks";
import { isShellActive } from "../../layout";
import {
  isBuiltinLibraryTab,
  type LibraryViewMode,
  LibraryFocusGrid,
  LibraryFilters,
  LibraryFocusList,
  LibraryHero,
  VerticalFocusGroup,
  LIBRARY_SECONDARY_FILTER_STORAGE_KEY,
  LIBRARY_SORT_BY_STORAGE_KEY,
  LIBRARY_VIEW_MODE_STORAGE_KEY,
  type LibrarySecondaryFilter,
  isLibraryViewMode,
  type LibraryFilterTab,
  type LibrarySortOption,
  isLibrarySecondaryFilter,
  isLibrarySortOption,
  useLibraryGameMenu,
  useLibraryPageData,
} from "../../components";
import {
  LIBRARY_FILTERS_SEARCH_INPUT_ID,
  LIBRARY_PAGE_REGION_ID,
} from "../../components/pages/library/navigation";

import "./page.scss";

function getInitialLibraryViewMode(): LibraryViewMode {
  return getInitialLibraryStoredValue(
    LIBRARY_VIEW_MODE_STORAGE_KEY,
    isLibraryViewMode,
    "grid"
  );
}

function getInitialLibrarySortOption(): LibrarySortOption {
  return getInitialLibraryStoredValue(
    LIBRARY_SORT_BY_STORAGE_KEY,
    isLibrarySortOption,
    "last_played"
  );
}

function getInitialLibrarySecondaryFilter(): LibrarySecondaryFilter {
  return getInitialLibraryStoredValue(
    LIBRARY_SECONDARY_FILTER_STORAGE_KEY,
    isLibrarySecondaryFilter,
    "all_games"
  );
}

function getInitialLibraryStoredValue<TValue extends string>(
  storageKey: string,
  validator: (value: string | null | undefined) => value is TValue,
  fallbackValue: TValue
) {
  if (globalThis.window === undefined) {
    return fallbackValue;
  }

  try {
    const storedValue = globalThis.window.localStorage.getItem(storageKey);

    return validator(storedValue) ? storedValue : fallbackValue;
  } catch {
    return fallbackValue;
  }
}

export default function LibraryPage() {
  const hasMountedContentRef = useRef(false);
  const { library, updateLibrary } = useLibrary();
  const { collections, loadCollections } = useGameCollections();
  const [searchParams] = useSearchParams();
  const [selectedFilterTab, setSelectedFilterTab] = useState<LibraryFilterTab>(
    () => (searchParams.get("tab") as LibraryFilterTab) || "all"
  );
  const [viewMode, setViewMode] = useState<LibraryViewMode>(
    getInitialLibraryViewMode
  );
  const [sortBy, setSortBy] = useState<LibrarySortOption>(
    getInitialLibrarySortOption
  );
  const [filterBy, setFilterBy] = useState<LibrarySecondaryFilter>(
    getInitialLibrarySecondaryFilter
  );
  const [search, setSearch] = useState("");
  const {
    filteredLibrary,
    filterCounts,
    firstGridItemId,
    firstListItemId,
    lastPlayedGames,
  } = useLibraryPageData(library, selectedFilterTab, search, sortBy, filterBy);

  /** Must change when sorting, secondary filter or search updates so grid/list fades. */
  const deferredSearchTransition = useDeferredValue(search);

  const firstContentItemId =
    viewMode === "list" ? firstListItemId : firstGridItemId;
  const contentTransitionKey = `${selectedFilterTab}:${viewMode}:${sortBy}:${filterBy}:${deferredSearchTransition}`;
  const previousContentTransitionKeyRef = useRef(contentTransitionKey);
  const shouldAnimateContentChange =
    hasMountedContentRef.current &&
    previousContentTransitionKeyRef.current !== contentTransitionKey;

  const refreshLibraryData = useCallback(async () => {
    await Promise.all([updateLibrary(), loadCollections()]);
    globalThis.window.dispatchEvent(new Event("library-update"));
  }, [loadCollections, updateLibrary]);

  const {
    elements: gameMenuElements,
    favoriteLoadingGameId,
    menuGameId,
    openDownload,
    openMenu,
    toggleFavorite,
  } = useLibraryGameMenu({
    onLibraryChanged: refreshLibraryData,
    fallbackFocusId: LIBRARY_FILTERS_SEARCH_INPUT_ID,
  });

  useNavigationScreenActions({
    press: {
      y: () => {
        if (isShellActive()) focusTextInput(LIBRARY_FILTERS_SEARCH_INPUT_ID);
      },
    },
  });
  useButtonHints([
    { button: "a", label: l("Selecionar") },
    { button: "x", label: l("Opções") },
    { button: "y", label: l("Buscar") },
    { button: "b", label: l("Voltar") },
  ]);

  useEffect(() => {
    updateLibrary();

    if (!IS_DESKTOP) return;

    const unsubscribe = globalThis.window.electron.onLibraryBatchComplete(
      () => {
        updateLibrary();
      }
    );

    return () => {
      unsubscribe();
    };
  }, [updateLibrary]);

  useEffect(() => {
    try {
      globalThis.window.localStorage.setItem(
        LIBRARY_VIEW_MODE_STORAGE_KEY,
        viewMode
      );
    } catch {
      // Ignore storage failures and keep the in-memory view mode.
    }
  }, [viewMode]);

  useEffect(() => {
    try {
      globalThis.window.localStorage.setItem(
        LIBRARY_SORT_BY_STORAGE_KEY,
        sortBy
      );
    } catch {
      // Ignore storage failures and keep the in-memory sort option.
    }
  }, [sortBy]);

  useEffect(() => {
    // Wait until collections load before validating a collection tab
    // (e.g. opening a collection via ?tab=<id> from the collections page).
    if (collections.length === 0) {
      return;
    }

    if (
      isBuiltinLibraryTab(selectedFilterTab) ||
      collections.some((c) => c.id === selectedFilterTab)
    ) {
      return;
    }

    setSelectedFilterTab("all");
  }, [collections, selectedFilterTab]);

  useEffect(() => {
    try {
      globalThis.window.localStorage.setItem(
        LIBRARY_SECONDARY_FILTER_STORAGE_KEY,
        filterBy
      );
    } catch {
      // Ignore storage failures and keep the in-memory filter option.
    }
  }, [filterBy]);

  useEffect(() => {
    hasMountedContentRef.current = true;
    previousContentTransitionKeyRef.current = contentTransitionKey;
  }, [contentTransitionKey]);

  if (library.length === 0 && lastPlayedGames.length === 0) {
    return (
      <section className="library-page">
        <VerticalFocusGroup regionId={LIBRARY_PAGE_REGION_ID}>
          <div className="library-page__empty">
            <p>{l("Nenhum jogo na biblioteca")}</p>
          </div>
        </VerticalFocusGroup>
      </section>
    );
  }

  return (
    <>
      <section className="library-page">
        <VerticalFocusGroup regionId={LIBRARY_PAGE_REGION_ID}>
          <LibraryHero
            favoriteLoadingGameId={favoriteLoadingGameId}
            lastPlayedGames={lastPlayedGames}
            onToggleFavorite={toggleFavorite}
            onDownload={openDownload}
          />

          <LibraryFilters
            selectedTab={selectedFilterTab}
            onSelectedTabChange={setSelectedFilterTab}
            viewMode={viewMode}
            onViewModeChange={setViewMode}
            sortBy={sortBy}
            onSortByChange={setSortBy}
            filterBy={filterBy}
            onFilterByChange={setFilterBy}
            search={search}
            onSearchChange={setSearch}
            counts={filterCounts}
            library={library}
            collections={collections}
            firstContentItemId={firstContentItemId}
          />

          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={contentTransitionKey}
              layout={shouldAnimateContentChange}
              className="library-page__content-transition"
              initial={
                shouldAnimateContentChange ? { opacity: 0, y: 10 } : false
              }
              animate={{ opacity: 1, y: 0 }}
              exit={
                shouldAnimateContentChange ? { opacity: 0, y: -6 } : undefined
              }
              transition={
                shouldAnimateContentChange
                  ? {
                      opacity: { duration: 0.18, ease: "easeOut" },
                      y: { duration: 0.18, ease: "easeOut" },
                      layout: { duration: 0.22, ease: "easeOut" },
                    }
                  : undefined
              }
            >
              {viewMode === "list" ? (
                <LibraryFocusList
                  games={filteredLibrary}
                  contextMenuGameId={menuGameId}
                  onOpenContextMenu={openMenu}
                />
              ) : (
                <LibraryFocusGrid
                  games={filteredLibrary}
                  contextMenuGameId={menuGameId}
                  onOpenContextMenu={openMenu}
                />
              )}
            </motion.div>
          </AnimatePresence>
        </VerticalFocusGroup>
      </section>

      {gameMenuElements}
    </>
  );
}
