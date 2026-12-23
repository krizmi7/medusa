import { create } from "zustand";

export type HintButton = "a" | "b" | "x" | "y";

export interface ButtonHint {
  button: HintButton;
  label: string;
}

interface ShellState {
  isMenuOpen: boolean;
  /** Dicas pedidas pela tela aberta; a última registrada vale. */
  hintStack: { id: number; hints: ButtonHint[] }[];
  setMenuOpen: (isMenuOpen: boolean) => void;
  setHints: (id: number, hints: ButtonHint[]) => void;
  removeHints: (id: number) => void;
}

/** Moldura do Big Picture: menu rápido e barra de botões. */
export const useShellStore = create<ShellState>((set) => ({
  isMenuOpen: false,
  hintStack: [],
  setMenuOpen: (isMenuOpen) => set({ isMenuOpen }),
  setHints: (id, hints) =>
    set((state) => ({
      hintStack: state.hintStack.some((entry) => entry.id === id)
        ? state.hintStack.map((entry) =>
            entry.id === id ? { id, hints } : entry
          )
        : [...state.hintStack, { id, hints }],
    })),
  removeHints: (id) =>
    set((state) => ({
      hintStack: state.hintStack.filter((entry) => entry.id !== id),
    })),
}));
