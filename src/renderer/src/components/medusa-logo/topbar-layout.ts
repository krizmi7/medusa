/**
 * Barra superior: a Medusa fica sempre no centro da janela, inteira e na altura da barra. Quem cede
 * espaço são os lados, nesta ordem: rótulos dos menus, largura da busca, busca vira só a lupa (abre por
 * cima ao clicar) e, por último, o nome do perfil. As regras de estilo estão em medusa-banner.scss.
 */

/** Proporção do desenho (largura/altura). O SVG é simétrico em volta do ponto entre os olhos. */
const ART_RATIO = 440.4 / 53;
/** Folga mínima entre a Medusa e os dois lados (px). */
const GAP = 12;
const MIN_HEIGHT = 28;
/** Espaço entre os itens da barra (gap + margem da busca). */
const SPACE = 12;
const SEARCH_FULL = 220;
const SEARCH_MIN = 130;
const SEARCH_ICON = 34;

const rects = (parent: Element | null) =>
  Array.from(parent?.children ?? [])
    .map((child) => ({ child, rect: child.getBoundingClientRect() }))
    .filter(({ rect }) => rect.width > 0 && rect.height > 0);

export function layoutTopbar(header: HTMLElement) {
  const left = header.querySelector(".topnav__side--left");
  const right = header.querySelector(".topnav__side--right");
  const bar = header.getBoundingClientRect();
  if (bar.width === 0) return;
  const center = bar.left + bar.width / 2;
  const barHeight = header.clientHeight;
  const half = (barHeight * ART_RATIO) / 2;
  const limitLeft = center - half - GAP;
  const limitRight = center + half + GAP;

  const links = () =>
    Math.max(bar.left, ...rects(left).filter(({ child }) => !child.matches(".topnav__crumb")).map(({ rect }) => rect.right));

  header.dataset.rotulos = "sim";
  if (links() > limitLeft) header.dataset.rotulos = "nao";
  const leftEdge = links();
  header.style.setProperty("--mds-crumb-max", `${Math.max(0, Math.floor(limitLeft - leftEdge - 8))}px`);

  // A borda direita da busca não depende da largura dela (a barra encosta tudo à direita); por isso o
  // cálculo é o mesmo com ela aberta, fechada ou no meio da animação.
  const searchRoom = () => {
    const items = rects(right);
    const at = items.findIndex(({ child }) => child.matches(".header__search"));
    if (at < 0) return { room: SEARCH_FULL, edge: (width: number) => bar.right - width };
    // O que fica à esquerda da busca (botão de procurar jogos, na Biblioteca), com os espaços.
    const before = items.slice(0, at).reduce((sum, { rect }) => sum + rect.width + SPACE, 0);
    const anchor = items[at].rect.right - before;
    return { room: Math.floor(anchor - limitRight), edge: (width: number) => anchor - width };
  };
  header.dataset.perfil = "nome";
  let search = searchRoom();
  if (search.room < SEARCH_ICON) {
    header.dataset.perfil = "foto";
    search = searchRoom();
  }
  const width = search.room >= SEARCH_MIN ? Math.min(SEARCH_FULL, search.room) : SEARCH_ICON;
  header.dataset.busca = width === SEARCH_ICON ? "lupa" : "campo";
  header.style.setProperty("--mds-busca", `${width}px`);

  // Último recurso (janela menor que a mínima, nome enorme): o desenho encolhe, sem sair do centro.
  const room = 2 * (Math.min(center - leftEdge, search.edge(width) - center) - GAP);
  const height = Math.max(MIN_HEIGHT, Math.min(barHeight, Math.floor(room / ART_RATIO)));
  header.style.setProperty("--mds-medusa", `${height}px`);
}
