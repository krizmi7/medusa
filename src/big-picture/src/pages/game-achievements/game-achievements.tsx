import type { GameShop, UserAchievement } from "@types";
import { l } from "@shared/l";
import cn from "classnames";
import { useMemo } from "react";
import { useParams } from "react-router-dom";
import {
  AchievementImage,
  FocusItem,
  GameArt,
  HorizontalFocusGroup,
  VerticalFocusGroup,
} from "../../components";
import {
  GAME_ACHIEVEMENTS_LIST_REGION_ID,
  GAME_ACHIEVEMENTS_PAGE_REGION_ID,
  getAchievementRowId,
} from "../../components/pages/game-achievements";
import {
  ACHIEVEMENT_ORIGINS,
  getPercentText,
  getRarityText,
  getUnlockText,
  isSecret,
  getGameBackdropSources,
  sortAchievements,
} from "../../helpers";
import {
  useButtonHints,
  useGameDetails,
  useNavigationActions,
} from "../../hooks";
import { useNavigationStore } from "../../stores";
import "./game-achievements.scss";

const getDescription = (achievement: UserAchievement) =>
  isSecret(achievement)
    ? l("Conquista oculta. Continue jogando para revelar.")
    : achievement.description;

/** Conquistas de um jogo: lista à esquerda, a escolhida à direita. */
export default function GameAchievements() {
  const { shop, objectId } = useParams<{ shop: GameShop; objectId: string }>();
  const { setFocus } = useNavigationActions();
  const { shopDetails, game, achievements, isLoading } = useGameDetails(
    objectId!,
    shop!
  );
  const currentFocusId = useNavigationStore((state) => state.currentFocusId);
  const sorted = useMemo(() => sortAchievements(achievements), [achievements]);
  const selected =
    sorted.find((item) => getAchievementRowId(item.name) === currentFocusId) ??
    sorted[0];
  const unlocked = sorted.filter((item) => item.unlocked).length;
  const title = game?.title ?? shopDetails?.assets?.title ?? "";
  const covers = [
    ...new Set([
      ...getGameBackdropSources(game ?? {}),
      ...getGameBackdropSources(shopDetails?.assets ?? {}),
    ]),
  ];
  const origin = selected?.origin && ACHIEVEMENT_ORIGINS[selected.origin];
  const percent = getPercentText(selected?.percent);
  const unlockText = getUnlockText(selected?.unlockTime);

  useButtonHints([{ button: "b", label: l("Voltar") }]);

  return (
    <HorizontalFocusGroup regionId={GAME_ACHIEVEMENTS_PAGE_REGION_ID} asChild>
      <section className="split-page">
        <div className="split-page__side">
          <div className="split-page__head">
            <strong>{title}</strong>
            {sorted.length > 0 && (
              <span>
                {l("{{done}} de {{total}}", {
                  done: unlocked,
                  total: sorted.length,
                })}
              </span>
            )}
            <div className="split-page__bar">
              <div
                style={{
                  width: `${sorted.length ? (unlocked / sorted.length) * 100 : 0}%`,
                }}
              />
            </div>
          </div>

          <VerticalFocusGroup
            regionId={GAME_ACHIEVEMENTS_LIST_REGION_ID}
            asChild
          >
            <div className="split-page__list">
              {sorted.map((achievement) => {
                const focusId = getAchievementRowId(achievement.name);

                return (
                  <FocusItem
                    key={achievement.name}
                    id={focusId}
                    actions={{ primary: "off" }}
                    asChild
                  >
                    <button
                      type="button"
                      className="split-row"
                      data-selected={achievement === selected || undefined}
                      onClick={() => setFocus(focusId)}
                    >
                      <AchievementImage
                        src={
                          achievement.unlocked
                            ? achievement.icon
                            : achievement.icongray || achievement.icon
                        }
                        locked={!achievement.unlocked}
                      />
                      <span className="split-row__text">
                        <strong>{achievement.displayName}</strong>
                        <small>
                          {achievement.unlocked
                            ? getRarityText(achievement.percent) ||
                              l("Desbloqueada")
                            : achievement.progress
                              ? l("{{done}} de {{total}}", {
                                  done: achievement.progress.value,
                                  total: achievement.progress.max,
                                })
                              : l("Bloqueada")}
                        </small>
                      </span>
                    </button>
                  </FocusItem>
                );
              })}

              {!isLoading && sorted.length === 0 && (
                <p className="split-page__nothing">
                  {l("Este jogo não tem conquistas conhecidas.")}
                </p>
              )}
            </div>
          </VerticalFocusGroup>
        </div>

        {selected && (
          <article className="split-page__card">
            <div className="split-page__cover">
              <GameArt sources={covers} />
            </div>
            <div className="split-page__body">
              <AchievementImage
                className="split-page__icon"
                src={
                  selected.unlocked
                    ? selected.icon
                    : selected.icongray || selected.icon
                }
                locked={!selected.unlocked}
              />
              <h1>{selected.displayName}</h1>
              {getDescription(selected) && <p>{getDescription(selected)}</p>}

              <dl className="split-page__facts">
                <div>
                  <dt>
                    {selected.unlocked
                      ? unlockText || l("Desbloqueada")
                      : l("Bloqueada")}
                  </dt>
                  <dd>
                    {selected.unlocked
                      ? unlockText
                        ? l("desbloqueada")
                        : l("sem data registrada")
                      : l("ainda não conquistada")}
                  </dd>
                </div>
                {percent && (
                  <div>
                    <dt>{percent}</dt>
                    <dd>{l("dos jogadores têm")}</dd>
                  </div>
                )}
                {selected.unlocked && origin && (
                  <div
                    className={cn("origin-text", `origin-text--${origin.tone}`)}
                  >
                    <dt>{l(origin.label)}</dt>
                    <dd>{l(origin.hint)}</dd>
                  </div>
                )}
              </dl>
            </div>
          </article>
        )}
      </section>
    </HorizontalFocusGroup>
  );
}
