/**
 * Como mostrar uma imagem no cartão vertical (2:3) da biblioteca, pelo tamanho real dela:
 *  fill  = é uma capa: preenche o cartão (corta no máximo uma beirada);
 *  fit   = vertical, mas de outra proporção: inteira, com ela mesma desfocada atrás;
 *  wide  = larga ou quadrada: inteira, com o nome do jogo embaixo;
 *  icon  = pequena demais para ser capa: fica pequena e nítida, com o nome do jogo.
 */
export type CoverShape = "fill" | "fit" | "wide" | "icon";

export function coverShape(width: number, height: number): CoverShape {
  if (!width || !height) return "fill";
  const ratio = width / height;
  if (Math.max(width, height) <= 256 && ratio > 0.8 && ratio < 1.25) return "icon";
  if (ratio >= 0.6 && ratio <= 0.76) return "fill";
  return ratio < 0.95 ? "fit" : "wide";
}
