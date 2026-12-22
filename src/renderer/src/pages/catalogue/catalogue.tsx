import type {
  CatalogueSearchPayload,
  CatalogueSearchResult,
  DownloadSource,
} from "@types";

import {
  useAppDispatch,
  useAppSelector,
  useFormat,
  useLibrary,
  useToast,
} from "@renderer/hooks";
import {
  lazy,
  Suspense,
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import "./catalogue.scss";

import { AppsIcon, ChecklistIcon, FilterIcon, SearchIcon, XIcon } from "@renderer/components/icons";
import cn from "classnames";
import { Button } from "@renderer/components/button/button";
import { SelectField } from "@renderer/components/select-field/select-field";
import { setFilters, setPage } from "@renderer/features";
import { useCatalogue } from "@renderer/hooks/use-catalogue";
import { debounce } from "lodash-es";
import { useTranslation } from "react-i18next";
import Skeleton, { SkeletonTheme } from "react-loading-skeleton";
import { FilterItem } from "./filter-item";
import { FilterSection } from "./filter-section";
import { GameItem } from "./game-item";
import { ViewOptions, ViewMode } from "../library/view-options";
import { Pagination } from "./pagination";
import { l, ln } from "@shared/l";
import { lx } from "@renderer/lx";

const ProtonCompatibilitySection = lazy(async () => {
  const mod = await import("./proton-compatibility-section");
  return { default: mod.ProtonCompatibilitySection };
});

const ReleaseYearSection = lazy(async () => {
  const mod = await import("./release-year-section");
  return { default: mod.ReleaseYearSection };
});

const MIN_RELEASE_YEAR = 1970;

type CompatibilityThreshold<Value extends string> = {
  value: string;
  labelKey: string;
  values: Value[];
  color?: string;
};

const filterCategoryColors = {
  genres: "hsl(262deg 50% 47%)",
  tags: "hsl(95deg 50% 20%)",
  downloadSourceFingerprints: "hsl(27deg 50% 40%)",
  developers: "hsl(340deg 50% 46%)",
  publishers: "hsl(200deg 50% 30%)",
  protondbSupportBadges: "#F50057",
  deckCompatibility: "#F50057",
  releaseYear: "hsl(38deg 50% 40%)",
};

const PAGE_SIZE = 30;

const clearAllCategoryFilters = {
  genres: [],
  tags: [],
  downloadSourceFingerprints: [],
  developers: [],
  publishers: [],
  protondbSupportBadges: [],
  deckCompatibility: [],
  releaseYear: undefined,
};

const sortValues = [
  "popularity:desc",
  "releaseDate:desc",
  "releaseDate:asc",
  "alphabetical:asc",
  "alphabetical:desc",
  "hydraScore:desc",
  "hydraScore:asc",
] as const;

type CatalogueSortValue = (typeof sortValues)[number];

const protonCompatibilityThresholds: CompatibilityThreshold<
  CatalogueSearchPayload["protondbSupportBadges"][number]
>[] = [
  {
    value: "silver_plus",
    labelKey: "protondb_silver_plus",
    values: ["silver", "gold", "platinum"],
    color: "rgb(166, 166, 166)",
  },
  {
    value: "gold_plus",
    labelKey: "protondb_gold_plus",
    values: ["gold", "platinum"],
    color: "rgb(207, 181, 59)",
  },
  {
    value: "platinum_only",
    labelKey: "protondb_platinum_only",
    values: ["platinum"],
    color: "rgb(180, 199, 220)",
  },
];

const areSameValues = (first: string[], second: string[]) =>
  first.length === second.length &&
  first.every((item) => second.includes(item));

export default function Catalogue() {
  const requestSequenceRef = useRef(0);
  const hasResultsRef = useRef(false);
  const cataloguePageRef = useRef<HTMLDivElement>(null);

  const { steamDevelopers, steamPublishers, downloadSources } = useCatalogue();

  const { steamGenres, steamUserTags, filters, page } = useAppSelector(
    (state) => state.catalogueSearch
  );
  const deferredTitleFilter = useDeferredValue(filters.title);

  const effectiveFilters = useMemo(() => {
    return {
      ...filters,
      title: deferredTitleFilter,
    };
  }, [filters, deferredTitleFilter]);

  const [isLoading, setIsLoading] = useState(true);
  const [isFetching, setIsFetching] = useState(false);

  const [results, setResults] = useState<CatalogueSearchResult[]>([]);

  // Medusa: lista (padrão, como uma página de busca) ou grade de cápsulas.
  const [viewMode, setViewMode] = useState<ViewMode>(() => {
    const saved = localStorage.getItem("catalogue-view-mode");
    return saved === "grid" ? "grid" : "list";
  });



  const handleViewModeChange = (mode: ViewMode) => {
    setViewMode(mode);
    localStorage.setItem("catalogue-view-mode", mode);
  };

  const [itemsCount, setItemsCount] = useState(0);

  const { formatNumber } = useFormat();

  const dispatch = useAppDispatch();

  // Campo de busca da própria página (a busca da barra superior fica oculta aqui).
  const [searchText, setSearchText] = useState(filters.title ?? "");
  const pushSearch = useMemo(
    () => debounce((value: string) => dispatch(setFilters({ title: value })), 250),
    [dispatch]
  );
  useEffect(() => () => pushSearch.cancel(), [pushSearch]);
  useEffect(() => {
    if ((filters.title ?? "") !== searchText) pushSearch(searchText);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [searchText]);
  useEffect(() => {
    // Busca vinda de fora (ex.: barra superior em outra página, histórico).
    setSearchText((current) => (current === (filters.title ?? "") ? current : filters.title ?? ""));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filters.title]);

  const { t, i18n } = useTranslation("catalogue");
  const shouldShowProtonFeatures = window.electron.platform === "linux";

  const { library, updateLibrary } = useLibrary();
  const { showSuccessToast, showErrorToast } = useToast();

  const [selectionMode, setSelectionMode] = useState(false);
  const [selectedKeys, setSelectedKeys] = useState<Set<string>>(new Set());
  const [isBulkProcessing, setIsBulkProcessing] = useState(false);

  const resultKey = useCallback(
    (game: CatalogueSearchResult) => `${game.shop}:${game.objectId}`,
    []
  );

  const handleToggleSelectionMode = useCallback(() => {
    setSelectionMode((prev) => {
      if (prev) setSelectedKeys(new Set());
      return !prev;
    });
  }, []);

  const handleToggleSelect = useCallback(
    (game: CatalogueSearchResult) => {
      setSelectedKeys((prev) => {
        const next = new Set(prev);
        const key = resultKey(game);
        if (next.has(key)) {
          next.delete(key);
        } else {
          next.add(key);
        }
        return next;
      });
    },
    [resultKey]
  );

  const selectedResults = useMemo(
    () => results.filter((game) => selectedKeys.has(resultKey(game))),
    [results, selectedKeys, resultKey]
  );

  const isInLibrary = useCallback(
    (game: CatalogueSearchResult) =>
      library.some(
        (libItem) =>
          libItem.shop === game.shop && libItem.objectId === game.objectId
      ),
    [library]
  );

  const handleBulkAddToLibrary = useCallback(async () => {
    setIsBulkProcessing(true);
    try {
      for (const game of selectedResults) {
        if (isInLibrary(game)) continue;
        await window.electron.addGameToLibrary(
          game.shop,
          game.objectId,
          game.title
        );
      }
      await updateLibrary();
      showSuccessToast(t("games_added_to_library"));
      setSelectedKeys(new Set());
    } catch (error) {
      void error;
      showErrorToast(t("failed_bulk_library"));
    } finally {
      setIsBulkProcessing(false);
    }
  }, [
    selectedResults,
    isInLibrary,
    updateLibrary,
    showSuccessToast,
    showErrorToast,
    t,
  ]);

  const handleBulkRemoveFromLibrary = useCallback(async () => {
    setIsBulkProcessing(true);
    try {
      for (const game of selectedResults) {
        if (!isInLibrary(game)) continue;
        await window.electron.removeGameFromLibrary(game.shop, game.objectId);
      }
      await updateLibrary();
      showSuccessToast(t("games_removed_from_library"));
      setSelectedKeys(new Set());
    } catch (error) {
      void error;
      showErrorToast(t("failed_bulk_library"));
    } finally {
      setIsBulkProcessing(false);
    }
  }, [
    selectedResults,
    isInLibrary,
    updateLibrary,
    showSuccessToast,
    showErrorToast,
    t,
  ]);

  const debouncedSearch = useRef(
    debounce(
      async (
        filters: CatalogueSearchPayload,
        downloadSources: DownloadSource[],
        pageSize: number,
        offset: number,
        requestId: number
      ) => {
        const requestData = {
          ...filters,
          take: pageSize,
          skip: offset,
          downloadSourceIds: downloadSources.map(
            (downloadSource) => downloadSource.id
          ),
        };

        try {
          const response = await window.electron.hydraApi.post<{
            edges: CatalogueSearchResult[];
            count: number;
          }>("/catalogue/search", {
            data: requestData,
            needsAuth: false,
          });

          if (requestId !== requestSequenceRef.current) return;

          setResults(response.edges);
          setItemsCount(response.count);
          setIsLoading(false);
        } finally {
          if (requestId === requestSequenceRef.current) {
            setIsFetching(false);
          }
        }
      },
      500
    )
  ).current;

  const decodeHTML = (s: string) =>
    s.replaceAll("&amp;", "&").replaceAll("&lt;", "<").replaceAll("&gt;", ">");

  useEffect(() => {
    hasResultsRef.current = results.length > 0;
  }, [results.length]);

  // A Medusa: capas achadas em segundo plano (pacotes da Steam, jogos fora da Steam) ou catálogo
  // atualizado — refaz a página atual da busca, sem voltar ao topo.
  const [catalogueVersion, setCatalogueVersion] = useState(0);
  useEffect(
    () => window.electron.onCatalogueUpdated(() => setCatalogueVersion((version) => version + 1)),
    []
  );

  useEffect(() => {
    const requestId = ++requestSequenceRef.current;
    setIsFetching(true);

    if (!hasResultsRef.current) {
      setIsLoading(true);
    }

    debouncedSearch(
      effectiveFilters,
      downloadSources,
      PAGE_SIZE,
      (page - 1) * PAGE_SIZE,
      requestId
    );

    return () => {
      debouncedSearch.cancel();
    };
  }, [effectiveFilters, downloadSources, page, debouncedSearch, catalogueVersion]);

  const language = i18n.language.split("-")[0];

  const steamGenresMapping = useMemo<Record<string, string>>(() => {
    if (!steamGenres[language]) return {};

    return steamGenres[language].reduce((prev, genre, index) => {
      prev[genre] = steamGenres["en"][index];
      return prev;
    }, {});
  }, [steamGenres, language]);

  const steamGenresFilterItems = useMemo(() => {
    return Object.entries(steamGenresMapping)
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB))
      .map(([key, value]) => ({
        label: key,
        value: value,
        checked: filters.genres.includes(value),
      }));
  }, [steamGenresMapping, filters.genres]);

  const steamUserTagsFilterItems = useMemo(() => {
    if (!steamUserTags[language]) return [];

    return Object.entries(steamUserTags[language])
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB))
      .map(([key, value]) => ({
        label: key,
        value: value,
        checked: filters.tags.includes(value),
      }));
  }, [steamUserTags, filters.tags, language]);

  const groupedFilters = useMemo(() => {
    const protonThreshold = protonCompatibilityThresholds.find((threshold) =>
      areSameValues(threshold.values, filters.protondbSupportBadges)
    );
    const deckCompatible = areSameValues(filters.deckCompatibility, [
      "playable",
      "verified",
    ]);

    return [
      ...filters.genres.map((genre) => ({
        label: Object.keys(steamGenresMapping).find(
          (key) => steamGenresMapping[key] === genre
        ) as string,
        filterType: t("genres"),
        orbColor: filterCategoryColors.genres,
        key: "genres",
        value: genre,
      })),

      ...filters.tags.map((tag) => ({
        label: Object.keys(steamUserTags[language]).find(
          (key) => steamUserTags[language][key] === tag
        ),
        filterType: t("tags"),
        orbColor: filterCategoryColors.tags,
        key: "tags",
        value: tag,
      })),

      ...filters.downloadSourceFingerprints.map((fingerprint) => ({
        label: downloadSources.find(
          (source) => source.fingerprint === fingerprint
        )?.name as string,
        filterType: t("download_sources"),
        orbColor: filterCategoryColors.downloadSourceFingerprints,
        key: "downloadSourceFingerprints",
        value: fingerprint,
      })),

      ...filters.developers.map((developer) => ({
        label: developer,
        filterType: t("developers"),
        orbColor: filterCategoryColors.developers,
        key: "developers",
        value: developer,
      })),

      ...filters.publishers.map((publisher) => ({
        label: decodeHTML(publisher),
        filterType: t("publishers"),
        orbColor: filterCategoryColors.publishers,
        key: "publishers",
        value: publisher,
      })),

      ...(shouldShowProtonFeatures &&
      protonThreshold &&
      protonThreshold.values.length
        ? [
            {
              label: t(protonThreshold.labelKey),
              filterType: t("protondb"),
              orbColor: filterCategoryColors.protondbSupportBadges,
              key: "protondbSupportBadges",
              value: "threshold",
            },
          ]
        : []),

      ...(shouldShowProtonFeatures && deckCompatible
        ? [
            {
              label: t("steam_deck_compatible"),
              filterType: t("steam_deck_minimum"),
              orbColor: filterCategoryColors.deckCompatibility,
              key: "deckCompatibility",
              value: "threshold",
            },
          ]
        : []),

      ...(filters.releaseYear
        ? [
            {
              label: `${filters.releaseYear.gte ?? MIN_RELEASE_YEAR} – ${filters.releaseYear.lte ?? new Date().getFullYear()}`,
              filterType: t("release_year"),
              orbColor: filterCategoryColors.releaseYear,
              key: "releaseYear",
              value: "range",
            },
          ]
        : []),
    ];
  }, [
    filters,
    steamUserTags,
    downloadSources,
    steamGenresMapping,
    language,
    shouldShowProtonFeatures,
    t,
  ]);

  const filterSections = useMemo(() => {
    return [
      {
        title: t("genres"),
        items: steamGenresFilterItems,
        key: "genres",
      },
      {
        title: t("tags"),
        items: steamUserTagsFilterItems,
        key: "tags",
      },
      {
        title: t("download_sources"),
        items: downloadSources
          .filter((source) => source.fingerprint)
          .map((source) => ({
            label: source.name,
            value: source.fingerprint!,
            checked: filters.downloadSourceFingerprints.includes(
              source.fingerprint!
            ),
          })),
        key: "downloadSourceFingerprints",
      },
      {
        title: t("developers"),
        items: steamDevelopers.map((developer) => ({
          label: developer,
          value: developer,
          checked: filters.developers.includes(developer),
        })),
        key: "developers",
      },
      {
        title: t("publishers"),
        items: steamPublishers.map((publisher) => ({
          label: decodeHTML(publisher),
          value: publisher,
          checked: filters.publishers.includes(publisher),
        })),
        key: "publishers",
      },
    ];
  }, [
    downloadSources,
    filters.developers,
    filters.downloadSourceFingerprints,
    filters.publishers,
    steamDevelopers,
    steamGenresFilterItems,
    steamPublishers,
    steamUserTagsFilterItems,
    t,
  ]);

  const selectedFiltersCount = groupedFilters.length;

  const sortOptions = useMemo(
    () => [
      {
        key: "popularity:desc",
        value: "popularity:desc",
        label: t("sort_popularity"),
      },
      {
        key: "releaseDate:desc",
        value: "releaseDate:desc",
        label: t("sort_newest"),
      },
      {
        key: "releaseDate:asc",
        value: "releaseDate:asc",
        label: t("sort_oldest"),
      },
      {
        key: "alphabetical:asc",
        value: "alphabetical:asc",
        label: t("sort_title_asc"),
      },
      {
        key: "alphabetical:desc",
        value: "alphabetical:desc",
        label: t("sort_title_desc"),
      },
      {
        key: "hydraScore:desc",
        value: "hydraScore:desc",
        label: t("sort_highest_rating"),
      },
      {
        key: "hydraScore:asc",
        value: "hydraScore:asc",
        label: t("sort_lowest_rating"),
      },
    ],
    [t]
  );

  const selectedSortValue = `${filters.sortBy}:${filters.sortOrder}`;

  const protonThresholdValue =
    protonCompatibilityThresholds.find((threshold) =>
      areSameValues(threshold.values, filters.protondbSupportBadges)
    )?.value ?? "";
  const isDeckCompatible = areSameValues(filters.deckCompatibility, [
    "playable",
    "verified",
  ]);

  return (
    <div className="catalogue" ref={cataloguePageRef}>
      {/* Medusa: filtros à esquerda (fixos ao rolar), resultados em lista à direita. */}
      <aside className="catalogue__filters-container" aria-label={l("Filtros de busca")}>
        <div className="catalogue__filters-head">
          <span className="catalogue__filters-head-title">
            <FilterIcon size={16} />
            {l("Filtros")}
          </span>
          {selectedFiltersCount > 0 && (
            <button
              type="button"
              className="catalogue__filters-clear"
              onClick={() => dispatch(setFilters(clearAllCategoryFilters))}
            >
              {l("Limpar ({{count}})", { count: formatNumber(selectedFiltersCount) })}
            </button>
          )}
        </div>

          <div className="catalogue__filters-sections">
            {shouldShowProtonFeatures && (
              <Suspense fallback={null}>
                <ProtonCompatibilitySection
                  title={t("protondb")}
                  protonSliderLabel={t("protondb_minimum")}
                  deckSliderLabel={t("steam_deck_minimum")}
                  protonOptions={protonCompatibilityThresholds.map(
                    (threshold) => ({
                      value: threshold.value,
                      label: t(threshold.labelKey),
                      color: threshold.color,
                    })
                  )}
                  protonValue={protonThresholdValue}
                  deckChecked={isDeckCompatible}
                  deckLabel={t("steam_deck_compatible")}
                  color={filterCategoryColors.protondbSupportBadges}
                  onProtonChange={(value) => {
                    const nextThreshold = protonCompatibilityThresholds.find(
                      (threshold) => threshold.value === value
                    );

                    dispatch(
                      setFilters({
                        protondbSupportBadges: nextThreshold
                          ? [...nextThreshold.values]
                          : [],
                      })
                    );
                  }}
                  onDeckChange={(checked) => {
                    dispatch(
                      setFilters({
                        deckCompatibility: checked
                          ? ["playable", "verified"]
                          : [],
                      })
                    );
                  }}
                />
              </Suspense>
            )}

            <Suspense fallback={null}>
              <ReleaseYearSection
                title={t("release_year")}
                color={filterCategoryColors.releaseYear}
                value={filters.releaseYear}
                onChange={(value) =>
                  dispatch(setFilters({ releaseYear: value }))
                }
              />
            </Suspense>

            {/* Medusa: seções sem itens (ex.: editoras, que o catálogo local não tem) ficam ocultas. */}
            {filterSections.filter((section) => section.items.length > 0).map((section) => (
              <FilterSection
                key={section.key}
                title={section.title}
                onClear={() => dispatch(setFilters({ [section.key]: [] }))}
                color={filterCategoryColors[section.key]}
                onSelect={(value) => {
                  if (filters[section.key].includes(value)) {
                    dispatch(
                      setFilters({
                        [section.key]: filters[
                          section.key as
                            | "genres"
                            | "tags"
                            | "downloadSourceFingerprints"
                            | "developers"
                            | "publishers"
                            | "protondbSupportBadges"
                            | "deckCompatibility"
                        ].filter((item) => item !== value),
                      })
                    );
                  } else {
                    dispatch(
                      setFilters({
                        [section.key]: [...filters[section.key], value],
                      })
                    );
                  }
                }}
                items={section.items}
              />
            ))}
          </div>
      </aside>

      <section className="catalogue__main">
        <header className="catalogue__hero">
          <span className="catalogue__hero-icon">
            <AppsIcon size={22} />
          </span>
          <div className="catalogue__hero-text">
            <h1>{l("Catálogo")}</h1>
            <p>{l("Os jogos das suas fontes de download, prontos para adicionar à biblioteca.")}</p>
          </div>
        </header>

        <div className="catalogue__toolbar">
          <label className="catalogue__search">
            <SearchIcon size={16} />
            <input
              type="search"
              value={searchText}
              placeholder={l("Buscar no catálogo (nome, sigla ou apelido)")}
              onChange={(event) => setSearchText(event.target.value)}
              aria-label={l("Buscar no catálogo")}
              spellCheck={false}
            />
            {searchText && (
              <button
                type="button"
                className="catalogue__search-clear"
                onClick={() => setSearchText("")}
                aria-label={l("Limpar busca")}
              >
                <XIcon size={14} />
              </button>
            )}
          </label>

          <div className="catalogue__sort-inline">
            <span className="catalogue__sort-label">{t("sort_by")}</span>
            <SelectField
              theme="dark"
              className="catalogue__sort-select"
              value={
                sortValues.includes(selectedSortValue as CatalogueSortValue)
                  ? selectedSortValue
                  : "popularity:desc"
              }
              options={sortOptions}
              onChange={(event) => {
                const [sortBy, sortOrder] = event.target.value.split(":") as [
                  CatalogueSearchPayload["sortBy"],
                  CatalogueSearchPayload["sortOrder"],
                ];

                dispatch(setFilters({ sortBy, sortOrder }));
              }}
            />

            <ViewOptions
              viewMode={viewMode}
              onViewModeChange={handleViewModeChange}
              availableModes={["list", "grid"]}
            />

            <button
              type="button"
              className={cn("catalogue__select-button", {
                "catalogue__select-button--active": selectionMode,
              })}
              onClick={handleToggleSelectionMode}
              title={selectionMode ? l("Sair da seleção") : l("Selecionar vários")}
            >
              {selectionMode ? <XIcon size={16} /> : <ChecklistIcon size={16} />}
              <span>{selectionMode ? l("Sair da seleção") : l("Selecionar")}</span>
            </button>
          </div>
        </div>

        <div className="catalogue__summary">
          <span className="catalogue__result-count">
            {ln(itemsCount, "{{count}} resultado", "{{count}} resultados", { count: formatNumber(itemsCount) })}
            {filters.title?.trim() ? (
              <>
                {" "}
                {lx("para {{busca}}", { busca: <strong>“{filters.title.trim()}”</strong> })}
              </>
            ) : null}
          </span>
          {isFetching && !isLoading && <span className="catalogue__loading">{t("loading")}</span>}
        </div>

        {selectionMode && selectedResults.length > 0 && (
          <div className="catalogue__bulk-bar">
            <span className="catalogue__bulk-count">
              {t("games_selected", { count: selectedResults.length })}
            </span>

            <div className="catalogue__bulk-actions">
              <Button
                type="button"
                theme="outline"
                onClick={() => {
                  void handleBulkAddToLibrary();
                }}
                disabled={isBulkProcessing}
              >
                {t("add_to_library")}
              </Button>

              <Button
                type="button"
                theme="outline"
                onClick={() => {
                  void handleBulkRemoveFromLibrary();
                }}
                disabled={isBulkProcessing}
              >
                {t("remove_from_library")}
              </Button>

              <Button
                type="button"
                theme="outline"
                onClick={() => setSelectedKeys(new Set())}
                disabled={isBulkProcessing}
              >
                {t("clear_selection")}
              </Button>
            </div>
          </div>
        )}

        {selectedFiltersCount > 0 && (
          <div className="catalogue__header-row catalogue__header-row--filters">
            <span className="catalogue__active-filters-label">
              {t("active_filters")}
            </span>

            <div className="catalogue__filters-wrapper">
              <ul className="catalogue__filters-list">
                {groupedFilters.map((filter) => (
                  <li key={`${filter.key}-${filter.value}`}>
                    <FilterItem
                      filter={filter.label ?? ""}
                      filterType={filter.filterType}
                      orbColor={filter.orbColor}
                      onRemove={() => {
                        if (filter.value === "range") {
                          dispatch(setFilters({ releaseYear: undefined }));
                          return;
                        }

                        if (filter.value === "threshold") {
                          dispatch(setFilters({ [filter.key]: [] }));
                          return;
                        }

                        dispatch(
                          setFilters({
                            [filter.key]: filters[filter.key].filter(
                              (item) => item !== filter.value
                            ),
                          })
                        );
                      }}
                    />
                  </li>
                ))}
              </ul>
            </div>

            <Button
              type="button"
              theme="outline"
              className="catalogue__clear-all-button"
              onClick={() => dispatch(setFilters(clearAllCategoryFilters))}
            >
              {t("clear_filters", {
                filterCount: formatNumber(selectedFiltersCount),
              })}
            </Button>
          </div>
        )}
        <div
          className={`catalogue__games-container catalogue__games-container--${viewMode}`}
        >
          {isLoading ? (
            <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
              {Array.from({ length: PAGE_SIZE }).map((_, i) => (
                <Skeleton key={i} className="catalogue__skeleton" />
              ))}
            </SkeletonTheme>
          ) : (
            results.map((game) => (
              <GameItem
                key={game.id}
                game={game}
                selectable={selectionMode}
                selected={selectedKeys.has(resultKey(game))}
                onToggleSelect={handleToggleSelect}
              />
            ))
          )}

          {isFetching && !isLoading && (
            <span className="catalogue__result-count">{t("loading")}</span>
          )}

        </div>

          <div className="catalogue__pagination-container">
            <Pagination
              page={page}
              totalPages={Math.ceil(itemsCount / PAGE_SIZE)}
              onPageChange={(page) => {
                dispatch(setPage(page));
                if (cataloguePageRef.current) {
                  cataloguePageRef.current.scrollTop = 0;
                }
              }}
            />
          </div>
      </section>
    </div>
  );
}
