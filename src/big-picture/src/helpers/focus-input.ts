import { NavigationService } from "../services";

/** Leva o foco a um campo de texto (e abre o teclado na tela quando há controle). */
export function focusTextInput(focusId: string) {
  globalThis.window.requestAnimationFrame(() => {
    NavigationService.getInstance().setFocus(focusId);
    document.getElementById(focusId)?.querySelector("input")?.focus();
  });
}
