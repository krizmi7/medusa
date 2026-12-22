import {
  type ReactNode,
  forwardRef,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useNavigate } from "react-router-dom";
import Skeleton, { SkeletonTheme } from "react-loading-skeleton";

import { Button, GameCard, Hero } from "@renderer/components";
import { GameCoverPlaceholder } from "@renderer/components/game-cover/game-cover-placeholder";
import type { DownloadSource, LibraryGame, ShopAssets } from "@types";
import { levelDBService } from "@renderer/services/leveldb.service";
import { useLibrary } from "@renderer/hooks";
import { useConnectivity } from "@renderer/hooks/use-connectivity";

import {
  ArrowLeftIcon,
  ArrowRightIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  ClockIcon,
  DownloadIcon,
  FlameIcon,
  GraphIcon,
  PlayIcon,
  StackIcon,
  TrophyIcon,
} from "@renderer/components/icons";

import { buildGameDetailsPath } from "@renderer/helpers";
import "./home.scss";
import { decimal, l, ln, msg } from "@shared/l";

/**
 * Página inicial do Medusa: recomendações montadas no próprio PC a partir das fontes
 * instaladas (só aparecem jogos com download), dos gêneros da Steam e da biblioteca do usuário.
 * Topo: destaque + "Continue jogando" + resumo da biblioteca. Abaixo, uma fileira horizontal por
 * critério de recomendação; "Ver mais" abre a lista completa daquele critério em grade.
 * Sem internet vira "modo local": continuar jogando a partir da biblioteca.
 */
type Category = "foryou" | "popular" | "achievements";

/** Cada fileira tem um critério próprio (ver libre/recommend.cjs); a linha sob o título o explica. */
const CATEGORY_ICONS: Record<Category, ReactNode> = {
  foryou: <FlameIcon size={14} />,
  popular: <GraphIcon size={14} />,
  achievements: <TrophyIcon size={14} />,
};

const CATEGORIES: { id: Category; title: string; subtitle: string; empty: string }[] = [
  {
    id: "foryou",
    title: msg("Descobertas para você"),
    subtitle: msg("Parecidos com os jogos que você mais joga — e bem avaliados."),
    empty: msg("Jogue ou adicione alguns jogos à biblioteca para personalizar esta lista."),
  },
  {
    id: "popular",
    title: msg("Populares nas suas fontes"),
    subtitle: msg("Os jogos mais jogados e aprovados na Steam que você pode baixar."),
    empty: msg("As avaliações dos jogos das suas fontes ainda estão sendo carregadas."),
  },
  {
    id: "achievements",
    title: msg("Perfeitos para platinar"),
    subtitle: msg("Platina possível: até a conquista mais rara é desbloqueada por boa parte dos jogadores."),
    empty: msg("Analisando as conquistas dos jogos das suas fontes. Volte em alguns minutos."),
  },
];
const PAGE = 18;
const ALL: Category[] = ["foryou", "popular", "achievements"];
const EMPTY: Record<Category, ShopAssets[]> = { foryou: [], popular: [], achievements: [] };
const FLAGS = (value: boolean): Record<Category, boolean> => ({
  foryou: value,
  popular: value,
  achievements: value,
});

export default function Home() {
  const navigate = useNavigate();
  const online = useConnectivity();
  const { library } = useLibrary();

  const [items, setItems] = useState<Record<Category, ShopAssets[]>>(EMPTY);
  const [hasMore, setHasMore] = useState<Record<Category, boolean>>(FLAGS(true));
  const [loading, setLoading] = useState<Record<Category, boolean>>(FLAGS(true));
  const [expanded, setExpanded] = useState<Category | null>(null);
  const [isLoadingMore, setIsLoadingMore] = useState(false);
  const [sourceCount, setSourceCount] = useState<number | null>(null);
  const [heroKey, setHeroKey] = useState(0);
  const rowRefs = useRef<Partial<Record<Category, HTMLElement | null>>>({});

  const fetchPage = useCallback(async (which: Category, skip: number) => {
    const sources = (await levelDBService.values("downloadSources")) as DownloadSource[];
    setSourceCount(sources.length);
    if (!sources.length) return [];
    return window.electron.hydraApi.get<ShopAssets[]>(`/catalogue/${which}`, {
      params: { take: PAGE, skip },
      needsAuth: false,
    });
  }, []);

  const load = useCallback(
    async (which: Category, { silent = false } = {}) => {
      if (!silent) setLoading((prev) => ({ ...prev, [which]: true }));
      try {
        const page = await fetchPage(which, 0);
        setItems((prev) => ({ ...prev, [which]: page }));
        setHasMore((prev) => ({ ...prev, [which]: page.length === PAGE }));
      } catch {
        setItems((prev) => ({ ...prev, [which]: [] }));
      } finally {
        setLoading((prev) => ({ ...prev, [which]: false }));
      }
    },
    [fetchPage]
  );

  const loadMore = async (which: Category) => {
    setIsLoadingMore(true);
    try {
      const page = await fetchPage(which, items[which].length);
      setItems((prev) => ({ ...prev, [which]: [...prev[which], ...page] }));
      setHasMore((prev) => ({ ...prev, [which]: page.length === PAGE }));
    } finally {
      setIsLoadingMore(false);
    }
  };

  // As três fileiras carregam juntas (cada uma pede só a primeira página).
  useEffect(() => {
    if (online) ALL.forEach((which) => void load(which));
  }, [load, online]);

  // Fonte adicionada/removida/atualizada ou metadados novos: refaz as listas sem piscar a tela.
  useEffect(() => {
    return window.electron.onCatalogueUpdated(() => {
      ALL.forEach((which) => void load(which, { silent: true }));
      setHeroKey((key) => key + 1);
    });
  }, [load]);

  const openGame = (game: ShopAssets) => navigate(buildGameDetailsPath(game));

  // Volta da lista completa ("Ver mais") para as fileiras, já na fileira de onde saiu.
  const backToRows = (which: Category) => {
    setExpanded(null);
    requestAnimationFrame(() =>
      rowRefs.current[which]?.scrollIntoView({ behavior: "smooth", block: "start" })
    );
  };

  const recentlyPlayed = useMemo(
    () =>
      [...library]
        .filter((game) => !game.isDeleted)
        .sort(
          (a, b) =>
            new Date(b.lastTimePlayed ?? 0).getTime() - new Date(a.lastTimePlayed ?? 0).getTime()
        )
        .slice(0, 12),
    [library]
  );

  if (!online) {
    return (
      <OfflineHome
        games={recentlyPlayed}
        onOpen={(game) => navigate(buildGameDetailsPath(game))}
      />
    );
  }

  const expandedCategory = expanded ? CATEGORIES.find((item) => item.id === expanded)! : null;

  return (
    <SkeletonTheme baseColor="#141a18" highlightColor="#1f2925">
      <section className="home__content">
        {/* Topo: destaque à esquerda; continuar jogando e resumo da biblioteca à direita. */}
        <div className="home__bento">
          <div className="home__feature">
            <Hero key={heroKey} />
          </div>

          <aside className="home__side">
            <ContinueCard
              games={recentlyPlayed}
              onOpen={(game) => navigate(buildGameDetailsPath(game))}
            />
            <LibraryStats library={library} onOpen={() => navigate("/library")} />
          </aside>
        </div>

        {sourceCount === 0 ? (
          <div className="home__empty">
            <p className="home__empty-title">{l("Nenhuma fonte instalada")}</p>
            <p className="home__empty-text">
              {l("As recomendações mostram só jogos que você consegue baixar. Adicione uma fonte (por exemplo, um arquivo .json compatível com a Hydra) para começar.")}
            </p>
            <Button onClick={() => navigate("/settings?tab=downloads")}>{l("Adicionar fonte")}</Button>
          </div>
        ) : expandedCategory ? (
          <section className="home__expanded">
            <header className="home-row__header">
              <div className="home-row__heading">
                <button
                  type="button"
                  className="home-row__back"
                  onClick={() => backToRows(expandedCategory.id)}
                  aria-label={l("Voltar às fileiras")}
                  title={l("Voltar")}
                >
                  <ArrowLeftIcon size={16} />
                </button>
                <span className="home-row__icon">{CATEGORY_ICONS[expandedCategory.id]}</span>
                <div>
                  <h2 className="home-row__title">{l(expandedCategory.title)}</h2>
                  <p className="home-row__subtitle">{l(expandedCategory.subtitle)}</p>
                </div>
              </div>
            </header>

            <div className="home__grid">
              {items[expandedCategory.id].map((game) => (
                <GameCard key={game.objectId} game={game} layout="row" onClick={() => openGame(game)} />
              ))}
            </div>

            {hasMore[expandedCategory.id] && items[expandedCategory.id].length > 0 && (
              <div className="home__more">
                <Button
                  theme="outline"
                  onClick={() => void loadMore(expandedCategory.id)}
                  disabled={isLoadingMore}
                >
                  {isLoadingMore ? l("Carregando…") : l("Mostrar mais")}
                </Button>
              </div>
            )}
          </section>
        ) : (
          CATEGORIES.map((item) => (
            <HomeRow
              key={item.id}
              ref={(node) => {
                rowRefs.current[item.id] = node;
              }}
              icon={CATEGORY_ICONS[item.id]}
              title={l(item.title)}
              subtitle={l(item.subtitle)}
              empty={l(item.empty)}
              games={items[item.id]}
              loading={loading[item.id]}
              onOpen={openGame}
              onMore={() => {
                setExpanded(item.id);
                document.getElementById("scrollableDiv")?.scrollTo({ top: 0 });
              }}
            />
          ))
        )}
      </section>
    </SkeletonTheme>
  );
}

/**
 * Fileira horizontal de recomendações: rola com as setas (uma "página" por vez), com indicador de
 * páginas. A rolagem é nativa (scroll-snap), então também funciona com roda do mouse/touchpad.
 */
const HomeRow = forwardRef<
  HTMLElement,
  Readonly<{
    icon: ReactNode;
    title: string;
    subtitle: string;
    empty: string;
    games: ShopAssets[];
    loading: boolean;
    onOpen: (game: ShopAssets) => void;
    onMore: () => void;
  }>
>(function HomeRow({ icon, title, subtitle, empty, games, loading, onOpen, onMore }, ref) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState(0);
  const [pages, setPages] = useState(1);

  const measure = useCallback(() => {
    const track = trackRef.current;
    if (!track) return;
    const total = Math.max(1, Math.ceil((track.scrollWidth - 4) / track.clientWidth));
    setPages(total);
    setPage(Math.min(total - 1, Math.round(track.scrollLeft / track.clientWidth)));
  }, []);

  useEffect(() => {
    measure();
    const track = trackRef.current;
    if (!track) return;
    const observer = new ResizeObserver(measure);
    observer.observe(track);
    return () => observer.disconnect();
  }, [measure, games.length, loading]);

  const go = (direction: number) => {
    const track = trackRef.current;
    if (!track) return;
    track.scrollBy({ left: direction * track.clientWidth, behavior: "smooth" });
  };

  return (
    <section className="home-row" ref={ref}>
      <header className="home-row__header">
        <div className="home-row__heading">
          <span className="home-row__icon">{icon}</span>
          <div>
            <h2 className="home-row__title">{title}</h2>
            <p className="home-row__subtitle">{subtitle}</p>
          </div>
        </div>

        <div className="home-row__controls">
          {games.length > 0 && (
            <button type="button" className="home-row__more" onClick={onMore}>
              {l("Ver mais")}
              <ArrowRightIcon size={14} />
            </button>
          )}
          {pages > 1 && (
            <>
              <button
                type="button"
                className="home-row__arrow"
                onClick={() => go(-1)}
                disabled={page === 0}
                aria-label={l("Anteriores")}
              >
                <ChevronLeftIcon size={16} />
              </button>
              <button
                type="button"
                className="home-row__arrow"
                onClick={() => go(1)}
                disabled={page >= pages - 1}
                aria-label={l("Próximos")}
              >
                <ChevronRightIcon size={16} />
              </button>
            </>
          )}
        </div>
      </header>

      {!loading && games.length === 0 ? (
        <p className="home-row__empty">{empty}</p>
      ) : (
        <div className="home-row__track" ref={trackRef} onScroll={measure}>
          {loading
            ? Array.from({ length: 4 }).map((_, index) => (
                <div key={index} className="home-row__item">
                  <Skeleton className="home-row__skeleton" />
                </div>
              ))
            : games.map((game) => (
                <div key={game.objectId} className="home-row__item">
                  <GameCard game={game} layout="row" onClick={() => onOpen(game)} />
                </div>
              ))}
        </div>
      )}

      {pages > 1 && (
        <div className="home-row__dots" aria-hidden="true">
          {Array.from({ length: pages }).map((_, index) => (
            <span key={index} className={index === page ? "home-row__dot--active" : undefined} />
          ))}
        </div>
      )}
    </section>
  );
});

/** Modo local: atalhos para continuar jogando (imagens do cache local da biblioteca). */
function OfflineHome({
  games,
  onOpen,
}: Readonly<{ games: LibraryGame[]; onOpen: (game: LibraryGame) => void }>) {
  return (
    <section className="home__content home__content--offline">
      <div className="home__offline-header">
        <h2>{l("Continue jogando")}</h2>
        <p>
          {l("Você está sem internet. Tudo o que é local continua aqui: biblioteca, jogos instalados, perfil e conquistas. As recomendações e o catálogo voltam sozinhos com a conexão.")}
        </p>
      </div>

      {games.length ? (
        <section className="home__offline-grid">
          {games.map((game) => (
            <OfflineCover key={game.id} game={game} onOpen={onOpen} />
          ))}
        </section>
      ) : (
        <p className="home__empty-text home__offline-empty">{l("Sua biblioteca está vazia.")}</p>
      )}
    </section>
  );
}

function OfflineCover({
  game,
  onOpen,
}: Readonly<{ game: LibraryGame; onOpen: (game: LibraryGame) => void }>) {
  const [failed, setFailed] = useState(false);
  const src = game.customCoverImageUrl || game.coverImageUrl || game.libraryImageUrl;
  return (
    <button type="button" className="home__offline-card" onClick={() => onOpen(game)}>
      {src && !failed ? (
        <img src={src} alt={game.title} onError={() => setFailed(true)} />
      ) : (
        <GameCoverPlaceholder title={game.title} />
      )}
      <span className="home__offline-card-title">{game.title}</span>
    </button>
  );
}

function formatHours(ms: number) {
  const hours = ms / 3_600_000;
  if (hours < 1) return `${Math.round(ms / 60_000)} min`;
  return `${hours < 10 ? decimal(hours) : Math.round(hours)} h`;
}

function formatLastPlayed(value: Date | string | null) {
  if (!value) return l("Ainda não jogado");
  const days = Math.floor((Date.now() - new Date(value).getTime()) / 86_400_000);
  if (days <= 0) return l("Jogado hoje");
  if (days === 1) return l("Jogado ontem");
  if (days < 30) return l("Jogado há {{count}} dias", { count: days });
  const months = Math.floor(days / 30);
  return months < 12 ? ln(months, "Jogado há {{count}} mês", "Jogado há {{count}} meses") : l("Jogado há mais de um ano");
}

/** Último jogo aberto, com atalhos para os seguintes. */
function ContinueCard({
  games,
  onOpen,
}: Readonly<{ games: LibraryGame[]; onOpen: (game: LibraryGame) => void }>) {
  const played = games.filter((game) => game.lastTimePlayed);
  const [main, ...rest] = played;
  const [failed, setFailed] = useState(false);

  if (!main) {
    return (
      <section className="home-card home-card--continue home-card--empty">
        <span className="home-card__eyebrow">{l("Continue jogando")}</span>
        <p className="home-card__muted">
          {l("Os jogos que você abrir pelo Medusa aparecem aqui, com o tempo de jogo de cada um.")}
        </p>
      </section>
    );
  }

  const art = main.customHeroImageUrl || main.libraryHeroImageUrl || main.customCoverImageUrl || main.coverImageUrl;

  return (
    <section className="home-card home-card--continue">
      {art && !failed && (
        <img className="home-card__art" src={art} alt="" onError={() => setFailed(true)} />
      )}
      <div className="home-card__body">
        <span className="home-card__eyebrow">{l("Continue jogando")}</span>
        <h3 className="home-card__title" title={main.title}>
          {main.title}
        </h3>
        <p className="home-card__meta">
          <ClockIcon size={12} />
          {formatLastPlayed(main.lastTimePlayed)} · {formatHours(main.playTimeInMilliseconds ?? 0)}
        </p>
        <div className="home-card__row">
          <button type="button" className="home-card__play" onClick={() => onOpen(main)}>
            <PlayIcon size={14} />
            {l("Continuar")}
          </button>
          <div className="home-card__recent">
            {rest.slice(0, 3).map((game) => (
              <button
                key={game.id}
                type="button"
                className="home-card__recent-item"
                title={game.title}
                onClick={() => onOpen(game)}
              >
                {game.customIconUrl || game.iconUrl ? (
                  <img src={(game.customIconUrl || game.iconUrl)!} alt={game.title} />
                ) : (
                  <span>{game.title.slice(0, 1)}</span>
                )}
              </button>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}

/** Resumo da biblioteca local: jogos, prontos para jogar e horas jogadas. */
function LibraryStats({
  library,
  onOpen,
}: Readonly<{ library: LibraryGame[]; onOpen: () => void }>) {
  const stats = useMemo(() => {
    const games = library.filter((game) => !game.isDeleted);
    return {
      total: games.length,
      installed: games.filter((game) => game.executablePath).length,
      playtime: games.reduce((sum, game) => sum + (game.playTimeInMilliseconds ?? 0), 0),
    };
  }, [library]);

  return (
    <button type="button" className="home-card home-card--stats" onClick={onOpen} title={l("Abrir biblioteca")}>
      <span className="home-card__eyebrow">{l("Sua biblioteca")}</span>
      <div className="home-card__stats">
        <div>
          <span className="home-card__stat-icon">
            <StackIcon size={14} />
          </span>
          <strong>{stats.total}</strong>
          <small>{l("jogos")}</small>
        </div>
        <div>
          <span className="home-card__stat-icon">
            <DownloadIcon size={14} />
          </span>
          <strong>{stats.installed}</strong>
          <small>{l("prontos")}</small>
        </div>
        <div>
          <span className="home-card__stat-icon">
            <ClockIcon size={14} />
          </span>
          <strong>{formatHours(stats.playtime)}</strong>
          <small>{l("jogadas")}</small>
        </div>
      </div>
    </button>
  );
}
