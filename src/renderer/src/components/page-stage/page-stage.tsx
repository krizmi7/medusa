import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  UNSAFE_LocationContext as LocationContext,
  useLocation,
  useNavigationType,
  useOutlet,
  type Location,
} from "react-router-dom";

import {
  TRANSITIONS_EVENT,
  readTransitionsEnabled,
} from "@renderer/helpers/transitions-preference";

import "./page-stage.scss";

/**
 * Transição direcional entre páginas.
 *
 * A ordem segue a barra superior: Início (marca, no centro) → Biblioteca → Catálogo → Conquistas →
 * Downloads → Ajustes → Perfil; páginas "de detalhe" (jogo, conquistas de um jogo, busca) ficam
 * depois de todas. Indo para uma página mais à frente, a atual sai para a esquerda e a nova entra
 * pela direita; voltando, o inverso. Mesma posição (ex.: de um jogo para outro): só esmaece.
 *
 * Enquanto sai, a página anterior continua montada (mesma instância, sem recarregar nada) com a
 * localização congelada, numa camada ao lado da nova (as duas andam juntas, sem sobreposição) e some ao fim (~300 ms).
 */
const ORDER: [prefix: string, rank: number][] = [
  ["/library", 1],
  ["/catalogue", 2],
  ["/achievements-stats", 3],
  ["/downloads", 4],
  ["/settings", 5],
  ["/profile", 6],
  ["/search", 7],
  ["/achievements", 8],
  ["/game/", 9],
];

function rankOf(pathname: string) {
  if (pathname === "/") return 0;
  const hit = ORDER.find(([prefix]) => pathname.startsWith(prefix));
  return hit ? hit[1] : 7;
}

type Direction = "forward" | "back" | "fade";

interface ExitLayer {
  key: string;
  element: ReactNode;
  location: Location;
  direction: Direction;
  scrollTop: number;
}

const DURATION_MS = 300;

export function PageStage({
  scrollRef,
}: Readonly<{ scrollRef: React.RefObject<HTMLElement | null> }>) {
  const location = useLocation();
  const navigationType = useNavigationType();
  const outlet = useOutlet();
  const [enabled, setEnabled] = useState(readTransitionsEnabled);

  const [current, setCurrent] = useState({ path: location.pathname, direction: "fade" as Direction });
  const [exit, setExit] = useState<ExitLayer | null>(null);

  // Última versão renderizada da página atual (para mantê-la viva enquanto sai).
  const lastElement = useRef<ReactNode>(outlet);
  const lastLocation = useRef<Location>(location);

  useEffect(() => {
    const onChange = () => setEnabled(readTransitionsEnabled());
    window.addEventListener(TRANSITIONS_EVENT, onChange);
    return () => window.removeEventListener(TRANSITIONS_EVENT, onChange);
  }, []);

  // Troca de página detectada ainda na renderização: assim a página anterior nunca chega a ser
  // desmontada (o React refaz a renderização com o estado novo antes de aplicar no DOM).
  if (location.pathname !== current.path) {
    const from = rankOf(current.path);
    const to = rankOf(location.pathname);
    const direction: Direction = to > from ? "forward" : to < from ? "back" : "fade";
    setCurrent({ path: location.pathname, direction });
    setExit(
      enabled
        ? {
            key: current.path,
            element: lastElement.current,
            location: lastLocation.current,
            direction,
            scrollTop: scrollRef.current?.scrollTop ?? 0,
          }
        : null
    );
  } else {
    lastElement.current = outlet;
    lastLocation.current = location;
  }

  // Página nova começa do topo antes de ser pintada (a que sai fica parada onde estava).
  useLayoutEffect(() => {
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
  }, [current.path, scrollRef]);

  useEffect(() => {
    if (!exit) return;
    const timer = window.setTimeout(() => setExit(null), DURATION_MS + 40);
    return () => window.clearTimeout(timer);
  }, [exit]);

  const layers: { key: string; element: ReactNode; location: Location; exiting: boolean }[] = [];
  if (exit) layers.push({ key: exit.key, element: exit.element, location: exit.location, exiting: true });
  layers.push({ key: current.path, element: outlet, location, exiting: false });

  const animate = enabled && exit !== null;

  return (
    <>
      {layers.map((layer) => (
        <div
          key={layer.key}
          className={
            layer.exiting
              ? `page-layer page-layer--exit page-layer--exit-${exit!.direction}`
              : `page-layer${animate ? ` page-layer--enter page-layer--enter-${current.direction}` : ""}`
          }
          style={layer.exiting ? { top: 0, height: scrollRef.current?.clientHeight } : undefined}
          aria-hidden={layer.exiting || undefined}
        >
          {/* Mesma estrutura nas duas camadas: a página que sai continua sendo a mesma instância. */}
          <div
            className="page-layer__inner"
            style={layer.exiting ? { marginTop: -exit!.scrollTop } : undefined}
          >
            <LocationContext.Provider value={{ location: layer.location, navigationType }}>
              {layer.element}
            </LocationContext.Provider>
          </div>
        </div>
      ))}
    </>
  );
}
