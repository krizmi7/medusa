import { sanitizeRichHtml } from "@shared";
import { lazy, Suspense, useContext, useEffect, useState } from "react";
import type {
  HowLongToBeatCategory,
  ProtonDBData,
  SteamAppDetails,
} from "@types";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components/button/button";
import { Link } from "@renderer/components/link/link";

import { gameDetailsContext } from "@renderer/context";
import { useDate } from "@renderer/hooks";
import { HowLongToBeatSection } from "./how-long-to-beat-section";
import { SteamReviewsSection } from "./steam-reviews-section";
import { SidebarSection } from "../sidebar-section/sidebar-section";
import { buildGameAchievementPath } from "@renderer/helpers";
import { AchievementIcon } from "@renderer/components/achievements/achievement-icon";
import { MedalIcon } from "@phosphor-icons/react";
import "./sidebar.scss";
import { GameLanguageSection } from "./game-language-section";

const ProtonDBSection = lazy(async () => {
  const mod = await import("./protondb-section");
  return { default: mod.ProtonDBSection };
});

const protonDBResponseCache = new Map<string, ProtonDBData | null>();
const protonDBInFlightRequests = new Map<
  string,
  Promise<ProtonDBData | null>
>();

const getProtonDBData = (shop: string, objectId: string) => {
  const cacheKey = `${shop}:${objectId}`;

  if (protonDBResponseCache.has(cacheKey)) {
    return Promise.resolve(protonDBResponseCache.get(cacheKey) ?? null);
  }

  const inFlightRequest = protonDBInFlightRequests.get(cacheKey);
  if (inFlightRequest) {
    return inFlightRequest;
  }

  const request = window.electron.hydraApi
    .get<ProtonDBData | null>(`/games/${shop}/${objectId}/protondb`, {
      needsAuth: false,
    })
    .then((protonData) => {
      protonDBResponseCache.set(cacheKey, protonData);
      return protonData;
    })
    .catch(() => null)
    .finally(() => {
      protonDBInFlightRequests.delete(cacheKey);
    });

  protonDBInFlightRequests.set(cacheKey, request);
  return request;
};

export type SidebarPart = "protondb" | "achievements" | "reviews" | "hltb" | "requirements" | "language";
const ALL_PARTS: SidebarPart[] = ["protondb", "achievements", "reviews", "hltb", "requirements", "language"];

/** Cartões laterais da página do jogo. `parts` escolhe quais mostrar (padrão: todos). */
export function Sidebar({ parts = ALL_PARTS }: Readonly<{ parts?: SidebarPart[] }> = {}) {
  const show = (part: SidebarPart) => parts.includes(part);
  const shouldShowProtonFeatures = window.electron.platform === "linux";
  const [howLongToBeat, setHowLongToBeat] = useState<{
    isLoading: boolean;
    data: HowLongToBeatCategory[] | null;
  }>({ isLoading: true, data: null });
  const [protonDB, setProtonDB] = useState<{
    isLoading: boolean;
    data: ProtonDBData | null;
  }>({ isLoading: shouldShowProtonFeatures, data: null });

  const [activeRequirement, setActiveRequirement] =
    useState<keyof SteamAppDetails["pc_requirements"]>("minimum");

  const { gameTitle, shopDetails, objectId, shop, achievements } =
    useContext(gameDetailsContext);

  const { t } = useTranslation("game_details");
  const { formatDateTime } = useDate();

  useEffect(() => {
    if (objectId && parts.includes("hltb")) {
      setHowLongToBeat({ isLoading: true, data: null });

      // Directly fetch from API without checking cache
      window.electron.hydraApi
        .get<HowLongToBeatCategory[] | null>(
          `/games/${shop}/${objectId}/how-long-to-beat`,
          {
            needsAuth: false,
          }
        )
        .then((howLongToBeatData) => {
          setHowLongToBeat({ isLoading: false, data: howLongToBeatData });
        })
        .catch(() => {
          setHowLongToBeat({ isLoading: false, data: null });
        });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [objectId, shop]);

  useEffect(() => {
    if (!shouldShowProtonFeatures || !objectId) {
      setProtonDB({ isLoading: false, data: null });
      return;
    }

    setProtonDB({ isLoading: true, data: null });

    getProtonDBData(shop, objectId)
      .then((protonData) => {
        setProtonDB({ isLoading: false, data: protonData });
      })
      .catch(() => {
        setProtonDB({ isLoading: false, data: null });
      });
  }, [shouldShowProtonFeatures, objectId, shop]);

  return (
    <aside className="content-sidebar">
      {show("protondb") && shouldShowProtonFeatures && (
        <Suspense fallback={null}>
          <ProtonDBSection
            protonDBData={protonDB.data}
            isLoading={protonDB.isLoading}
            objectId={objectId ?? ""}
          />
        </Suspense>
      )}

      {show("achievements") && achievements && achievements.length > 0 && (
        <SidebarSection
          title={t("achievements_count", {
            unlockedCount: achievements.filter((a) => a.unlocked).length,
            achievementsCount: achievements.length,
          })}
        >
          {achievements.some((a) => a.points != null) && (
            <div className="content-sidebar__achievement-points">
              <MedalIcon
                weight="fill"
                className="content-sidebar__achievement-points-icon"
              />
              <span>
                {t("achievement_points_earned", {
                  earned: achievements.reduce(
                    (sum, a) => sum + (a.unlocked ? (a.points ?? 0) : 0),
                    0
                  ),
                  total: achievements.reduce(
                    (sum, a) => sum + (a.points ?? 0),
                    0
                  ),
                })}
              </span>
            </div>
          )}

          <div
            className="libre-achievement-progress"
            title={`${Math.round((achievements.filter((a) => a.unlocked).length / achievements.length) * 100)}%`}
          >
            <div
              className="libre-achievement-progress__bar"
              style={{
                width: `${(achievements.filter((a) => a.unlocked).length / achievements.length) * 100}%`,
              }}
            />
          </div>

          <ul className="list">
            {achievements.slice(0, 4).map((achievement) => (
              <li key={achievement.name}>
                <Link
                  to={buildGameAchievementPath({
                    shop: shop,
                    objectId: objectId!,
                    title: gameTitle,
                  })}
                  className="list__item"
                  title={achievement.description}
                >
                  <AchievementIcon
                    className="list__item-image"
                    src={achievement.unlocked ? achievement.icon : achievement.icongray || achievement.icon}
                    alt={achievement.displayName}
                    locked={!achievement.unlocked}
                    size={54}
                  />
                  <div>
                    <p>{achievement.displayName}</p>
                    <small>
                      {achievement.unlockTime != null &&
                        formatDateTime(achievement.unlockTime)}
                    </small>
                  </div>
                </Link>
              </li>
            ))}

            <Link
              to={buildGameAchievementPath({
                shop: shop,
                objectId: objectId!,
                title: gameTitle,
              })}
            >
              {t("see_all_achievements")}
            </Link>
          </ul>
        </SidebarSection>
      )}

      {/* Avaliações públicas da Steam no lugar das estatísticas do serviço do Hydra. */}
      {show("reviews") && objectId && <SteamReviewsSection objectId={objectId} shop={shop} />}

      {show("hltb") && (
        <HowLongToBeatSection
          howLongToBeatData={howLongToBeat.data}
          isLoading={howLongToBeat.isLoading}
        />
      )}

      {show("requirements") && (
      <SidebarSection title={t("requirements")}>
        <div className="requirement__button-container">
          <Button
            className="requirement__button"
            onClick={() => setActiveRequirement("minimum")}
            theme={activeRequirement === "minimum" ? "primary" : "outline"}
          >
            {t("minimum")}
          </Button>

          <Button
            className="requirement__button"
            onClick={() => setActiveRequirement("recommended")}
            theme={activeRequirement === "recommended" ? "primary" : "outline"}
          >
            {t("recommended")}
          </Button>
        </div>

        <div
          className="requirement__details"
          dangerouslySetInnerHTML={{
            __html:
              sanitizeRichHtml(shopDetails?.pc_requirements?.[activeRequirement]) ||
              t(`no_${activeRequirement}_requirements`, {
                gameTitle,
              }),
          }}
        />
      </SidebarSection>
      )}

      {show("language") && <GameLanguageSection />}
    </aside>
  );
}
