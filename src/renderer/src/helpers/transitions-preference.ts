/**
 * Preferência "Animações de transição" (Ajustes → Geral → Interface).
 * Fica no armazenamento local do launcher (persiste entre reinícios) e vale na hora: a classe
 * `mds-transitions-off` no <html> desliga as animações de interface e o evento avisa a troca de
 * páginas (page-stage.tsx).
 */
const STORAGE_KEY = "medusa.transitions";
export const TRANSITIONS_EVENT = "medusa-transitions-changed";

export function readTransitionsEnabled(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) !== "off";
  } catch {
    return true;
  }
}

export function applyTransitionsClass(enabled = readTransitionsEnabled()) {
  document.documentElement.classList.toggle("mds-transitions-off", !enabled);
}

export function setTransitionsEnabled(enabled: boolean) {
  try {
    window.localStorage.setItem(STORAGE_KEY, enabled ? "on" : "off");
  } catch {
    // Sem armazenamento: vale só nesta sessão.
  }
  applyTransitionsClass(enabled);
  window.dispatchEvent(new Event(TRANSITIONS_EVENT));
}
