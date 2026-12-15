import { useLayoutEffect, useRef } from "react";
import cn from "classnames";
import medusaArt from "@renderer/assets/medusa-banner.svg?url";
import { layoutTopbar } from "./topbar-layout";
import "./medusa-banner.scss";

/**
 * Medusa da barra superior: sempre no centro da janela e inteira; os lados é que se ajustam (ver
 * topbar-layout.ts). Recalcula ao redimensionar, ao trocar de monitor e quando algo muda nos lados.
 */
export function MedusaBanner({ className }: Readonly<{ className?: string }>) {
  const ref = useRef<HTMLSpanElement | null>(null);

  useLayoutEffect(() => {
    const element = ref.current;
    const header = element?.closest<HTMLElement>(".topnav");
    if (!element || !header) return;

    let frame = 0;
    const update = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => layoutTopbar(header));
    };
    // Já no primeiro desenho da tela, para a barra não "pular" ao abrir.
    layoutTopbar(header);

    const observer = new ResizeObserver(update);
    observer.observe(header);
    // Busca que se alarga ao focar, nome do perfil, botão de escanear: qualquer mudança dos lados.
    const watchSides = () => {
      header.querySelectorAll(".topnav__side--left > *, .topnav__side--right > *").forEach((child) => observer.observe(child));
    };
    watchSides();
    const mutations = new MutationObserver(() => {
      watchSides();
      update();
    });
    header.querySelectorAll(".topnav__side--left, .topnav__side--right").forEach((side) => mutations.observe(side, { childList: true }));

    // Troca de monitor ou de escala do Windows: devicePixelRatio muda.
    let dprQuery: MediaQueryList | null = null;
    const onDprChange = () => {
      dprQuery?.removeEventListener("change", onDprChange);
      dprQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      dprQuery.addEventListener("change", onDprChange);
      update();
    };
    onDprChange();
    window.addEventListener("resize", update);

    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      mutations.disconnect();
      dprQuery?.removeEventListener("change", onDprChange);
      window.removeEventListener("resize", update);
    };
  }, []);

  return (
    <span ref={ref} className={cn("medusa-banner", className)} aria-hidden="true">
      <img src={medusaArt} alt="" draggable={false} className="medusa-banner__art" />
    </span>
  );
}
