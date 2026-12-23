import type { AchievementOrigin, GameShop } from "@types";
import { GameControllerIcon } from "@phosphor-icons/react";
import { l, ln } from "@shared/l";
import cn from "classnames";
import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  AchievementImage,
  FocusItem,
  GameArt,
  HorizontalFocusGroup,
  VerticalFocusGroup,
} from "../../components";
import { IS_DESKTOP } from "../../constants";
import {
  ACHIEVEMENT_ORIGINS,
  getBigPictureGameAchievementsPath,
  getGameBackdropSources,
  getGameThumbnailSources,
  getUnlockText,
} from "../../helpers";
import { useButtonHints, useLibrary, useNavigationActions } from "../../hooks";
import { useNavigationStore } from "../../stores";
import {
  ACHIEVEMENTS_STATS_LIST_REGION_ID,
  ACHIEVEMENTS_STATS_PAGE_REGION_ID,
  getAchievementsStatsRowId,
} from "./navigation";
import "../game-achievements/game-achievements.scss";
import "./achievements-stats.scss";

interface OverviewGame {
  key: string;
  shop: GameShop;
  objectId: string;
  total: number;
  unlocked: number;
  origins?: AchievementOrigin[];
  achievements: {
    name: string;
    displayName: string;
    icon: string;
    unlockTime: number | null;
  }[];
}

const RECENT_COUNT = 4;

/** Todos os jogos com conquistas: a lista à esquerda, o progresso do jogo à direita. */
export default function AchievementsStats() {
  const navigate = useNavigate();
  const { setFocus } = useNavigationActions();
  const { library, updateLibrary } = useLibrary();
  const [overview, setOverview] = useState<Map<string, OverviewGame>>(
    new Map()
  );
  const [isLoaded, setIsLoaded] = useState(false);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const currentFocusId = useNavigationStore((state) => state.currentFocusId);

  useEffect(() => {
    updateLibrary().finally(() => setIsLoaded(true));

    if (!IS_DESKTOP) return;

    globalThis.window.electron.hydraApi
      .get<OverviewGame[]>("/local/achievements/overview")
      .then((games) =>
        setOverview(
          new Map(
            (games ?? []).map((game) => [`${game.shop}:${game.objectId}`, game])
          )
        )
      )
      .catch(() => setOverview(new Map()));
  }, [updateLibrary]);

  const rows = useMemo(
    () =>
      library
        .map((game) => {
          const key = `${game.shop}:${game.objectId}`;
          const info = overview.get(key);

          return {
            key,
            game,
            info,
            total: info?.total || game.achievementCount || 0,
            unlocked: info?.unlocked ?? game.unlockedAchievementCount ?? 0,
          };
        })
        .filter((row) => row.total > 0)
        .sort(
          (a, b) =>
            b.unlocked - a.unlocked || a.game.title.localeCompare(b.game.title)
        ),
    [library, overview]
  );

  useEffect(() => {
    const row = rows.find(
      (item) => getAchievementsStatsRowId(item.key) === currentFocusId
    );
    if (row) setSelectedKey(row.key);
  }, [currentFocusId, rows]);

  const selected = rows.find((row) => row.key === selectedKey) ?? rows[0];
  const recent = useMemo(
    () =>
      (selected?.info?.achievements ?? [])
        .filter((item) => item.unlockTime)
        .sort((a, b) => (b.unlockTime ?? 0) - (a.unlockTime ?? 0))
        .slice(0, RECENT_COUNT),
    [selected]
  );
  const done = rows.reduce((total, row) => total + row.unlocked, 0);

  useButtonHints([
    { button: "a", label: l("Ver conquistas") },
    { button: "b", label: l("Voltar") },
  ]);

  return (
    <HorizontalFocusGroup regionId={ACHIEVEMENTS_STATS_PAGE_REGION_ID} asChild>
      <section className="split-page">
        <div className="split-page__side">
          <div className="split-page__head">
            <strong>
              {ln(
                done,
                "{{count}} conquista desbloqueada",
                "{{count}} conquistas desbloqueadas"
              )}
            </strong>
            <span>{ln(rows.length, "{{count}} jogo", "{{count}} jogos")}</span>
          </div>

          <VerticalFocusGroup
            regionId={ACHIEVEMENTS_STATS_LIST_REGION_ID}
            asChild
          >
            <div className="split-page__list">
              {rows.map((row) => {
                const focusId = getAchievementsStatsRowId(row.key);
                const open = () =>
                  navigate(getBigPictureGameAchievementsPath(row.game));

                return (
                  <FocusItem
                    key={row.key}
                    id={focusId}
                    actions={{ primary: open }}
                    asChild
                  >
                    <button
                      type="button"
                      className="split-row"
                      data-selected={row === selected || undefined}
                      onClick={() => setFocus(focusId)}
                      onDoubleClick={open}
                    >
                      <span className="split-row__art">
                        <GameArt
                          sources={getGameThumbnailSources(row.game)}
                          fallback={<GameControllerIcon />}
                        />
                      </span>
                      <span className="split-row__text">
                        <strong>{row.game.title}</strong>
                        <span className="achievements-row__progress">
                          <span className="achievements-row__track">
                            <span
                              style={{
                                width: `${(row.unlocked / row.total) * 100}%`,
                              }}
                            />
                          </span>
                          <small>
                            {row.unlocked}/{row.total}
                          </small>
                        </span>
                      </span>
                    </button>
                  </FocusItem>
                );
              })}

              {isLoaded && rows.length === 0 && (
                <p className="split-page__nothing">
                  {l("As conquistas dos seus jogos aparecem aqui.")}
                </p>
              )}
            </div>
          </VerticalFocusGroup>
        </div>

        {selected && (
          <article className="split-page__card">
            <div className="split-page__cover">
              <GameArt sources={getGameBackdropSources(selected.game)} />
            </div>
            <div className="split-page__body achievements-card">
              <h1>{selected.game.title}</h1>

              <dl className="split-page__facts">
                <div>
                  <dt>
                    {l("{{done}} de {{total}}", {
                      done: selected.unlocked,
                      total: selected.total,
                    })}
                  </dt>
                  <dd>{l("conquistas")}</dd>
                </div>
                <div>
                  <dt>
                    {Math.floor((selected.unlocked / selected.total) * 100)}%
                  </dt>
                  <dd>{l("completo")}</dd>
                </div>
                {selected.info?.origins?.map((id) => {
                  const origin = ACHIEVEMENT_ORIGINS[id];

                  return (
                    origin && (
                      <div
                        key={id}
                        className={cn(
                          "origin-text",
                          `origin-text--${origin.tone}`
                        )}
                      >
                        <dt>{l(origin.label)}</dt>
                        <dd>{l(origin.hint)}</dd>
                      </div>
                    )
                  );
                })}
              </dl>

              {recent.length > 0 && (
                <ul className="achievements-card__recent">
                  {recent.map((item) => (
                    <li key={item.name}>
                      <AchievementImage src={item.icon} />
                      <span>
                        <strong>{item.displayName}</strong>
                        <small>{getUnlockText(item.unlockTime)}</small>
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </article>
        )}
      </section>
    </HorizontalFocusGroup>
  );
}
