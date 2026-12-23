import { useCallback, useEffect } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { focusTextInput } from "../../helpers";
import { CATALOGUE_SEARCH_INPUT_ID } from "../../pages/catalogue/navigation";
import { useGamepad, useNavigationScreenActions } from "../../hooks";
import { NavigationService } from "../../services";
import {
  useNavigationHistoryStore,
  useShellStore,
  useVirtualKeyboardStore,
} from "../../stores";
import { GamepadButtonType } from "../../types";
import {
  BIG_PICTURE_APP_LAYER_ID,
  BIG_PICTURE_TABS,
  getBigPicturePath,
  getBigPictureTabFromPathname,
  normalizeBigPicturePathname,
} from "../navigation";

/** Só a tela principal responde: com janela, menu ou teclado abertos, os atalhos param. */
export const isShellActive = () =>
  NavigationService.getInstance().getActiveLayerId() ===
    BIG_PICTURE_APP_LAYER_ID && !useVirtualKeyboardStore.getState().target;

const isTyping = () =>
  document.activeElement instanceof HTMLInputElement ||
  document.activeElement instanceof HTMLTextAreaElement;

/**
 * Atalhos que valem em todas as telas: trocar de aba (LB/RB), abrir o menu (☰), voltar (B) e
 * buscar (Y). Precisa ser montado antes das telas, para que as ações delas tenham prioridade.
 */
export function ShellActions() {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const { onButtonPressed, isActiveGamepadEvent } = useGamepad();
  const setMenuOpen = useShellStore((state) => state.setMenuOpen);

  const changeTab = useCallback(
    (step: 1 | -1) => {
      if (!isShellActive()) return;

      const active = getBigPictureTabFromPathname(pathname);
      const index = BIG_PICTURE_TABS.findIndex((tab) => tab.key === active);
      const next =
        index === -1
          ? step === 1
            ? 0
            : BIG_PICTURE_TABS.length - 1
          : (index + step + BIG_PICTURE_TABS.length) % BIG_PICTURE_TABS.length;

      navigate(getBigPicturePath(BIG_PICTURE_TABS[next].path));
    },
    [navigate, pathname]
  );

  useEffect(() => {
    const removeLeft = onButtonPressed(
      GamepadButtonType.LEFT_BUMPER,
      (event) => {
        if (isActiveGamepadEvent(event)) changeTab(-1);
      }
    );
    const removeRight = onButtonPressed(
      GamepadButtonType.RIGHT_BUMPER,
      (event) => {
        if (isActiveGamepadEvent(event)) changeTab(1);
      }
    );

    return () => {
      removeLeft();
      removeRight();
    };
  }, [changeTab, isActiveGamepadEvent, onButtonPressed]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.repeat || event.ctrlKey || event.altKey || event.metaKey)
        return;
      if (isTyping()) return;

      const key = event.key.toLowerCase();
      if (key === "q") changeTab(-1);
      else if (key === "e") changeTab(1);
    };

    globalThis.addEventListener("keydown", onKeyDown);
    return () => globalThis.removeEventListener("keydown", onKeyDown);
  }, [changeTab]);

  useNavigationScreenActions({
    press: {
      start: () => {
        if (isShellActive()) setMenuOpen(true);
      },
      y: () => {
        if (!isShellActive()) return;
        if (normalizeBigPicturePathname(pathname) === "/catalogue") {
          focusTextInput(CATALOGUE_SEARCH_INPUT_ID);
          return;
        }
        navigate(getBigPicturePath("/catalogue"), { state: { search: true } });
      },
      b: () => {
        if (!isShellActive()) return;
        if (normalizeBigPicturePathname(pathname) === "/") return;

        if (useNavigationHistoryStore.getState().stack.length > 1) navigate(-1);
        else navigate(getBigPicturePath("/"));
      },
    },
  });

  return null;
}
