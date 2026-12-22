import { Badge } from "@renderer/components/badge/badge";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useAppSelector, useLibrary } from "@renderer/hooks";
import { lazy, Suspense, useMemo, useState, useEffect } from "react";
import type { MouseEvent } from "react";
import { Link } from "@renderer/components/link/link";

import "./game-item.scss";
import { useTranslation } from "react-i18next";
import { CatalogueSearchResult } from "@types";
import { GameCoverPlaceholder } from "@renderer/components/game-cover/game-cover-placeholder";
import {
  PlusIcon,
  CheckIcon,
  CheckCircleFillIcon,
  CircleIcon,
} from "@renderer/components/icons";
import cn from "classnames";
import { l, locale, msg } from "@shared/l";

const ProtonDBBadge = lazy(async () => {
  const mod = await import("./protondb-badge");
  return { default: mod.ProtonDBBadge };
});

const MONTHS = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

/** Data de lançamento curta (ex.: "21 mar 2013"); só o ano se a data exata não for conhecida. */
function formatRelease(seconds?: number | null, year?: number | null) {
  if (seconds && Number.isFinite(seconds)) {
    const date = new Date(seconds * 1000);
    if (date.getUTCFullYear() > 1980) {
      return `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]} ${date.getUTCFullYear()}`;
    }
  }
  return year ? String(year) : null;
}

const REVIEW_LABELS: Record<number, string> = {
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

/** Avaliações públicas da Steam no formato da loja (rótulo + % + quantidade). */
function reviewSummary(reviews?: { percent: number; count: number; score: number } | null) {
  if (!reviews || !reviews.count) return null;
  const score = reviews.score || (reviews.percent >= 80 ? 8 : reviews.percent >= 70 ? 6 : reviews.percent >= 40 ? 5 : 3);
  const tone = score >= 7 ? "positive" : score >= 5 ? "mixed" : "negative";
  return {
    label: l(REVIEW_LABELS[score] ?? "Avaliações"),
    percent: Math.round(reviews.percent),
    count: reviews.count.toLocaleString(locale()),
    tone,
  };
}

export interface GameItemProps {
  game: CatalogueSearchResult;
  selectable?: boolean;
  selected?: boolean;
  onToggleSelect?: (game: CatalogueSearchResult) => void;
}

export function GameItem({
  game,
  selectable = false,
  selected = false,
  onToggleSelect,
}: GameItemProps) {
  const { i18n, t } = useTranslation("game_details");

  const language = i18n.language.split("-")[0];

  const { steamGenres } = useAppSelector((state) => state.catalogueSearch);

  const [isAddingToLibrary, setIsAddingToLibrary] = useState(false);

  const [added, setAdded] = useState(false);

  const { library, updateLibrary } = useLibrary();
  const shouldShowProtonFeatures = window.electron.platform === "linux";

  useEffect(() => {
    const exists = library.some(
      (libItem) =>
        libItem.shop === game.shop && libItem.objectId === game.objectId
    );
    setAdded(exists);
  }, [library, game.shop, game.objectId]);

  const addGameToLibrary = async () => {
    if (added || isAddingToLibrary) return;

    setIsAddingToLibrary(true);

    try {
      await window.electron.addGameToLibrary(
        game.shop,
        game.objectId,
        game.title
      );
      updateLibrary();
    } catch (error) {
      console.error(error);
    } finally {
      setIsAddingToLibrary(false);
    }
  };

  const genres = useMemo(() => {
    return game.genres?.map((genre) => {
      const index = steamGenres["en"]?.findIndex(
        (steamGenre) => steamGenre === genre
      );

      if (
        index !== undefined &&
        steamGenres[language] &&
        steamGenres[language][index]
      ) {
        return steamGenres[language][index];
      }

      return genre;
    });
  }, [game.genres, language, steamGenres]);

  // Medusa: tenta as imagens da loja em ordem (cabeçalho → cápsula) e, se nenhuma existir
  // (jogo retirado da loja, sem appid ou sem internet), mostra a capa gerada em vez de "?"/imagem quebrada.
  const imageCandidates = useMemo(
    () =>
      [game.libraryImageUrl, (game as { capsuleImageUrl?: string | null }).capsuleImageUrl]
        .filter((url): url is string => !!url)
        .filter((url, index, list) => list.indexOf(url) === index),
    [game]
  );
  const [imageIndex, setImageIndex] = useState(0);
  useEffect(() => setImageIndex(0), [imageCandidates]);

  const libraryImage = useMemo(() => {
    const src = imageCandidates[imageIndex];
    if (src) {
      // Só há a capa vertical (pôster): inteira sobre ela mesma desfocada, em vez de cortada.
      const poster = !!game.artPoster;
      return (
        <>
          {poster && <img className="poster-backdrop" src={src} alt="" aria-hidden loading="lazy" />}
          <img
            className={`game-item__cover${poster ? " poster-image" : ""}`}
            src={src}
            alt={game.title}
            width={200}
            height={103}
            loading="lazy"
            onError={() => setImageIndex((index) => index + 1)}
          />
        </>
      );
    }

    return (
      <div className="game-item__cover-placeholder">
        <GameCoverPlaceholder
          title={game.title}
          className="game-item__generated-cover"
          fallbackArt={game.fallbackArt}
          genres={game.genres}
        />
      </div>
    );
  }, [imageCandidates, imageIndex, game.title, game.fallbackArt, game.genres, game.artPoster]);

  const rawProtonValue =
    game.tier ??
    game.bestReportedTier ??
    game.protondbSupportBadge ??
    game.protondbSupportBadges?.[0] ??
    null;
  const protonBadgeValue = rawProtonValue?.toLowerCase().trim() ?? null;
  const protonBadge =
    protonBadgeValue &&
    ["borked", "bronze", "silver", "gold", "platinum"].includes(
      protonBadgeValue
    )
      ? protonBadgeValue
      : null;

  const handleContentClick = (event: MouseEvent) => {
    if (!selectable) return;
    event.preventDefault();
    onToggleSelect?.(game);
  };

  const release = formatRelease(game.releaseDate, game.releaseYear);
  const review = reviewSummary(game.reviews);

  return (
    <article className={cn("game-item", { "game-item--selected": selected })}>
      <Link
        to={buildGameDetailsPath(game)}
        className="game-item__content-link"
        onClick={handleContentClick}
      >
        {selectable && (
          <div className="game-item__select-indicator">
            {selected ? (
              <CheckCircleFillIcon size={20} />
            ) : (
              <CircleIcon size={20} />
            )}
          </div>
        )}
        <div className="game-item__cover-wrapper">
          {libraryImage}

          {shouldShowProtonFeatures && protonBadge && (
            <Suspense fallback={null}>
              <ProtonDBBadge badge={protonBadge} />
            </Suspense>
          )}
        </div>

        <div className="game-item__details">
          <span className="game-item__title" title={game.title}>
            {game.title}
          </span>
          {genres && genres.length > 0 ? (
            <span className="game-item__genres">
              {genres.slice(0, 3).map((genre) => (
                <span key={genre} className="game-item__genre">
                  {genre}
                </span>
              ))}
            </span>
          ) : (
            <span className="game-item__genres game-item__genres--empty">
              {t("no_genres", { ns: "catalogue" })}
            </span>
          )}
        </div>

        <div className="game-item__info">
          <span className="game-item__release" title={l("Lançamento")}>
            {release ?? "—"}
          </span>
          {review ? (
            <span
              className={`game-item__review game-item__review--${review.tone}`}
              title={l("{{label}} · {{percent}}% de {{count}} análises na Steam", review)}
            >
              <strong>{review.percent}%</strong>
              <small>{review.label}</small>
            </span>
          ) : (
            <span className="game-item__review game-item__review--none">
              <small>{l("Sem avaliações")}</small>
            </span>
          )}
          <div className="game-item__repackers">
            {game.downloadSources.map((sourceName) => (
              <Badge key={sourceName}>{sourceName}</Badge>
            ))}
          </div>
        </div>
      </Link>
      {!selectable && (
        <button
          type="button"
          className={cn("game-item__plus-wrapper", {
            "game-item__plus-wrapper--added": added,
          })}
          onClick={addGameToLibrary}
          title={added ? t("already_in_library") : t("add_to_library")}
          aria-label={added ? t("already_in_library") : t("add_to_library")}
          disabled={added || isAddingToLibrary}
        >
          {added ? <CheckIcon size={16} /> : <PlusIcon size={16} />}
          <span className="game-item__plus-label">{added ? l("Na biblioteca") : l("Adicionar")}</span>
        </button>
      )}
    </article>
  );
}
