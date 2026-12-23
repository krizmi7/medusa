import type { GamepadBrand } from "../helpers/gamepad-brand";
import { getGamepadBrand } from "../helpers/gamepad-brand";
import { useGamepadStore } from "../stores";

export type GlyphButton =
  | "a"
  | "b"
  | "x"
  | "y"
  | "lb"
  | "rb"
  | "lt"
  | "rt"
  | "menu";

type Glyphs = Record<GlyphButton, string>;

const XBOX: Glyphs = {
  a: "A",
  b: "B",
  x: "X",
  y: "Y",
  lb: "LB",
  rb: "RB",
  lt: "LT",
  rt: "RT",
  menu: "☰",
};

const PLAYSTATION: Glyphs = {
  a: "✕",
  b: "○",
  x: "□",
  y: "△",
  lb: "L1",
  rb: "R1",
  lt: "L2",
  rt: "R2",
  menu: "☰",
};

// Pela posição do botão: o de baixo confirma em qualquer controle, e no Nintendo ele é o B.
const NINTENDO: Glyphs = {
  a: "B",
  b: "A",
  x: "Y",
  y: "X",
  lb: "L",
  rb: "R",
  lt: "ZL",
  rt: "ZR",
  menu: "+",
};

const GLYPHS_BY_BRAND: Record<GamepadBrand, Glyphs> = {
  xbox: XBOX,
  playstation: PLAYSTATION,
  nintendo: NINTENDO,
};

const KEYBOARD: Glyphs = {
  a: "Enter",
  b: "Esc",
  x: "X",
  y: "Y",
  lb: "Q",
  rb: "E",
  lt: "Z",
  rt: "C",
  menu: "M",
};

/** Nome de cada botão no controle em uso, ou a tecla quando não há controle. */
export function useButtonGlyphs(): { glyphs: Glyphs; isKeyboard: boolean } {
  const activeIndex = useGamepadStore((state) => state.activeGamepadIndex);
  const gamepads = useGamepadStore((state) => state.connectedGamepads);
  const active =
    gamepads.find((gamepad) => gamepad.index === activeIndex) ?? gamepads[0];

  if (!active) return { glyphs: KEYBOARD, isKeyboard: true };

  return {
    glyphs: GLYPHS_BY_BRAND[getGamepadBrand(active.name)],
    isKeyboard: false,
  };
}
