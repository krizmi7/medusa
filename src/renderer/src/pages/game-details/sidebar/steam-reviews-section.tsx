import { useEffect, useState } from "react";
import { ThumbsupIcon } from "@renderer/components/icons";
import type { GameShop, SteamReviewScore, SteamReviewSummary } from "@types";
import { SidebarSection } from "../sidebar-section/sidebar-section";
import "./steam-reviews-section.scss";
import { useConnectivity } from "@renderer/hooks/use-connectivity";

type Tone = "positive" | "mixed" | "negative" | "neutral";

/** Classificação oficial da Steam (review_score 1–9), como a loja mostra em português. */
const RATINGS: Record<number, { label: string; tone: Tone }> = {
  9: { label: "Extremamente positivas", tone: "positive" },
  8: { label: "Muito positivas", tone: "positive" },
  7: { label: "Positivas", tone: "positive" },
  6: { label: "Ligeiramente positivas", tone: "positive" },
  5: { label: "Neutras", tone: "mixed" },
  4: { label: "Ligeiramente negativas", tone: "negative" },
  3: { label: "Negativas", tone: "negative" },
  2: { label: "Muito negativas", tone: "negative" },
  1: { label: "Extremamente negativas", tone: "negative" },
};

const LANGUAGE_NAMES: Record<string, string> = {
  brazilian: "português (Brasil)",
  portuguese: "português",
  spanish: "espanhol",
  latam: "espanhol (América Latina)",
  french: "francês",
  german: "alemão",
  italian: "italiano",
  russian: "russo",
  japanese: "japonês",
  koreana: "coreano",
  schinese: "chinês simplificado",
  tchinese: "chinês tradicional",
  polish: "polonês",
  turkish: "turco",
};

const numberFormat = new Intl.NumberFormat("pt-BR");

const ratingOf = (score: SteamReviewScore) =>
  RATINGS[score.score] ?? { label: "Poucas análises", tone: "neutral" as Tone };

function ScoreBar({ score }: Readonly<{ score: SteamReviewScore }>) {
  const { tone } = ratingOf(score);
  return (
    <div className="steam-reviews__bar" aria-hidden="true">
      <span
        className={`steam-reviews__bar-fill steam-reviews__bar-fill--${tone}`}
        style={{ width: `${score.positivePercent}%` }}
      />
    </div>
  );
}

/** Busca as avaliações públicas da Steam do jogo (some offline / sem análises). */
function useSteamReviews(objectId: string, shop: GameShop) {
  const [reviews, setReviews] = useState<SteamReviewSummary | null>(null);
  const online = useConnectivity();

  useEffect(() => {
    let cancelled = false;
    setReviews(null);
    if (!online) return;
    window.electron
      .getSteamReviews(objectId, shop)
      .then((data) => {
        if (!cancelled) setReviews(data);
      })
      .catch(() => {
        if (!cancelled) setReviews(null);
      });
    return () => {
      cancelled = true;
    };
  }, [objectId, shop, online]);

  return reviews;
}

export interface SteamReviewsSectionProps {
  objectId: string;
  shop: GameShop;
}

/**
 * Avaliações dos jogadores na Steam (dados públicos da loja). Some sozinha quando o launcher
 * está offline, o jogo não está na Steam ou não tem análises.
 */
export function SteamReviewsSection({ objectId, shop }: Readonly<SteamReviewsSectionProps>) {
  const reviews = useSteamReviews(objectId, shop);

  if (!reviews) return null;

  const { overall, language } = reviews;
  const rating = ratingOf(overall);

  return (
    <SidebarSection title="Avaliações na Steam">
      <div className="steam-reviews">
        <div className="steam-reviews__headline">
          <span className={`steam-reviews__badge steam-reviews__badge--${rating.tone}`}>
            {rating.label}
          </span>
          <span className="steam-reviews__percent">{overall.positivePercent}%</span>
        </div>

        <ScoreBar score={overall} />

        <p className="steam-reviews__caption">
          {overall.positivePercent}% de {numberFormat.format(overall.totalReviews)}{" "}
          {overall.totalReviews === 1 ? "análise positiva" : "análises são positivas"}
        </p>

        {language && language.totalReviews > 0 && (
          <div className="steam-reviews__language">
            <div className="steam-reviews__language-row">
              <span>Em {LANGUAGE_NAMES[language.code] ?? "seu idioma"}</span>
              <span className={`steam-reviews__language-score steam-reviews__language-score--${ratingOf(language).tone}`}>
                {language.positivePercent}%
              </span>
            </div>
            <ScoreBar score={language} />
            <p className="steam-reviews__caption">
              {ratingOf(language).label} · {numberFormat.format(language.totalReviews)}{" "}
              {language.totalReviews === 1 ? "análise" : "análises"}
            </p>
          </div>
        )}
      </div>
    </SidebarSection>
  );
}

/**
 * Avaliação discreta no painel ao lado do vídeo (página do jogo), na mesma linha de ficha que
 * Lançamento/Desenvolvedor: só a classificação geral da Steam e a porcentagem de aprovação.
 * O total de análises fica na dica ao passar o mouse.
 */
export function SteamReviewsInline({ objectId, shop }: Readonly<SteamReviewsSectionProps>) {
  const reviews = useSteamReviews(objectId, shop);
  if (!reviews || reviews.overall.totalReviews <= 0) return null;

  const { overall } = reviews;
  const rating = ratingOf(overall);

  return (
    <div
      className="game-showcase__fact steam-rating-line"
      title={`${overall.positivePercent}% de ${numberFormat.format(overall.totalReviews)} análises na Steam são positivas`}
    >
      <dt>
        <ThumbsupIcon size={14} />
        Avaliações
      </dt>
      <dd>
        <span className={`steam-rating-line__label steam-rating-line__label--${rating.tone}`}>{rating.label}</span>
        <span className="steam-rating-line__percent">({overall.positivePercent}%)</span>
      </dd>
    </div>
  );
}
