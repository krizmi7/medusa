import { useEffect, useMemo, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import {
  ClockIcon,
  LockIcon,
  PersonIcon,
  SearchIcon,
  StackIcon,
  StarFillIcon,
  TrophyIcon,
  XIcon,
  ZapIcon,
} from "@renderer/components/icons";

import { useAppDispatch, useCollectionSettings, useLibrary } from "@renderer/hooks";
import { setHeaderTitle } from "@renderer/features";
import { buildGameAchievementPath } from "@renderer/helpers";
import type { AchievementOrigin, GameShop, LibraryGame } from "@types";

import { levelProgress } from "../settings/settings-profile";
import "./achievements-stats.scss";
import { decimal, l, ln, locale, msg } from "@shared/l";
import { formatXp } from "@renderer/pages/settings/settings-profile";
import { lx } from "@renderer/lx";

interface OverviewAchievement {
  name: string;
  displayName: string;
  description: string;
  icon: string;
  hidden: boolean;
  percent: number | null;
  tier: string;
  xp: number | null;
  /** "concedido" (já somado ao total), "raridade" (pela % global) ou "estimado" (sem % pública). */
  xpSource?: "concedido" | "raridade" | "estimado";
  unlockTime: number | null;
}

interface OverviewGame {
  key: string;
  shop: GameShop;
  objectId: string;
  title: string;
  iconUrl: string | null;
  total: number;
  unlocked: number;
  /** XP que o jogo já deu ao perfil. */
  xp?: number;
  /** Mais de uma quando o jogo mistura tipos (ex.: Goldberg e cópia da Steam). */
  origins?: AchievementOrigin[];
  achievements: OverviewAchievement[];
}

/** Origem das conquistas (mesmos textos do painel do jogo). */
const ORIGIN_LABEL: Record<AchievementOrigin, { label: string; hint: string }> = {
  "medusa-local": { label: msg("Local da Medusa"), hint: msg("Comprovadas pelo save ou avisadas pelo próprio jogo. Não são da Steam nem do Goldberg.") },
  goldberg: { label: "Goldberg", hint: msg("Gravadas pelo emulador Goldberg/GSE. Não vão para a sua conta Steam.") },
  emulador: { label: msg("Emulador"), hint: msg("Arquivo de conquistas de um emulador. Não vão para a sua conta Steam.") },
  "steam-importado": { label: msg("Steam (cópia local)"), hint: msg("Cópia do que o cliente da Steam guarda no PC.") },
};

interface ProgressionSummary {
  level: number;
  xpInLevel: number;
  xpForNext: number;
  total: number;
  levelStart?: number;
  nextLevelAt?: number;
  achievementXp?: number;
  platinumXp?: number;
  platinums: number;
  platinumGames: { key: string; title: string; xp: number; count: number; at: number }[];
  tiers: Record<string, number>;
}

interface Featured {
  id: string;
  displayName: string;
  description?: string;
  icon: string;
  gameTitle: string;
  unlockTime: number | null;
}

/** Conquista com o jogo a que pertence (para as listas que misturam jogos). */
interface Entry extends OverviewAchievement {
  game: OverviewGame;
}

type Category = "jogos" | "raridade" | "recentes" | "faltando" | "perfil";

const TIERS: { id: string; label: string; color: string; hint: string }[] = [
  { id: "mitica", label: msg("Mítica"), color: "#ff6b9a", hint: msg("menos de 1% dos jogadores") },
  { id: "lendaria", label: msg("Lendária"), color: "#ffbf5c", hint: msg("de 1% a 3%") },
  { id: "epica", label: msg("Épica"), color: "#b88bff", hint: msg("de 3% a 10%") },
  { id: "rara", label: msg("Rara"), color: "#5fb0ff", hint: msg("de 10% a 25%") },
  { id: "incomum", label: msg("Incomum"), color: "#7fd6a8", hint: msg("de 25% a 50%") },
  { id: "comum", label: msg("Comum"), color: "#9fb0aa", hint: msg("mais de 50%") },
  { id: "desconhecida", label: msg("Sem dados"), color: "#6f7d78", hint: msg("sem % pública") },
];
const tierOf = (id: string) => TIERS.find((tier) => tier.id === id) ?? TIERS[TIERS.length - 1];

const percentText = (value: number | null) =>
  value === null ? null : `${value < 1 ? decimal(value) : Math.round(value)}%`;
const dateText = (time: number) =>
  new Date(time).toLocaleDateString(locale(), { day: "numeric", month: "short", year: "numeric" }).replace(/ de /g, " ");
const monthText = (time: number) =>
  new Date(time).toLocaleDateString(locale(), { month: "long", year: "numeric" }).replace(/^\p{L}/u, (c) => c.toUpperCase());
const playtimeText = (ms: number) => {
  const hours = ms / 3_600_000;
  if (hours < 1) return `${Math.round(ms / 60_000)} min`;
  return `${hours < 10 ? decimal(hours) : Math.round(hours)} h`;
};

function AchievementTile({ entry, showGame = true }: Readonly<{ entry: Entry; showGame?: boolean }>) {
  const tier = tierOf(entry.tier);
  const locked = !entry.unlockTime;
  const secret = locked && entry.hidden;
  let detail: string;
  if (entry.unlockTime) detail = dateText(entry.unlockTime);
  else if (secret) detail = l("Detalhes revelados ao desbloquear");
  else detail = entry.description || l("Bloqueada");
  return (
    <div
      className={`ach-tile${locked ? " ach-tile--locked" : ""}`}
      style={{ "--tier": tier.color } as CSSProperties}
      title={secret ? l("Conquista secreta") : entry.description || entry.displayName}
    >
      <span className="ach-tile__icon">
        {secret ? <LockIcon size={18} /> : entry.icon ? <img src={entry.icon} alt="" loading="lazy" /> : <TrophyIcon size={18} />}
      </span>
      <span className="ach-tile__text">
        <strong>{secret ? l("Conquista secreta") : entry.displayName}</strong>
        <small>
          {showGame && <>{entry.game.title} · </>}
          {detail}
        </small>
      </span>
      <span className="ach-tile__meta">
        <i>{l(tier.label)}</i>
        {percentText(entry.percent) && <small>{percentText(entry.percent)}</small>}
        {entry.xp !== null && (
          <small title={entry.xpSource === "estimado" ? l("Sem % pública de jogadores: XP pela mediana do jogo") : undefined}>
            {locked ? "" : "+"}
            {entry.xp} XP{entry.xpSource === "estimado" ? "*" : ""}
          </small>
        )}
      </span>
    </div>
  );
}

/**
 * Conquistas do Medusa, separadas por categoria: por jogo, por raridade, recentes, o que falta e o
 * que aparece no perfil. Os números vêm do PC (esquemas de conquistas, desbloqueios e o livro de XP).
 */
export default function AchievementsStats() {
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const { library } = useLibrary();
  const { getSettings, unlocked: collectionsUnlocked } = useCollectionSettings();

  const [overview, setOverview] = useState<OverviewGame[] | null>(null);
  const [progress, setProgress] = useState<ProgressionSummary | null>(null);
  const [featured, setFeatured] = useState<Featured[]>([]);
  const [category, setCategory] = useState<Category>("jogos");
  const [search, setSearch] = useState("");
  const [lockedLimit, setLockedLimit] = useState(60);

  useEffect(() => {
    dispatch(setHeaderTitle(l("Conquistas")));
    window.electron.hydraApi
      .get<OverviewGame[]>("/local/achievements/overview")
      .then(setOverview)
      .catch(() => setOverview([]));
    window.electron.hydraApi
      .get<ProgressionSummary>("/local/progression")
      .then(setProgress)
      .catch(() => setProgress(null));
    window.electron.hydraApi
      .get<{ featured: Featured[] }>("/local/profile")
      .then((profile) => setFeatured(profile.featured ?? []))
      .catch(() => setFeatured([]));
  }, [dispatch]);

  const libraryByKey = useMemo(
    () => new Map<string, LibraryGame>(library.map((game) => [`${game.shop}:${game.objectId}`, game])),
    [library]
  );

  // Coleções trancadas continuam escondidas (mesma regra da página antiga).
  const games = useMemo(() => {
    return (overview ?? []).filter((game) => {
      const entry = libraryByKey.get(game.key) as (LibraryGame & { collectionId?: string | null }) | undefined;
      if (!entry) return true;
      const ids = Array.isArray(entry.collectionIds) ? entry.collectionIds : entry.collectionId ? [entry.collectionId] : [];
      return collectionsUnlocked || !ids.some((id) => getSettings(id).locked);
    });
  }, [overview, libraryByKey, getSettings, collectionsUnlocked]);

  const entries = useMemo(
    () => games.flatMap((game) => game.achievements.map((item) => ({ ...item, game }) as Entry)),
    [games]
  );
  const query = search.trim().toLowerCase();

  const unlockedEntries = useMemo(
    () => entries.filter((entry) => entry.unlockTime).sort((a, b) => b.unlockTime! - a.unlockTime!),
    [entries]
  );
  const lockedEntries = useMemo(
    () => entries.filter((entry) => !entry.unlockTime).sort((a, b) => (b.percent ?? -1) - (a.percent ?? -1)),
    [entries]
  );

  const filtered = useMemo(() => {
    const matches = (entry: Entry) =>
      !query ||
      entry.game.title.toLowerCase().includes(query) ||
      ((!entry.hidden || !!entry.unlockTime) && entry.displayName.toLowerCase().includes(query));
    return { unlocked: unlockedEntries.filter(matches), locked: lockedEntries.filter(matches) };
  }, [unlockedEntries, lockedEntries, query]);

  const totals = useMemo(() => {
    const total = games.reduce((sum, game) => sum + game.total, 0);
    const done = games.reduce((sum, game) => sum + game.unlocked, 0);
    const rarest = unlockedEntries
      .filter((entry) => entry.percent !== null)
      .sort((a, b) => a.percent! - b.percent!)[0];
    return {
      total,
      done,
      percent: total ? Math.round((done / total) * 100) : 0,
      withProgress: games.filter((game) => game.unlocked > 0).length,
      rarest,
    };
  }, [games, unlockedEntries]);

  const byTier = useMemo(
    () =>
      TIERS.map((tier) => ({
        tier,
        total: entries.filter((entry) => entry.tier === tier.id).length,
        unlocked: filtered.unlocked.filter((entry) => entry.tier === tier.id),
        done: unlockedEntries.filter((entry) => entry.tier === tier.id).length,
      })).filter((group) => group.total > 0),
    [entries, filtered.unlocked, unlockedEntries]
  );

  const recentByMonth = useMemo(() => {
    const groups = new Map<string, Entry[]>();
    for (const entry of filtered.unlocked) {
      const label = monthText(entry.unlockTime!);
      groups.set(label, [...(groups.get(label) ?? []), entry]);
    }
    return [...groups.entries()];
  }, [filtered.unlocked]);

  const visibleGames = games.filter((game) => !query || game.title.toLowerCase().includes(query));

  const openGame = (game: Pick<OverviewGame, "shop" | "objectId" | "title">) =>
    navigate(buildGameAchievementPath({ shop: game.shop, objectId: game.objectId, title: game.title }));

  const categories: { id: Category; label: string; icon: ReactNode; count?: number }[] = [
    { id: "jogos", label: l("Jogos"), icon: <StackIcon size={15} />, count: games.length },
    { id: "raridade", label: l("Raridade"), icon: <ZapIcon size={15} /> },
    { id: "recentes", label: l("Recentes"), icon: <ClockIcon size={15} />, count: unlockedEntries.length },
    { id: "faltando", label: l("Faltando"), icon: <LockIcon size={15} />, count: lockedEntries.length },
    { id: "perfil", label: l("Perfil"), icon: <PersonIcon size={15} /> },
  ];

  const level = progress?.level ?? 0;

  return (
    <div className="achievements-stats ach">
      <header className="ach__hero">
        <div className="ach__hero-main">
          <span className="ach__hero-icon">
            <TrophyIcon size={24} />
          </span>
          <div>
            <h1>{l("Conquistas")}</h1>
            <p>
              {ln(games.length, "{{done}} de {{total}} desbloqueadas em {{count}} jogo", "{{done}} de {{total}} desbloqueadas em {{count}} jogos", {
                done: totals.done,
                total: totals.total,
              })}
            </p>
          </div>
        </div>
        <div className="ach__hero-progress">
          <span className="ach__ring" style={{ "--p": `${totals.percent}` } as CSSProperties}>
            <strong>{totals.percent}%</strong>
          </span>
          {progress && (
            <div className="ach__level">
              <span>
                {lx("Nível {{level}}", { level: <strong>{level}</strong> })}
              </span>
              <span className="ach__level-bar">
                <span style={{ width: `${levelProgress(progress).percent}%` }} />
              </span>
              <small
                title={l("Conquistas {{achievements}} XP + platinas {{platinums}} XP", {
                  achievements: formatXp(progress.achievementXp ?? progress.total),
                  platinums: formatXp(progress.platinumXp ?? 0),
                })}
              >
                {l("{{total}} / {{next}} XP · faltam {{missing}} para o nível {{level}}", {
                  total: formatXp(progress.total),
                  next: formatXp(levelProgress(progress).next),
                  missing: formatXp(levelProgress(progress).missing),
                  level: levelProgress(progress).nextLevel,
                })}
              </small>
            </div>
          )}
        </div>
      </header>

      <div className="ach__stats">
        <div className="ach__stat">
          <TrophyIcon size={18} />
          <strong>
            {totals.done}
            <small> / {totals.total}</small>
          </strong>
          <span>{l("Conquistas")}</span>
        </div>
        <div className="ach__stat">
          <StackIcon size={18} />
          <strong>{totals.withProgress}</strong>
          <span>{l("Jogos com progresso")}</span>
        </div>
        <div className="ach__stat">
          <StarFillIcon size={18} />
          <strong>{progress?.platinums ?? 0}</strong>
          <span>{l("Platinados")}</span>
        </div>
        <div className="ach__stat ach__stat--wide" title={totals.rarest?.description}>
          <ZapIcon size={18} />
          {totals.rarest ? (
            <>
              <strong className="ach__stat-name">{totals.rarest.displayName}</strong>
              <span>
                {l("Mais rara · {{percent}} dos jogadores", { percent: percentText(totals.rarest.percent) })} · {totals.rarest.game.title}
              </span>
            </>
          ) : (
            <>
              <strong>—</strong>
              <span>{l("Mais rara")}</span>
            </>
          )}
        </div>
      </div>

      <div className="ach__toolbar">
        <nav className="ach__tabs" aria-label={l("Categorias de conquistas")}>
          {categories.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`ach__tab${category === item.id ? " ach__tab--active" : ""}`}
              onClick={() => setCategory(item.id)}
            >
              {item.icon}
              {item.label}
              {item.count !== undefined && <span>{item.count}</span>}
            </button>
          ))}
        </nav>
        {category !== "perfil" && (
          <label className="ach__search">
            <SearchIcon size={15} />
            <input
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              placeholder={l("Buscar jogo ou conquista")}
            />
            {search && (
              <button type="button" onClick={() => setSearch("")} aria-label={l("Limpar busca")}>
                <XIcon size={13} />
              </button>
            )}
          </label>
        )}
      </div>

      {overview === null && <p className="ach__empty">{l("Carregando conquistas…")}</p>}

      {overview !== null && games.length === 0 && (
        <div className="ach__empty">
          <TrophyIcon size={26} />
          <strong>{l("Nenhuma conquista ainda")}</strong>
          <span>{l("As conquistas aparecem aqui quando um jogo da biblioteca tiver conquistas registradas.")}</span>
        </div>
      )}

      {games.length > 0 && category === "jogos" && (
        <section className="ach__games">
          {visibleGames.length === 0 && <p className="ach__empty">{l("Nada encontrado.")}</p>}
          {visibleGames.map((game) => {
            const lib = libraryByKey.get(game.key);
            const art = lib?.capsuleImageUrl || lib?.customHeroImageUrl || lib?.libraryHeroImageUrl || lib?.coverImageUrl;
            const percent = game.total ? Math.round((game.unlocked / game.total) * 100) : 0;
            const recent = game.achievements
              .filter((item) => item.unlockTime)
              .sort((a, b) => b.unlockTime! - a.unlockTime!)
              .slice(0, 5);
            const complete = game.total > 0 && game.unlocked === game.total;
            return (
              <button key={game.key} type="button" className="ach-game" onClick={() => openGame(game)}>
                <span className="ach-game__art">
                  {art ? <img src={art} alt="" loading="lazy" /> : <TrophyIcon size={24} />}
                  {complete && (
                    <em>
                      <StarFillIcon size={12} /> {l("Platinado")}
                    </em>
                  )}
                </span>
                <span className="ach-game__body">
                  <strong>{game.title}</strong>
                  {!!game.origins?.length && (
                    <span className="ach-game__origins">
                      {game.origins.map((origin) => (
                        <small key={origin} className="ach-game__origin" title={ORIGIN_LABEL[origin] && l(ORIGIN_LABEL[origin].hint)}>
                          {ORIGIN_LABEL[origin] && l(ORIGIN_LABEL[origin].label)}
                        </small>
                      ))}
                    </span>
                  )}
                  <span className="ach-game__count">
                    {game.unlocked} / {game.total} <small>· {percent}%</small>
                    {!!game.xp && <small> · {formatXp(game.xp)} XP</small>}
                  </span>
                  <span className="ach-game__bar">
                    <span style={{ width: `${percent}%` }} />
                  </span>
                  <span className="ach-game__foot">
                    <span className="ach-game__icons">
                      {recent.map((item) => (
                        <img key={item.name} src={item.icon} alt="" title={item.displayName} loading="lazy" />
                      ))}
                    </span>
                    {lib && <small>{playtimeText(lib.playTimeInMilliseconds ?? 0)}</small>}
                  </span>
                </span>
              </button>
            );
          })}
        </section>
      )}

      {games.length > 0 && category === "raridade" && (
        <section className="ach__groups">
          <div className="ach__tier-overview">
            {byTier.map(({ tier, total, done }) => (
              <span key={tier.id} style={{ "--tier": tier.color } as CSSProperties} title={l(tier.hint)}>
                <i />
                <strong>{l(tier.label)}</strong>
                {done}/{total}
              </span>
            ))}
          </div>
          {byTier
            .filter((group) => group.unlocked.length > 0)
            .map(({ tier, total, unlocked }) => (
              <div key={tier.id} className="ach__group" style={{ "--tier": tier.color } as CSSProperties}>
                <h2>
                  <i />
                  {l(tier.label)}
                  <small>{l(tier.hint)}</small>
                  <span>
                    {l("{{done}} de {{total}}", { done: unlocked.length, total })}
                  </span>
                </h2>
                <div className="ach__tiles">
                  {unlocked.map((entry) => (
                    <AchievementTile key={entry.game.key + entry.name} entry={entry} />
                  ))}
                </div>
              </div>
            ))}
          {byTier.every((group) => group.unlocked.length === 0) && <p className="ach__empty">{l("Nada encontrado.")}</p>}
        </section>
      )}

      {games.length > 0 && category === "recentes" && (
        <section className="ach__groups">
          {recentByMonth.length === 0 && <p className="ach__empty">{l("Nada encontrado.")}</p>}
          {recentByMonth.map(([month, list]) => (
            <div key={month} className="ach__group">
              <h2>
                {month}
                <span>
                  {list.length} {list.length === 1 ? "conquista" : "conquistas"}
                </span>
              </h2>
              <div className="ach__tiles">
                {list.map((entry) => (
                  <AchievementTile key={entry.game.key + entry.name} entry={entry} />
                ))}
              </div>
            </div>
          ))}
        </section>
      )}

      {games.length > 0 && category === "faltando" && (
        <section className="ach__groups">
          <p className="ach__note">{l("Da mais comum para a mais rara — as primeiras costumam ser as mais fáceis de conseguir.")}</p>
          {filtered.locked.length === 0 && <p className="ach__empty">{l("Nada faltando aqui.")}</p>}
          <div className="ach__tiles">
            {filtered.locked.slice(0, lockedLimit).map((entry) => (
              <AchievementTile key={entry.game.key + entry.name} entry={entry} />
            ))}
          </div>
          {filtered.locked.length > lockedLimit && (
            <button type="button" className="ach__more" onClick={() => setLockedLimit((value) => value + 60)}>
              {l("Mostrar mais ({{count}})", { count: filtered.locked.length - lockedLimit })}
            </button>
          )}
        </section>
      )}

      {games.length > 0 && category === "perfil" && (
        <section className="ach__groups">
          <div className="ach__group">
            <h2>
              {l("Vitrine do perfil")}
              <button type="button" className="ach__link" onClick={() => navigate("/profile")}>
                {l("Editar no perfil")}
              </button>
            </h2>
            {featured.length ? (
              <div className="ach__showcase">
                {featured.map((item) => (
                  <span key={item.id} className="ach__showcase-item" title={item.description}>
                    {item.icon ? <img src={item.icon} alt="" /> : <TrophyIcon size={22} />}
                    <strong>{item.displayName}</strong>
                    <small>{item.gameTitle}</small>
                  </span>
                ))}
              </div>
            ) : (
              <p className="ach__note">{l("Nenhuma conquista em destaque. Escolha até 6 em “Editar perfil”.")}</p>
            )}
          </div>

          <div className="ach__group">
            <h2>
              {l("Jogos platinados")}
              <span>{progress?.platinums ?? 0}</span>
            </h2>
            {progress?.platinumGames.length ? (
              <div className="ach__platinums">
                {progress.platinumGames.map((game) => (
                  <span key={game.key}>
                    <StarFillIcon size={14} />
                    <strong>{game.title}</strong>
                    <small>
                      {ln(game.count, "{{count}} conquista", "{{count}} conquistas")} · +{formatXp(game.xp)} XP
                    </small>
                  </span>
                ))}
              </div>
            ) : (
              <p className="ach__note">{l("Desbloqueie todas as conquistas de um jogo para platiná-lo.")}</p>
            )}
          </div>

          {progress && (
            <div className="ach__group">
              <h2>
                {l("Conquistas por raridade (XP)")}
                <span>{l("Nível {{level}}", { level })}</span>
              </h2>
              <div className="ach__tier-overview">
                {TIERS.filter((tier) => progress.tiers[tier.id]).map((tier) => (
                  <span key={tier.id} style={{ "--tier": tier.color } as CSSProperties}>
                    <i />
                    <strong>{l(tier.label)}</strong>
                    {progress.tiers[tier.id]}
                  </span>
                ))}
              </div>
            </div>
          )}
        </section>
      )}
    </div>
  );
}
