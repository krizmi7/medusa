import { Fragment, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Outlet, useLocation } from "react-router-dom";
import {
  BIG_PICTURE_APP_LAYER_ID,
  BIG_PICTURE_CONTENT_REGION_ID,
  BIG_PICTURE_SHELL_REGION_ID,
  BIG_PICTURE_TABS,
  getBigPictureContentEntryRegionIdFromPathname,
  getBigPictureTabFocusId,
  getBigPictureTabFromPathname,
  HintBar,
  normalizeBigPicturePathname,
  QuickMenu,
  ScreenError,
  ShellActions,
  TopBar,
} from "./layout";
import { IS_DESKTOP } from "./constants";
import { useNavigation } from "./hooks";
import {
  NavigationHistoryBridge,
  NavigationLayer,
  NavigationAutoScrollBridge,
  NavigationInputProvider,
  NavigationStateBridge,
  NavigationDiagnostics,
  VerticalFocusGroup,
  BigPictureToastHost,
  VirtualKeyboardProvider,
} from "./components";

import { NavigationService } from "./services";
import { initializeBigPictureDownloadsStore } from "./stores";

import "./styles/globals.scss";

const isTabFocusId = (id: string | null) =>
  BIG_PICTURE_TABS.some(({ key }) => getBigPictureTabFocusId(key) === id);

export default function App() {
  const { pathname, state } = useLocation();
  const opensInSearch = !!(state as { search?: boolean } | null)?.search;
  const { i18n } = useTranslation();
  const { currentFocusId, nodes, regions, setFocus, setFocusRegion } =
    useNavigation();
  const [pendingRouteFocusPathname, setPendingRouteFocusPathname] = useState<
    string | null
  >(pathname);
  // O progresso ao vivo vale para todas as telas, não só para a aba Downloads.
  useEffect(() => {
    if (IS_DESKTOP) initializeBigPictureDownloadsStore();
  }, []);

  useEffect(() => {
    if (!IS_DESKTOP) {
      document.documentElement.style.colorScheme = "dark";
    }
  }, []);

  useEffect(() => {
    // Quem abriu a tela pela busca já está com o cursor no campo.
    setPendingRouteFocusPathname(opensInSearch ? null : pathname);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pathname]);

  useEffect(() => {
    if (pendingRouteFocusPathname !== pathname) return;

    const entryRegionId =
      getBigPictureContentEntryRegionIdFromPathname(pathname);
    if (!entryRegionId) return;

    const hasRegion = regions.some((region) => region.id === entryRegionId);
    if (!hasRegion) return;

    // Nas listas, voltar para a tela devolve o foco ao item de antes.
    const normalized = normalizeBigPicturePathname(pathname);
    const focusedId = setFocusRegion(entryRegionId, "right", {
      preferRememberedFocus:
        normalized === "/" || normalized === "/achievements-stats",
    });

    if (focusedId) {
      setPendingRouteFocusPathname(null);
    }
  }, [nodes, pathname, pendingRouteFocusPathname, regions, setFocusRegion]);

  // Nas abas, o quadrado do foco começa sempre na aba aberta: ao subir do conteúdo, ao trocar de
  // tela e quando o item em foco some (lista carregando). Dali o direcional anda à vontade.
  const lastFocusRef = useRef<{ id: string | null; pathname: string }>({
    id: null,
    pathname,
  });
  useEffect(() => {
    const last = lastFocusRef.current;
    lastFocusRef.current = { id: currentFocusId, pathname };
    if (!isTabFocusId(currentFocusId)) return;

    const isDisplaced = NavigationService.getInstance().hasDisplacedFocus();
    const hasEntered = !isTabFocusId(last.id) || last.pathname !== pathname;
    const activeTab = getBigPictureTabFromPathname(pathname);

    if (activeTab && (isDisplaced || hasEntered)) {
      setFocus(getBigPictureTabFocusId(activeTab));
    }
    // Ninguém escolheu ir para as abas: volta para o conteúdo assim que der.
    if (isDisplaced) setPendingRouteFocusPathname(pathname);
  }, [currentFocusId, nodes, pathname, setFocus]);

  return (
    <Fragment>
      <NavigationStateBridge />
      <NavigationAutoScrollBridge />
      <NavigationHistoryBridge />

      <NavigationInputProvider>
        <div id="big-picture">
          <NavigationLayer
            layerId={BIG_PICTURE_APP_LAYER_ID}
            rootRegionId={BIG_PICTURE_SHELL_REGION_ID}
            initialFocusRegionId={BIG_PICTURE_CONTENT_REGION_ID}
          >
            <ShellActions />

            <VerticalFocusGroup
              regionId={BIG_PICTURE_SHELL_REGION_ID}
              autoScrollMode="auto"
              asChild
            >
              <div className="big-picture__app">
                <TopBar />

                <VerticalFocusGroup
                  regionId={BIG_PICTURE_CONTENT_REGION_ID}
                  autoScrollMode="auto"
                  asChild
                >
                  <div className="big-picture__layout">
                    {/* Trocar o idioma refaz a tela inteira no idioma novo. */}
                    <article
                      key={i18n.language}
                      className="big-picture__content"
                    >
                      <ScreenError key={pathname}>
                        <Outlet />
                      </ScreenError>
                    </article>

                    <VirtualKeyboardProvider />
                  </div>
                </VerticalFocusGroup>

                <HintBar />
              </div>
            </VerticalFocusGroup>
          </NavigationLayer>

          <QuickMenu />
          {import.meta.env.DEV && <NavigationDiagnostics />}
          <BigPictureToastHost />
        </div>
      </NavigationInputProvider>
    </Fragment>
  );
}
