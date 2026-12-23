import {
  CircleIcon,
  SquareIcon,
  TriangleIcon,
  XIcon,
} from "@phosphor-icons/react";
import { l } from "@shared/l";
import cn from "classnames";
import type { ReactNode } from "react";
import { useButtonGlyphs } from "../../hooks";
import { type ButtonHint, useShellStore } from "../../stores";
import "./styles.scss";

/** Símbolos do PlayStation desenhados: os da fonte saem com tamanhos diferentes. */
const SHAPES: Record<string, ReactNode> = {
  "✕": <XIcon weight="bold" />,
  "○": <CircleIcon weight="bold" />,
  "□": <SquareIcon weight="bold" />,
  "△": <TriangleIcon weight="bold" />,
};

/** Barra de baixo: o que cada botão do controle (ou tecla) faz agora. */
export function HintBar() {
  const { glyphs, isKeyboard } = useButtonGlyphs();
  const hintStack = useShellStore((state) => state.hintStack);
  const isMenuOpen = useShellStore((state) => state.isMenuOpen);
  const setMenuOpen = useShellStore((state) => state.setMenuOpen);
  const fallback: ButtonHint[] = [
    { button: "a", label: l("Selecionar") },
    { button: "b", label: l("Voltar") },
  ];
  const hints = isMenuOpen
    ? fallback
    : (hintStack[hintStack.length - 1]?.hints ?? [
        ...fallback,
        { button: "y" as const, label: l("Buscar") },
      ]);

  return (
    <footer className="hint-bar">
      <button
        type="button"
        className="hint-bar__item hint-bar__menu"
        tabIndex={-1}
        onClick={() => setMenuOpen(!isMenuOpen)}
      >
        <kbd className="hint-bar__key">{glyphs.menu}</kbd>
        {l("Menu")}
      </button>

      <div className="hint-bar__group">
        {hints.map((hint) => (
          <span key={hint.button} className="hint-bar__item">
            <kbd
              className={cn("hint-bar__key", {
                "hint-bar__key--round": !isKeyboard,
                "hint-bar__key--main": hint.button === "a",
              })}
            >
              {SHAPES[glyphs[hint.button]] ?? glyphs[hint.button]}
            </kbd>
            {hint.label}
          </span>
        ))}
      </div>
    </footer>
  );
}
