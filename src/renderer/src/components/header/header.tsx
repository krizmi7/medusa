import { useTranslation } from "react-i18next";
import {
  useDeferredValue,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { NavLink, useLocation, useNavigate, useSearchParams } from "react-router-dom";
import {
  AppsIcon,
  ArrowLeftIcon,
  BookIcon,
  DownloadIcon,
  GearIcon,
  SearchIcon,
  SyncIcon,
  TrophyIcon,
  XIcon,
} from "@renderer/components/icons";
import { Tooltip } from "react-tooltip";

import {
  useAppDispatch,
  useAppSelector,
  useSearchHistory,
  useSearchSuggestions,
} from "@renderer/hooks";
import { useConnectivity } from "@renderer/hooks/use-connectivity";
import { MedusaBanner } from "../medusa-logo/medusa-banner";
import { ProfileMenu } from "../sidebar/sidebar-profile";

import "./header.scss";
import { AutoUpdateSubHeader } from "./auto-update-sub-header";
import { ScanGamesModal } from "./scan-games-modal";
import { setFilters, setLibrarySearchQuery } from "@renderer/features";
import cn from "classnames";
import { SearchDropdown } from "@renderer/components";
import { buildGameDetailsPath } from "@renderer/helpers";
import type { GameShop } from "@types";
import { debounce } from "lodash-es";
import { l, msg } from "@shared/l";

const pathTitle: Record<string, string> = {
  "/": "home",
  "/catalogue": "catalogue",
  "/library": "library",
  "/downloads": "downloads",
  "/settings": "settings",
};

/** Navegação principal do Medusa (barra superior). O início é a própria marca, no centro. */
const PRIMARY_NAV = [
  { path: "/library", label: msg("Biblioteca"), icon: <BookIcon size={16} /> },
  { path: "/catalogue", label: msg("Catálogo"), icon: <AppsIcon size={16} /> },
  { path: "/achievements-stats", label: msg("Conquistas"), icon: <TrophyIcon size={16} /> },
];

export function Header() {
  const online = useConnectivity();
  const lastPacket = useAppSelector((state) => state.download.lastPacket);

  const downloadPercent =
    lastPacket && !lastPacket.isDownloadingMetadata && !lastPacket.isCheckingFiles
      ? Math.floor((lastPacket.progress ?? 0) * 100)
      : null;
  const inputRef = useRef<HTMLInputElement>(null);
  const searchContainerRef = useRef<HTMLDivElement>(null);
  const scanButtonTooltipId = useId();

  const navigate = useNavigate();
  const location = useLocation();

  // Indicador que desliza até a aba ativa da navegação (transição entre páginas).
  const navRef = useRef<HTMLElement>(null);
  const [indicator, setIndicator] = useState<{ left: number; width: number; visible: boolean } | null>(
    null
  );
  useLayoutEffect(() => {
    const measure = () => {
      const active = navRef.current?.querySelector<HTMLElement>(".topnav__link--active");
      // Sem aba ativa (Início, Perfil, jogo): o fundo some no lugar, sem voltar ao começo.
      setIndicator((prev) =>
        active
          ? { left: active.offsetLeft, width: active.offsetWidth, visible: true }
          : prev && { ...prev, visible: false }
      );
    };
    measure();
    // Também quando os rótulos somem ou voltam (ver medusa-logo/topbar-layout.ts).
    const observer = new ResizeObserver(measure);
    if (navRef.current) observer.observe(navRef.current);
    return () => observer.disconnect();
  }, [location.pathname, online]);
  const [searchParams, setSearchParams] = useSearchParams();

  const { headerTitle, draggingDisabled } = useAppSelector(
    (state) => state.window
  );

  const catalogueSearchValue = useAppSelector(
    (state) => state.catalogueSearch.filters.title
  );

  const librarySearchValue = useAppSelector(
    (state) => state.library.searchQuery
  );

  const isOnLibraryPage = location.pathname.startsWith("/library");
  const isOnCataloguePage = location.pathname.startsWith("/catalogue");

  const searchValue = isOnLibraryPage
    ? librarySearchValue
    : catalogueSearchValue;

  const [localSearchValue, setLocalSearchValue] = useState(searchValue);
  const deferredSearchValue = useDeferredValue(localSearchValue);

  const dispatch = useAppDispatch();

  const debouncedLibrarySearch = useMemo(
    () =>
      debounce((value: string) => {
        dispatch(setLibrarySearchQuery(value));
      }, 180),
    [dispatch]
  );

  const debouncedCatalogueSearch = useMemo(
    () =>
      debounce((value: string) => {
        dispatch(setFilters({ title: value }));
      }, 250),
    [dispatch]
  );

  const [isFocused, setIsFocused] = useState(false);
  const [isDropdownVisible, setIsDropdownVisible] = useState(false);
  const [activeIndex, setActiveIndex] = useState(-1);
  const [dropdownPosition, setDropdownPosition] = useState({
    x: 0,
    y: 0,
  });
  const [showScanModal, setShowScanModal] = useState(false);
  const [isScanning, setIsScanning] = useState(false);
  const [scanResult, setScanResult] = useState<{
    foundGames: { title: string; executablePath: string }[];
    total: number;
  } | null>(null);

  const { t } = useTranslation("header");

  const { addToHistory, removeFromHistory, clearHistory, getRecentHistory } =
    useSearchHistory();

  const { suggestions, isLoading: isLoadingSuggestions } = useSearchSuggestions(
    deferredSearchValue,
    isOnLibraryPage,
    isDropdownVisible && isFocused && !isOnCataloguePage
  );

  const historyItems = getRecentHistory(
    isOnLibraryPage ? "library" : "catalogue",
    3
  );

  const title = useMemo(() => {
    if (location.pathname.startsWith("/game")) return headerTitle;
    if (location.pathname.startsWith("/achievements")) return headerTitle;
    if (location.pathname.startsWith("/profile")) return headerTitle;
    if (location.pathname.startsWith("/notifications")) return headerTitle;
    if (location.pathname.startsWith("/library"))
      return headerTitle || t("library");
    if (location.pathname.startsWith("/search")) return t("search_results");

    return t(pathTitle[location.pathname]);
  }, [location.pathname, headerTitle, t]);

  const totalItems = historyItems.length + suggestions.length;

  useEffect(() => {
    setLocalSearchValue(searchValue);
  }, [searchValue, isOnLibraryPage, isOnCataloguePage]);

  useEffect(() => {
    return () => {
      debouncedLibrarySearch.cancel();
      debouncedCatalogueSearch.cancel();
    };
  }, [debouncedCatalogueSearch, debouncedLibrarySearch]);

  const updateDropdownPosition = () => {
    if (searchContainerRef.current) {
      const rect = searchContainerRef.current.getBoundingClientRect();
      setDropdownPosition({
        x: rect.left,
        y: rect.bottom,
      });
    }
  };

  const focusInput = () => {
    setIsFocused(true);
    inputRef.current?.focus();
  };

  const handleFocus = () => {
    if (isFocused && isDropdownVisible) {
      updateDropdownPosition();
      return;
    }

    setIsFocused(true);
    setActiveIndex(-1);
    setTimeout(() => {
      updateDropdownPosition();
      setIsDropdownVisible(true);
    }, 220);
  };

  const handleBlur = () => {
    setTimeout(() => {
      setIsFocused(false);
      setIsDropdownVisible(false);
      setActiveIndex(-1);
    }, 200);
  };

  const handleBackButtonClick = () => {
    navigate(-1);
  };

  const handleSearch = (value: string) => {
    debouncedLibrarySearch.cancel();
    debouncedCatalogueSearch.cancel();

    if (isOnLibraryPage) {
      dispatch(setLibrarySearchQuery(value.slice(0, 255)));
    } else {
      dispatch(setFilters({ title: value.slice(0, 255) }));
    }
    setActiveIndex(-1);
  };

  const handleInputChange = (value: string) => {
    const normalizedValue = value.slice(0, 255);

    setLocalSearchValue(normalizedValue);
    setActiveIndex(-1);

    if (isOnLibraryPage) {
      debouncedCatalogueSearch.cancel();
      debouncedLibrarySearch(normalizedValue);
    } else {
      debouncedLibrarySearch.cancel();
      debouncedCatalogueSearch(normalizedValue);
    }
  };

  const executeSearch = (query: string) => {
    setLocalSearchValue(query.slice(0, 255));
    const context = isOnLibraryPage ? "library" : "catalogue";
    if (query.trim()) {
      addToHistory(query, context);
    }
    handleSearch(query);

    if (!isOnLibraryPage && !location.pathname.startsWith("/catalogue")) {
      navigate("/catalogue");
    }

    setIsDropdownVisible(false);
    inputRef.current?.blur();
  };

  const handleSelectHistory = (query: string) => {
    executeSearch(query);
  };

  const handleSelectSuggestion = (suggestion: {
    title: string;
    objectId: string;
    shop: GameShop;
  }) => {
    setIsDropdownVisible(false);
    inputRef.current?.blur();
    navigate(buildGameDetailsPath(suggestion));
  };

  const handleClearSearch = () => {
    debouncedLibrarySearch.cancel();
    debouncedCatalogueSearch.cancel();

    setLocalSearchValue("");

    if (isOnLibraryPage) {
      dispatch(setLibrarySearchQuery(""));
    } else {
      dispatch(setFilters({ title: "" }));
    }
    setActiveIndex(-1);
  };

  const handleClearSearchMouseDown = (
    event: React.MouseEvent<HTMLButtonElement>
  ) => {
    event.preventDefault();
  };

  const handleRemoveHistoryItem = (query: string) => {
    removeFromHistory(query);
  };

  const handleClearHistory = () => {
    clearHistory();
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      if (activeIndex >= 0 && activeIndex < totalItems) {
        if (activeIndex < historyItems.length) {
          handleSelectHistory(historyItems[activeIndex].query);
        } else {
          const suggestionIndex = activeIndex - historyItems.length;
          handleSelectSuggestion(suggestions[suggestionIndex]);
        }
      } else if (localSearchValue.trim()) {
        executeSearch(localSearchValue);
      }
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex((prev) => (prev < totalItems - 1 ? prev + 1 : prev));
      if (!isDropdownVisible) {
        setIsDropdownVisible(true);
        updateDropdownPosition();
      }
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex((prev) => (prev > -1 ? prev - 1 : -1));
    } else if (event.key === "Escape") {
      event.preventDefault();
      setIsDropdownVisible(false);
      setActiveIndex(-1);
      inputRef.current?.blur();
    }
  };

  const handleCloseDropdown = () => {
    setIsDropdownVisible(false);
    setActiveIndex(-1);
  };

  const handleStartScan = async () => {
    if (isScanning) return;

    setIsScanning(true);
    setScanResult(null);
    setShowScanModal(false);

    try {
      const result = await window.electron.scanInstalledGames();
      setScanResult(result);
    } finally {
      setIsScanning(false);
    }
  };

  const handleClearScanResult = () => {
    setScanResult(null);
  };

  useEffect(() => {
    if (!isDropdownVisible) return;

    const handleResize = () => {
      updateDropdownPosition();
    };

    window.addEventListener("resize", handleResize);
    return () => window.removeEventListener("resize", handleResize);
  }, [isDropdownVisible]);

  useEffect(() => {
    if (searchParams.get("openScanModal") === "true") {
      setShowScanModal(true);
      searchParams.delete("openScanModal");
      setSearchParams(searchParams, { replace: true });
    }
  }, [searchParams, setSearchParams]);

  return (
    <>
      {/* Medusa: barra superior única — navegação à esquerda, marca (início) no centro, busca e
          menu do perfil (com Big Picture e Modo Lite) à direita.
          Também é a área de arrastar a janela (os botões da janela ficam à direita). */}
      <header
        className={cn("header topnav", {
          "topnav--catalogue": isOnCataloguePage,
          "header--dragging-disabled": draggingDisabled,
          "header--is-windows": window.electron.platform === "win32",
          "header--is-darwin": window.electron.platform === "darwin",
        })}
      >
        <section className="topnav__side topnav__side--left">
          <button
            type="button"
            className={cn("topnav__icon-button header__back-button", {
              "header__back-button--enabled": location.key !== "default",
            })}
            onClick={handleBackButtonClick}
            disabled={location.key === "default"}
            title={l("Voltar")}
            aria-label={l("Voltar")}
          >
            <ArrowLeftIcon size={16} />
          </button>

          <nav className="topnav__links" aria-label={l("Navegação principal")} ref={navRef}>
            <span
              className={cn("topnav__indicator", { "topnav__indicator--hidden": !indicator?.visible })}
              style={indicator ? { transform: `translateX(${indicator.left}px)`, width: indicator.width } : undefined}
              aria-hidden="true"
            />
            {PRIMARY_NAV.filter((item) => online || item.path !== "/catalogue").map((item) => (
              <NavLink
                key={item.path}
                to={item.path}
                className={({ isActive }) => cn("topnav__link", { "topnav__link--active": isActive })}
                title={l(item.label)}
              >
                {item.icon}
                <span className="topnav__label">{l(item.label)}</span>
              </NavLink>
            ))}
            <NavLink
              to="/downloads"
              className={({ isActive }) =>
                cn("topnav__link topnav__downloads", {
                  "topnav__link--active": isActive,
                  "topnav__downloads--busy": downloadPercent !== null,
                })
              }
              title={downloadPercent !== null ? l("Baixando: {{percent}}%", { percent: downloadPercent }) : "Downloads"}
            >
              <DownloadIcon size={16} />
              <span className="topnav__label">
                {downloadPercent !== null ? `${downloadPercent}%` : "Downloads"}
              </span>
              {downloadPercent !== null && (
                <span className="topnav__progress" aria-hidden="true">
                  <span style={{ width: `${downloadPercent}%` }} />
                </span>
              )}
            </NavLink>

            <NavLink
              to="/settings"
              className={({ isActive }) => cn("topnav__link", { "topnav__link--active": isActive })}
              title={l("Ajustes")}
            >
              <GearIcon size={16} />
              <span className="topnav__label">{l("Ajustes")}</span>
            </NavLink>
          </nav>

          {title && (location.pathname === "/achievements" || location.pathname.startsWith("/search")) && (
            <span className="topnav__crumb" title={title}>
              {title}
            </span>
          )}
        </section>

        {/* A marca leva ao início (não há mais botão "Início" na navegação). */}
        <button
          type="button"
          className={cn("topnav__brand topnav__brand--banner", { "topnav__brand--active": location.pathname === "/" })}
          onClick={() => navigate("/")}
          title={l("Início")}
          aria-label={l("Ir para o início")}
        >
          <MedusaBanner />
          <span className="topnav__brand-name">Medusa</span>
        </button>

        <section className="topnav__side topnav__side--right">
          {isOnLibraryPage && window.electron.platform === "win32" && (
            <button
              type="button"
              className={cn("topnav__icon-button header__action-button", {
                "header__action-button--scanning": isScanning,
              })}
              onClick={() => setShowScanModal(true)}
              data-tooltip-id={scanButtonTooltipId}
              data-tooltip-content={t("scan_games_tooltip")}
              data-tooltip-place="bottom"
            >
              <SyncIcon size={16} />
            </button>
          )}

          <div
            ref={searchContainerRef}
            className={cn("header__search", {
              "header__search--focused": isFocused,
              "header__search--filled": !!localSearchValue,
            })}
          >
            <button
              type="button"
              className="header__action-button"
              onClick={focusInput}
              title={l("Buscar")}
              aria-label={l("Buscar")}
            >
              <SearchIcon size={14} />
            </button>

            <input
              ref={inputRef}
              type="text"
              name="search"
              autoComplete="off"
              placeholder={isOnLibraryPage ? t("search_library") : l("Buscar jogos")}
              value={localSearchValue}
              className="header__search-input"
              onChange={(event) => handleInputChange(event.target.value)}
              onFocus={handleFocus}
              onBlur={handleBlur}
              onKeyDown={handleKeyDown}
            />

            {localSearchValue && (
              <button
                type="button"
                onMouseDown={handleClearSearchMouseDown}
                onClick={handleClearSearch}
                className="header__action-button"
                aria-label={l("Limpar busca")}
              >
                <XIcon size={14} />
              </button>
            )}
          </div>

          <span className="topnav__divider" aria-hidden="true" />

          <ProfileMenu />
        </section>
      </header>

      {isOnLibraryPage && window.electron.platform === "win32" && (
        <Tooltip id={scanButtonTooltipId} style={{ zIndex: 1 }} />
      )}

      <AutoUpdateSubHeader />

      <SearchDropdown
        visible={
          isDropdownVisible &&
          (localSearchValue.trim().length > 0 ||
            historyItems.length > 0 ||
            suggestions.length > 0 ||
            isLoadingSuggestions)
        }
        position={dropdownPosition}
        historyItems={historyItems}
        suggestions={suggestions}
        isLoadingSuggestions={isLoadingSuggestions}
        onSelectHistory={handleSelectHistory}
        onSelectSuggestion={handleSelectSuggestion}
        onRemoveHistoryItem={handleRemoveHistoryItem}
        onClearHistory={handleClearHistory}
        onClose={handleCloseDropdown}
        activeIndex={activeIndex}
        currentQuery={deferredSearchValue}
        searchContainerRef={searchContainerRef}
      />

      <ScanGamesModal
        visible={showScanModal}
        onClose={() => setShowScanModal(false)}
        isScanning={isScanning}
        scanResult={scanResult}
        onStartScan={handleStartScan}
        onClearResult={handleClearScanResult}
      />
    </>
  );
}
