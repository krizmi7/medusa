import { l } from "@shared/l";
import { MagnifyingGlassIcon, SortAscendingIcon } from "@phosphor-icons/react";
import { useEffect } from "react";
import { useLocation } from "react-router-dom";
import {
  Chip,
  DropdownSelect,
  FocusItem,
  GridFocusGroup,
  Input,
  Typography,
} from "../../components";
import { focusTextInput } from "../../helpers";
import { useNavigationActions } from "../../hooks";
import { useNavigationStore } from "../../stores";
import {
  CATALOGUE_CLEAR_FILTERS_ID,
  CATALOGUE_GRID_REGION_ID,
  CATALOGUE_HEADER_CONTROLS_REGION_ID,
  CATALOGUE_SEARCH_INPUT_ID,
  CATALOGUE_SORT_SELECT_ID,
  getCatalogueActiveFilterChipFocusId,
  getCatalogueFilterHeaderFocusId,
} from "./navigation";
import {
  CATALOGUE_SORT_OPTIONS,
  type CatalogueSortValue,
  type CatalogueData,
  CATALOGUE_FILTERS,
  FilterType,
  type SearchGamesFormValues,
} from "./use-catalogue-data";
import { useCatalogueHeaderNavigation } from "./use-catalogue-header-navigation";

interface HeaderProps {
  values: SearchGamesFormValues;
  updateSearchParams: (newValues: Partial<SearchGamesFormValues>) => void;
  catalogueData: CatalogueData;
}

interface FilterItem {
  type: FilterType;
  value: string | number;
  label: string;
}

export function CatalogueHeader({
  values,
  updateSearchParams,
  catalogueData,
}: Readonly<HeaderProps>) {
  const {
    title,
    genres,
    tags,
    publishers,
    developers,
    downloadSourceFingerprints,
  } = values;
  const { setFocus, setFocusRegion } = useNavigationActions();
  const location = useLocation();
  const currentFocusId = useNavigationStore((state) => state.currentFocusId);
  const selectedSortOption =
    CATALOGUE_SORT_OPTIONS.find(
      (option) =>
        option.sortBy === values.sortBy && option.sortOrder === values.sortOrder
    ) ?? CATALOGUE_SORT_OPTIONS[0];

  const activeFilters: FilterItem[] = [
    ...(genres?.map((value) => ({
      type: FilterType.Genres,
      label: value,
      value,
    })) ?? []),
    ...(tags?.map((id) => {
      const name =
        Object.entries(catalogueData[FilterType.Tags].data).find(
          ([, tagId]) => tagId === id
        )?.[0] ?? id.toString();

      return {
        type: FilterType.Tags,
        label: name,
        value: id,
      };
    }) ?? []),
    ...(publishers?.map((value) => ({
      type: FilterType.Publishers,
      label: value,
      value,
    })) ?? []),
    ...(developers?.map((value) => ({
      type: FilterType.Developers,
      label: value,
      value,
    })) ?? []),
    ...(downloadSourceFingerprints?.map((value) => {
      const label =
        Object.entries(
          catalogueData[FilterType.DownloadSourceFingerprints].data
        ).find(([, fingerprint]) => fingerprint === value)?.[0] ?? value;

      return {
        type: FilterType.DownloadSourceFingerprints,
        label,
        value,
      };
    }) ?? []),
  ];
  const chipFocusIds = activeFilters.map((filter) =>
    getCatalogueActiveFilterChipFocusId(filter.type, filter.value)
  );
  const headerFocusIds = [
    CATALOGUE_SEARCH_INPUT_ID,
    ...chipFocusIds,
    ...(activeFilters.length > 0 ? [CATALOGUE_CLEAR_FILTERS_ID] : []),
    CATALOGUE_SORT_SELECT_ID,
  ];
  const navigationOverridesById = useCatalogueHeaderNavigation(headerFocusIds);

  // Y (Buscar) em outra tela abre o catálogo já com o cursor na busca.
  const wantsSearch = !!(location.state as { search?: boolean } | null)?.search;
  useEffect(() => {
    if (wantsSearch) focusTextInput(CATALOGUE_SEARCH_INPUT_ID);
  }, [wantsSearch]);

  const leaveSearch = (input: HTMLInputElement) => {
    input.blur();
    if (!setFocusRegion(CATALOGUE_GRID_REGION_ID, "down")) {
      setFocus(CATALOGUE_SORT_SELECT_ID);
    }
  };

  const restoreHeaderFocus = (sourceId: string, targetId: string) => {
    if (currentFocusId !== sourceId) return;

    globalThis.requestAnimationFrame(() => {
      setFocus(targetId);
    });
  };

  const handleRemoveFilter = (
    { type, value }: FilterItem,
    filterIndex: number
  ) => {
    const currentFilters = values[type];
    if (!currentFilters) return;

    const sourceId = getCatalogueActiveFilterChipFocusId(type, value);
    const nextFilter =
      activeFilters[filterIndex + 1] ?? activeFilters[filterIndex - 1];
    const targetId = nextFilter
      ? getCatalogueActiveFilterChipFocusId(nextFilter.type, nextFilter.value)
      : CATALOGUE_SORT_SELECT_ID;

    updateSearchParams({
      [type]: currentFilters.filter((item) => item !== value),
    });
    restoreHeaderFocus(sourceId, targetId);
  };

  const handleRemoveAllFilters = () => {
    updateSearchParams({
      genres: [],
      tags: [],
      publishers: [],
      developers: [],
      downloadSourceFingerprints: [],
    });
    restoreHeaderFocus(CATALOGUE_CLEAR_FILTERS_ID, CATALOGUE_SORT_SELECT_ID);
  };

  const handleSortChange = (value: CatalogueSortValue) => {
    const sortOption =
      CATALOGUE_SORT_OPTIONS.find((option) => option.value === value) ??
      CATALOGUE_SORT_OPTIONS[0];

    updateSearchParams({
      sortBy: sortOption.sortBy,
      sortOrder: sortOption.sortOrder,
    });
  };

  return (
    <GridFocusGroup
      regionId={CATALOGUE_HEADER_CONTROLS_REGION_ID}
      className="catalogue-header"
    >
      <div className="catalogue-header__summary">
        <div className="catalogue-header__search-term">
          <Input
            focusId={CATALOGUE_SEARCH_INPUT_ID}
            focusNavigationOverrides={
              navigationOverridesById[CATALOGUE_SEARCH_INPUT_ID]
            }
            placeholder={l("Procurar no catálogo")}
            iconLeft={<MagnifyingGlassIcon size={24} />}
            value={title ?? ""}
            maxLength={255}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) =>
              updateSearchParams({ title: event.target.value })
            }
            onKeyDown={(event) => {
              if (!["Escape", "Enter", "ArrowDown"].includes(event.key)) return;
              event.preventDefault();
              leaveSearch(event.currentTarget);
            }}
          />
        </div>

        <div className="catalogue-header__filters">
          {activeFilters.length > 0 ? (
            <div className="catalogue-header__filters-container">
              {activeFilters.map((filter, index) => {
                const focusId = getCatalogueActiveFilterChipFocusId(
                  filter.type,
                  filter.value
                );

                return (
                  <Chip
                    key={`${filter.type}-${filter.value}`}
                    color={catalogueData[filter.type].color}
                    label={filter.label}
                    focusId={focusId}
                    focusNavigationOverrides={navigationOverridesById[focusId]}
                    onRemove={() => handleRemoveFilter(filter, index)}
                  />
                );
              })}

              <FocusItem
                id={CATALOGUE_CLEAR_FILTERS_ID}
                actions={{ primary: handleRemoveAllFilters }}
                navigationOverrides={
                  navigationOverridesById[CATALOGUE_CLEAR_FILTERS_ID]
                }
                asChild
              >
                <button
                  type="button"
                  className="catalogue-header__filters__clear-button"
                  onClick={handleRemoveAllFilters}
                >
                  <Typography
                    variant="label"
                    className="catalogue-header__filters__clear-button-text"
                  >
                    {l("Limpar tudo")}
                  </Typography>
                </button>
              </FocusItem>
            </div>
          ) : null}
        </div>
      </div>

      <div className="catalogue-header__sort">
        <DropdownSelect
          className="catalogue-header__sort-select"
          label={l("Ordenar por")}
          hideLabel
          leadingIcon={<SortAscendingIcon size={22} />}
          ariaLabel={l("Ordenar os jogos do catálogo")}
          focusId={CATALOGUE_SORT_SELECT_ID}
          focusNavigationOverrides={{
            ...navigationOverridesById[CATALOGUE_SORT_SELECT_ID],
            down: {
              type: "item",
              itemId: getCatalogueFilterHeaderFocusId(CATALOGUE_FILTERS[0]),
            },
          }}
          value={selectedSortOption.value}
          options={CATALOGUE_SORT_OPTIONS.map(({ value, label }) => ({
            value,
            label: l(label),
          }))}
          onValueChange={handleSortChange}
        />
      </div>
    </GridFocusGroup>
  );
}
