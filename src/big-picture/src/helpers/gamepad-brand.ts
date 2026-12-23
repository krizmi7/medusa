export type GamepadBrand = "xbox" | "playstation" | "nintendo";

const PLAYSTATION_ID =
  /playstation|dualshock|dualsense|sony|\bps[345]\b|vendor:\s*054c/i;
const NINTENDO_ID = /nintendo|switch|joy-?con|\bpro controller|vendor:\s*057e/i;

/** Família do controle pelo nome que o Windows informa; os genéricos usam os botões do Xbox. */
export function getGamepadBrand(id: string): GamepadBrand {
  if (PLAYSTATION_ID.test(id)) return "playstation";
  if (NINTENDO_ID.test(id)) return "nintendo";
  return "xbox";
}
