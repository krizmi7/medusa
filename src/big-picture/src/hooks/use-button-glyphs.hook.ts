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

const PLAYSTATION_NAME =
  /playstation|dualshock|dualsense|sony|054c|\bps[345]\b/i;

/** Nome de cada botão no controle em uso, ou a tecla quando não há controle. */
export function useButtonGlyphs(): { glyphs: Glyphs; isKeyboard: boolean } {
  const activeIndex = useGamepadStore((state) => state.activeGamepadIndex);
  const gamepads = useGamepadStore((state) => state.connectedGamepads);
  const hasGamepad = useGamepadStore((state) => state.hasGamepadConnected);

  if (!hasGamepad) return { glyphs: KEYBOARD, isKeyboard: true };

  const active =
    gamepads.find((gamepad) => gamepad.index === activeIndex) ?? gamepads[0];
  const isPlayStation =
    !!active && PLAYSTATION_NAME.test(`${active.layout} ${active.name}`);

  return { glyphs: isPlayStation ? PLAYSTATION : XBOX, isKeyboard: false };
}
