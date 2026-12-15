import { setHeaderTitle } from "@renderer/features";
import { useAppDispatch } from "@renderer/hooks";
import { useContext, useEffect, useRef, useState } from "react";
import {
  buildGameDetailsPath,
  formatDownloadProgress,
} from "@renderer/helpers";
import { TrophyIcon } from "@renderer/components/icons";
import { gameDetailsContext } from "@renderer/context";
import { Link } from "@renderer/components";
import { AchievementList } from "./achievement-list";
import { AchievementPanel } from "./achievement-panel";
import "./achievements-content.scss";

interface UserInfo {
  totalAchievementCount: number;
  unlockedAchievementCount: number;
}

interface AchievementSummaryProps {
  user: UserInfo;
}

function AchievementSummary({ user }: AchievementSummaryProps) {
  return (
    <div className="achievements-content__user-summary">
      <div className="achievements-content__user-summary__container">
        <div className="achievements-content__user-summary__container__stats">
          <div className="achievements-content__user-summary__container__stats__trophy-count">
            <TrophyIcon size={13} />
            <span>
              {user.unlockedAchievementCount} / {user.totalAchievementCount}
            </span>
          </div>

          <span>
            {formatDownloadProgress(
              user.unlockedAchievementCount / user.totalAchievementCount
            )}
          </span>
        </div>
        <progress
          max={1}
          value={user.unlockedAchievementCount / user.totalAchievementCount}
          className="achievements-content__user-summary__container__stats__progress-bar"
        />
      </div>
    </div>
  );
}

export function AchievementsContent() {
  const heroRef = useRef<HTMLDivElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [isHeaderStuck, setIsHeaderStuck] = useState(false);

  const { gameTitle, objectId, shop, shopDetails, achievements } =
    useContext(gameDetailsContext);

  const dispatch = useAppDispatch();

  // Nem todo jogo tem logo na Steam (o Black Souls, por exemplo, devolve erro): sem isso a
  // página mostrava a imagem quebrada. Se o logo falhar, fica o título em texto.
  const logoUrl = shopDetails?.assets?.logoImageUrl ?? "";
  const [logoFailed, setLogoFailed] = useState(false);
  useEffect(() => setLogoFailed(false), [logoUrl]);

  useEffect(() => {
    dispatch(setHeaderTitle(gameTitle));
  }, [dispatch, gameTitle]);

  const onScroll: React.UIEventHandler<HTMLElement> = (event) => {
    const heroHeight = heroRef.current?.clientHeight ?? 150;

    const scrollY = (event.target as HTMLDivElement).scrollTop;
    if (scrollY >= heroHeight && !isHeaderStuck) {
      setIsHeaderStuck(true);
    }

    if (scrollY <= heroHeight && isHeaderStuck) {
      setIsHeaderStuck(false);
    }
  };

  if (!objectId || !shop || !gameTitle) return null;

  return (
    <div className="achievements-content__achievements-list">
      <img
        src={shopDetails?.assets?.libraryHeroImageUrl ?? ""}
        className="achievements-content__achievements-list__image"
        alt={gameTitle}
      />

      <section
        ref={containerRef}
        onScroll={onScroll}
        className="achievements-content__achievements-list__section"
      >
        <div className="achievements-content__achievements-list__section__container">
          <div
            ref={heroRef}
            className="achievements-content__achievements-list__section__container__hero"
          >
            <div className="achievements-content__achievements-list__section__container__hero__content">
              <Link
                to={buildGameDetailsPath({ shop, objectId, title: gameTitle })}
              >
                {logoUrl && !logoFailed ? (
                  <img
                    src={logoUrl}
                    className="achievements-content__achievements-list__section__container__hero__content__game-logo"
                    alt={gameTitle}
                    onError={() => setLogoFailed(true)}
                  />
                ) : (
                  <span className="achievements-content__achievements-list__section__container__hero__content__game-title">
                    {gameTitle}
                  </span>
                )}
              </Link>
            </div>
          </div>

          <div className="achievements-content__achievements-list__section__container__achievements-summary-wrapper">
            <AchievementSummary
              user={{
                totalAchievementCount: achievements!.length,
                unlockedAchievementCount: achievements!.filter(
                  (achievement) => achievement.unlocked
                ).length,
              }}
            />
          </div>
        </div>

        {/* Pontos só existem no serviço pago do Hydra; sem eles o painel some. */}
        {achievements!.some((achievement) => achievement.points != null) && (
          <AchievementPanel achievements={achievements!} />
        )}
        <AchievementList achievements={achievements!} />
      </section>
    </div>
  );
}
