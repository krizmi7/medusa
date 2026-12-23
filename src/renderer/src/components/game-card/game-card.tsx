import type { ShopAssets } from "@types";
import { useState } from "react";
import { ThumbsupIcon } from "@renderer/components/icons";
import { Badge } from "../badge/badge";
import { GameCoverPlaceholder } from "../game-cover/game-cover-placeholder";

import "./game-card.scss";
import { l, locale } from "@shared/l";
import { REVIEW_LABELS } from "@renderer/review-labels";

export interface GameCardProps
  extends React.DetailedHTMLProps<
    React.ButtonHTMLAttributes<HTMLButtonElement>,
    HTMLButtonElement
  > {
  game: ShopAssets;
  /** "row": imagem à esquerda e informações à direita (fileiras horizontais do Início). */
  layout?: "stack" | "row";
}

type Tone = "positive" | "mixed" | "negative";
const toneOf = (score?: number | null): Tone =>
  !score || score >= 6 ? "positive" : score === 5 ? "mixed" : "negative";

const formatPercent = (value: number) =>
  `${value.toLocaleString(locale(), { maximumFractionDigits: value < 10 ? 1 : 0 })}%`;

/**
 * Card de jogo da página inicial (identidade do Medusa).
 *
 * Imagem: cápsula principal da loja (616x353) numa moldura com a MESMA proporção — nada de esticar
 * nem cortar o logo do jogo. Sem cápsula, usa o cabeçalho (460x215, quase a mesma proporção) e,
 * sem nenhuma imagem, uma capa gerada com as iniciais. Os textos ficam abaixo da imagem, não por cima.
 */
export function GameCard({ game, layout = "stack", ...props }: GameCardProps) {
  const sources = [game.capsuleImageUrl, game.libraryImageUrl].filter(
    (url): url is string => !!url
  );
  const [index, setIndex] = useState(0);
  const [loaded, setLoaded] = useState(false);

  // Jogo/imagens trocados: recomeça já na renderização. (Antes era num useEffect, que roda depois
  // de montar — com a capa em cache, o "load" chegava antes e o efeito apagava o "carregado",
  // deixando o cartão sem imagem ao voltar para o Início.)
  const sourceKey = `${game.objectId}|${game.capsuleImageUrl ?? ""}|${game.libraryImageUrl ?? ""}`;
  const [currentKey, setCurrentKey] = useState(sourceKey);
  if (currentKey !== sourceKey) {
    setCurrentKey(sourceKey);
    setIndex(0);
    setLoaded(false);
  }

  const image = sources[index];
  const downloadSources = game.downloadSources ?? [];
  const meta = [...(game.tags ?? []).slice(0, 2), game.releaseYear ? String(game.releaseYear) : null].filter(Boolean);

  return (
    <button {...props} type="button" className={`game-card${layout === "row" ? " game-card--row" : ""}`}>
      <div className="game-card__media">
        {image && game.artPoster && (
          <img key={"bg:" + image} className="poster-backdrop" src={image} alt="" aria-hidden decoding="async" />
        )}
        {image ? (
          <img
            key={image}
            src={image}
            alt={game.title}
            className={`game-card__image${loaded ? " game-card__image--loaded" : ""}${game.artPoster ? " poster-image" : ""}`}
            // Fileiras do Início: carga direta (poucas imagens, quase sempre em cache). Com "lazy", o
            // Chromium às vezes não carregava as capas quando a página entrava com transição.
            loading={layout === "row" ? "eager" : "lazy"}
            decoding="async"
            draggable={false}
            // Imagem que já estava pronta (cache) ao entrar no DOM também conta como carregada.
            ref={(element) => {
              if (element?.complete && element.naturalWidth > 0) setLoaded(true);
            }}
            onLoad={() => setLoaded(true)}
            onError={() => setIndex((current) => current + 1)}
          />
        ) : (
          <GameCoverPlaceholder
            title={game.title}
            className="game-card__placeholder"
            fallbackArt={game.fallbackArt}
            genres={game.tags}
          />
        )}

        {layout === "stack" && typeof game.reviewPercent === "number" && (
          <span
            className={`game-card__score game-card__score--${toneOf(game.reviewScore)}`}
            title={l(REVIEW_LABELS[game.reviewScore ?? 0] ?? "Avaliações na Steam")}
          >
            {game.reviewPercent}%
          </span>
        )}
      </div>

      <div className="game-card__body">
        <p className="game-card__title" title={game.title}>
          {game.title}
        </p>

        {typeof game.platinumAchievementCount === "number" ? (
          <p
            className="game-card__achievements"
            title={l("Conquistas da Steam · % de jogadores que têm a conquista mais rara")}
          >
            <strong>🏆 {game.platinumAchievementCount}</strong>
            {typeof game.platinumRarestPercent === "number" && (
              <span>· {l("a mais rara: {{percent}}", { percent: formatPercent(game.platinumRarestPercent) })}</span>
            )}
          </p>
        ) : (
          meta.length > 0 && <p className="game-card__meta">{meta.join(" · ")}</p>
        )}

        {downloadSources.length > 0 ? (
          <ul className="game-card__sources">
            {downloadSources.slice(0, 2).map((sourceName) => (
              <li key={sourceName}>
                <Badge>{sourceName}</Badge>
              </li>
            ))}
            {downloadSources.length > 2 && (
              <li className="game-card__more">+{downloadSources.length - 2}</li>
            )}
          </ul>
        ) : (
          <p className="game-card__no-sources">{l("Sem download nas suas fontes")}</p>
        )}
        {layout === "row" && typeof game.reviewPercent === "number" && (
          <p
            className={`game-card__rating game-card__rating--${toneOf(game.reviewScore)}`}
            title={l(REVIEW_LABELS[game.reviewScore ?? 0] ?? "Avaliações na Steam")}
          >
            <ThumbsupIcon size={12} />
            {game.reviewPercent}%
          </p>
        )}
      </div>
    </button>
  );
}
