import { useEffect, useState } from "react";
import { ThumbsupIcon } from "@renderer/components/icons";
import type { GameShop, SteamReviewScore, SteamReviewSummary } from "@types";
import { SidebarSection } from "../sidebar-section/sidebar-section";
import "./steam-reviews-section.scss";
import { useConnectivity } from "@renderer/hooks/use-connectivity";
import { l, ln, locale, msg } from "@shared/l";

type Tone = "positive" | "mixed" | "negative" | "neutral";

/** Classificação oficial da Steam (review_score 1–9), como a loja mostra em português. */
const RATINGS: Record<number, { label: string; tone: Tone }> = {
  9: { label: msg("Extremamente positivas"), tone: "positive" },
  8: { label: msg("Muito positivas"), tone: "positive" },
  7: { label: msg("Positivas"), tone: "positive" },
  6: { label: msg("Ligeiramente positivas"), tone: "positive" },
  5: { label: msg("Neutras"), tone: "mixed" },
  4: { label: msg("Ligeiramente negativas"), tone: "negative" },
  3: { label: msg("Negativas"), tone: "negative" },
  2: { label: msg("Muito negativas"), tone: "negative" },
  1: { label: msg("Extremamente negativas"), tone: "negative" },
};

const LANGUAGE_NAMES: Record<string, string> = {
  brazilian: msg("português (Brasil)"),
  portuguese: msg("português"),
  spanish: msg("espanhol"),
  latam: msg("espanhol (América Latina)"),
  french: msg("francês"),
  german: msg("alemão"),
  italian: msg("italiano"),
  russian: msg("russo"),
  japanese: msg("japonês"),
  koreana: msg("coreano"),
  schinese: msg("chinês simplificado"),
  tchinese: msg("chinês tradicional"),
  polish: msg("polonês"),
  turkish: msg("turco"),
};

const numberFormat = { format: (value: number) => value.toLocaleString(locale()) };

const ratingOf = (score: SteamReviewScore) => {
  const rating = RATINGS[score.score] ?? { label: msg("Poucas análises"), tone: "neutral" as Tone };
  return { ...rating, label: l(rating.label) };
};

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
    <SidebarSection title={l("Avaliações na Steam")}>
      <div className="steam-reviews">
        <div className="steam-reviews__headline">
          <span className={`steam-reviews__badge steam-reviews__badge--${rating.tone}`}>
            {rating.label}
          </span>
          <span className="steam-reviews__percent">{overall.positivePercent}%</span>
        </div>

        <ScoreBar score={overall} />

        <p className="steam-reviews__caption">
          {ln(overall.totalReviews, "{{percent}}% de {{count}} análise positiva", "{{percent}}% de {{count}} análises são positivas", {
            percent: overall.positivePercent,
          })}
        </p>

        {language && language.totalReviews > 0 && (
          <div className="steam-reviews__language">
            <div className="steam-reviews__language-row">
              <span>{l("Em {{idioma}}", { idioma: l(LANGUAGE_NAMES[language.code] ?? "seu idioma") })}</span>
              <span className={`steam-reviews__language-score steam-reviews__language-score--${ratingOf(language).tone}`}>
                {language.positivePercent}%
              </span>
            </div>
            <ScoreBar score={language} />
            <p className="steam-reviews__caption">
              {ratingOf(language).label} · {ln(language.totalReviews, "{{count}} análise", "{{count}} análises")}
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
      title={l("{{percent}}% de {{count}} análises na Steam são positivas", {
        percent: overall.positivePercent,
        count: numberFormat.format(overall.totalReviews),
      })}
    >
      <dt>
        <ThumbsupIcon size={14} />
        {l("Avaliações")}
      </dt>
      <dd>
        <span className={`steam-rating-line__label steam-rating-line__label--${rating.tone}`}>{rating.label}</span>
        <span className="steam-rating-line__percent">({overall.positivePercent}%)</span>
      </dd>
    </div>
  );
}
