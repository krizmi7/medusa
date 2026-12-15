import cn from "classnames";
import medusaArt from "@renderer/assets/medusa-banner.svg?url";
import "./medusa-mark.scss";

/**
 * Selo da Medusa (versão anime aprovada): o recorte dos olhos do mesmo desenho da barra, num
 * quadro escuro com as bordas esfumadas. Fica no início e no fim da barra superior.
 * Usa o mesmo arquivo da Medusa central (um só SVG em cache), só recortado por CSS.
 */
export function MedusaMark({ side, className }: Readonly<{ side: "start" | "end"; className?: string }>) {
  return (
    <span className={cn("medusa-mark", `medusa-mark--${side}`, className)} aria-hidden="true">
      <img src={medusaArt} alt="" draggable={false} className="medusa-mark__art" />
    </span>
  );
}
