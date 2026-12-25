import { useDate } from "@renderer/hooks";
import type { AchievementOrigin, UserAchievement } from "@types";
import { useTranslation } from "react-i18next";
import { useMemo, useState } from "react";
import "./achievements.scss";
import "./achievement-list.scss";
import { EyeClosedIcon, SearchIcon } from "@renderer/components/icons";
import { MedalIcon } from "@phosphor-icons/react";
import { AchievementIcon } from "@renderer/components/achievements/achievement-icon";
import { decimal, l, locale, msg } from "@shared/l";

interface AchievementListProps {
  achievements: UserAchievement[];
}

type Filter = "all" | "unlocked" | "locked";
type Sort = "default" | "rarity" | "name";

const RARE_PERCENT = 10;

const rarityLabel = (percent?: number) => {
  if (percent === undefined) return null;
  if (percent < 5) return { text: l("Ultra rara"), className: "achievement-rarity--ultra" };
  if (percent < RARE_PERCENT) return { text: l("Rara"), className: "achievement-rarity--rare" };
  return null;
};

/** De onde veio a prova. Sem etiqueta: registrada antes de a Medusa guardar a origem. */
const ORIGIN: Record<AchievementOrigin, { text: string; hint: string }> = {
  "medusa-local": { text: msg("Local da Medusa"), hint: msg("Comprovada pelo save ou avisada pelo próprio jogo.") },
  goldberg: { text: "Goldberg", hint: msg("Registrada pelo emulador Goldberg. Não vai para a sua conta Steam.") },
  emulador: { text: msg("Emulador"), hint: msg("Lida do arquivo de um emulador. Não vai para a sua conta Steam.") },
  "steam-importado": { text: "Steam", hint: msg("Cópia do que a Steam guarda no PC.") },
};

export function AchievementList({ achievements }: Readonly<AchievementListProps>) {
  const { t } = useTranslation("achievement");
  const { formatDateTime } = useDate();
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<Sort>("default");
  const [query, setQuery] = useState("");

  const unlockedCount = achievements.filter((item) => item.unlocked).length;
  const visible = useMemo(() => {
    const term = query.trim().toLowerCase();
    const list = achievements.filter((item) => {
      if (filter === "unlocked" && !item.unlocked) return false;
      if (filter === "locked" && item.unlocked) return false;
      if (!term) return true;
      return `${item.displayName} ${item.description ?? ""}`.toLowerCase().includes(term);
    });
    if (sort === "rarity") return [...list].sort((a, b) => (a.percent ?? 101) - (b.percent ?? 101));
    if (sort === "name") return [...list].sort((a, b) => a.displayName.localeCompare(b.displayName));
    return list;
  }, [achievements, filter, sort, query]);

  const filters: { id: Filter; label: string }[] = [
    { id: "all", label: l("Todas ({{count}})", { count: achievements.length }) },
    { id: "unlocked", label: l("Desbloqueadas ({{count}})", { count: unlockedCount }) },
    { id: "locked", label: l("Bloqueadas ({{count}})", { count: achievements.length - unlockedCount }) },
  ];

  return (
    <>
      <div className="achievement-toolbar">
        <div className="achievement-toolbar__filters" role="tablist">
          {filters.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={filter === item.id}
              className={`achievement-toolbar__filter ${filter === item.id ? "achievement-toolbar__filter--active" : ""}`}
              onClick={() => setFilter(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>
        <div className="achievement-toolbar__right">
          <label className="achievement-toolbar__search">
            <SearchIcon size={14} />
            <input
              type="search"
              placeholder={l("Procurar conquista")}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
          <select
            className="achievement-toolbar__sort"
            value={sort}
            onChange={(event) => setSort(event.target.value as Sort)}
            aria-label={l("Ordenar")}
          >
            <option value="default">{l("Recentes primeiro")}</option>
            <option value="rarity">{l("Mais raras primeiro")}</option>
            <option value="name">{l("Nome (A–Z)")}</option>
          </select>
        </div>
      </div>

      {visible.length === 0 && <p className="achievement-toolbar__empty">{l("Nenhuma conquista encontrada.")}</p>}

      <ul className="achievements__list">
        {visible.map((achievement) => {
          const rarity = rarityLabel(achievement.percent);
          const hiddenLocked = achievement.hidden && !achievement.unlocked && !achievement.description;
          return (
            <li
              key={achievement.name}
              className={`achievements__item ${achievement.unlocked ? "" : "achievements__item--locked"}`}
            >
              <AchievementIcon
                className="achievements__item-image"
                src={achievement.unlocked ? achievement.icon : achievement.icongray || achievement.icon}
                alt={achievement.displayName}
                locked={!achievement.unlocked}
                size={60}
              />

              <div className="achievements__item-content">
                <h4 className="achievements__item-title">
                  {achievement.hidden && (
                    <span className="achievements__item-hidden-icon" title={t("hidden_achievement_tooltip")}>
                      <EyeClosedIcon size={12} />
                    </span>
                  )}
                  {achievement.displayName}
                  {rarity && <span className={`achievement-rarity ${rarity.className}`}>{rarity.text}</span>}
                </h4>
                <p>
                  {hiddenLocked
                    ? l("Conquista oculta — continue jogando para revelar.")
                    : achievement.description}
                </p>
                {achievement.progress && (
                  <div className="achievement-percent achievement-percent--own">
                    <div className="achievement-percent__track">
                      <div
                        className="achievement-percent__bar"
                        style={{ width: `${(achievement.progress.value / achievement.progress.max) * 100}%` }}
                      />
                    </div>
                    <small>
                      {l("{{done}} de {{total}}", {
                        done: achievement.progress.value.toLocaleString(locale()),
                        total: achievement.progress.max.toLocaleString(locale()),
                      })}
                    </small>
                  </div>
                )}
                {achievement.percent !== undefined && (
                  <div className="achievement-percent" title={l("{{percent}}% dos jogadores", { percent: decimal(achievement.percent) })}>
                    <div className="achievement-percent__track">
                      <div className="achievement-percent__bar" style={{ width: `${Math.min(100, achievement.percent)}%` }} />
                    </div>
                    <small>{l("{{percent}}% dos jogadores", { percent: decimal(achievement.percent) })}</small>
                  </div>
                )}
              </div>

              <div className="achievements__item-meta">
                {achievement.points != undefined && (
                  <div
                    className="achievements__item-points"
                    title={t("achievement_earn_points", { points: achievement.points })}
                  >
                    <MedalIcon weight="fill" className="achievements__item-points-icon" />
                    <p className="achievements__item-points-value">{achievement.points}</p>
                  </div>
                )}
                {achievement.unlocked && achievement.origin && (
                  <small
                    className={`achievement-origin achievement-origin--${achievement.origin}`}
                    title={l(ORIGIN[achievement.origin].hint)}
                  >
                    {l(ORIGIN[achievement.origin].text)}
                  </small>
                )}
                {achievement.unlockTime != null ? (
                  <div
                    className="achievements__item-unlock-time"
                    title={t("unlocked_at", { date: formatDateTime(achievement.unlockTime) })}
                  >
                    <small>{formatDateTime(achievement.unlockTime)}</small>
                  </div>
                ) : (
                  <small className="achievement-locked-label">{l("Bloqueada")}</small>
                )}
              </div>
            </li>
          );
        })}
      </ul>
    </>
  );
}
