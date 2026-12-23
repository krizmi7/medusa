import { msg } from "@shared/l";

/** Notas da Steam (1 a 9). O texto é da Medusa: não depende do idioma em que a nota foi baixada. */
export const REVIEW_LABELS: Record<number, string> = {
  9: msg("Extremamente positivas"),
  8: msg("Muito positivas"),
  7: msg("Positivas"),
  6: msg("Ligeiramente positivas"),
  5: msg("Neutras"),
  4: msg("Ligeiramente negativas"),
  3: msg("Negativas"),
  2: msg("Muito negativas"),
  1: msg("Extremamente negativas"),
};
