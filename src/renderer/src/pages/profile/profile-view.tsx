import { useCallback, useEffect, useMemo, useState } from "react";
import type { CSSProperties } from "react";
import { useNavigate } from "react-router-dom";
import { useAppSelector, useLibrary } from "@renderer/hooks";
import { buildGameDetailsPath } from "@renderer/helpers";
import type { LibraryGame } from "@types";
import {
  CheckCircleIcon,
  ChevronRightIcon,
  CloudIcon,
  DownloadIcon,
  PencilIcon,
  PersonIcon,
  TrophyIcon,
  UploadIcon,
} from "@renderer/components/icons";
import { PROFILE_UPDATED_EVENT } from "@renderer/components/sidebar/sidebar-profile";
import {
  EditProfileModal,
  formatDate,
  formatPlaytime,
  formatXp,
  levelProgress,
  TIER_LABELS,
} from "../settings/settings-profile";
import type {
  FeaturedAchievement,
  LibreProfile,
  ProgressionSummary,
  SaveResult,
} from "../settings/settings-profile";
import "./profile-view.scss";
import { l, lmsg, ln, locale } from "@shared/l";

const TIER_COLORS: Record<string, string> = {
  comum: "#9fb0aa",
  incomum: "#7fd6a8",
  rara: "#5fb0ff",
  epica: "#b88bff",
  lendaria: "#ffbf5c",
  mitica: "#ff6b9a",
};

/** Cor do anel do nível muda a cada 10 níveis (como as faixas de nível das lojas de PC). */
const LEVEL_HUES = [158, 196, 268, 32, 340, 222, 96];
const levelHue = (level: number) => LEVEL_HUES[Math.floor(level / 10) % LEVEL_HUES.length];

const lastPlayedText = (value: string | Date | null | undefined) => {
  if (!value) return null;
  const date = new Date(value);
  const days = Math.floor((Date.now() - date.getTime()) / 86_400_000);
  if (days <= 0) return l("jogado hoje");
  if (days === 1) return l("jogado ontem");
  return l("jogado pela última vez em {{data}}", { data: date.toLocaleDateString(locale(), { day: "numeric", month: "short" }) });
};

/** Chave do jogo no banco ("loja:id") — a mesma usada nas conquistas e no jogo da vitrine. */
const keyOf = (game: Pick<LibraryGame, "shop" | "objectId">) => `${game.shop}:${game.objectId}`;

const capsuleOf = (game: LibraryGame) =>
  game.capsuleImageUrl || game.customHeroImageUrl || game.libraryHeroImageUrl || game.coverImageUrl || null;
const heroOf = (game: LibraryGame) =>
  game.customHeroImageUrl || game.libraryHeroImageUrl || game.capsuleImageUrl || game.coverImageUrl || null;

/**
 * Perfil do Medusa no estilo das páginas de perfil das lojas de PC: cabeçalho com avatar, nome,
 * "sobre mim" e nível; vitrines (jogo em destaque e conquistas) e atividade recente à esquerda;
 * status, insígnias e números à direita. Tudo vem do próprio PC (e do Drive, se ligado).
 */
export function ProfileView() {
  const navigate = useNavigate();
  const { library } = useLibrary();
  const gameRunning = useAppSelector((state) => state.gameRunning.gameRunning);
  /** Logo que não carregou (endereço que não existe mais): mostra o nome do jogo no lugar. */
  const [brokenLogo, setBrokenLogo] = useState<string | null>(null);
  const [profile, setProfile] = useState<LibreProfile | null>(null);
  const [driveEnabled, setDriveEnabled] = useState(false);
  const [unlocked, setUnlocked] = useState<FeaturedAchievement[]>([]);
  const [progress, setProgress] = useState<ProgressionSummary | null>(null);
  const [totals, setTotals] = useState<Record<string, number>>({});
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  useEffect(() => {
    const refresh = () =>
      window.electron.hydraApi
        .get<ProgressionSummary>("/local/progression")
        .then(setProgress)
        .catch(() => setProgress(null));
    void refresh();
    const timer = setInterval(refresh, 15_000);
    return () => clearInterval(timer);
  }, []);

  const load = useCallback(async () => {
    const [current, prefs, achievements, perGame] = await Promise.all([
      window.electron.hydraApi.get<LibreProfile>("/local/profile"),
      window.electron.hydraApi.get<{ drive: boolean }>("/local/preferences"),
      window.electron.hydraApi.get<FeaturedAchievement[]>("/local/profile/achievements").catch(() => []),
      window.electron.hydraApi.get<Record<string, number>>("/local/profile/achievement-totals").catch(() => ({})),
    ]);
    setTotals(perGame);
    setProfile(current);
    setDriveEnabled(prefs.drive);
    setUnlocked(achievements);
  }, []);

  useEffect(() => {
    void load().catch((e) => setMessage(String(e)));
  }, [load]);

  const onSaved = (result: SaveResult) => {
    setProfile(result.profile);
    setEditing(false);
    window.dispatchEvent(new Event(PROFILE_UPDATED_EVENT));
    if (result.drive.status === "enviado") setMessage(l("Perfil salvo neste PC e enviado ao Google Drive."));
    else if (result.drive.status === "erro") setMessage(l("Perfil salvo neste PC. Falha ao enviar ao Drive: {{erro}}", { erro: lmsg(result.drive.message ?? "") }));
    else if (result.drive.status === "pendente") setMessage(l("Perfil salvo neste PC. Sem internet agora: será enviado ao Drive quando a conexão voltar."));
    else setMessage(l("Perfil salvo neste PC."));
  };

  const pull = async () => {
    setBusy(true);
    setMessage(l("Procurando o PERFIL no Google Drive…"));
    try {
      const status = await window.electron.hydraApi.post<string>("/local/profile/pull", { data: { force: true } });
      setMessage(
        status === "baixado"
          ? l("Perfil do Google Drive carregado.")
          : status === "enviado"
            ? l("Não havia PERFIL no Drive: o perfil deste PC foi enviado.")
            : l("O perfil já estava em dia.")
      );
      await load();
      window.dispatchEvent(new Event(PROFILE_UPDATED_EVENT));
    } catch (e) {
      setMessage(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const push = async () => {
    setBusy(true);
    setMessage(l("Enviando o PERFIL ao Google Drive…"));
    try {
      onSaved(await window.electron.hydraApi.post<SaveResult>("/local/profile", { data: {} }));
    } catch (e) {
      setMessage(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const games = useMemo(() => library.filter((game) => !game.isDeleted), [library]);
  const totalPlaytime = useMemo(
    () => games.reduce((sum, game) => sum + (game.playTimeInMilliseconds ?? 0), 0),
    [games]
  );
  const recentGames = useMemo(
    () =>
      games
        .filter((game) => game.lastTimePlayed)
        .sort((a, b) => new Date(b.lastTimePlayed!).getTime() - new Date(a.lastTimePlayed!).getTime())
        .slice(0, 3),
    [games]
  );
  const playedLately = useMemo(
    () => games.filter((game) => game.lastTimePlayed && Date.now() - new Date(game.lastTimePlayed).getTime() < 14 * 86_400_000).length,
    [games]
  );
  /** Conquistas desbloqueadas por jogo (id da conquista = "loja:id:nome"). */
  const unlockedByGame = useMemo(() => {
    const map = new Map<string, FeaturedAchievement[]>();
    for (const item of unlocked) {
      const key = item.id.split(":").slice(0, 2).join(":");
      const list = map.get(key) ?? [];
      list.push(item);
      map.set(key, list);
    }
    return map;
  }, [unlocked]);

  const showcaseGame = useMemo(() => {
    const favorite = profile?.favoriteGame ? games.find((game) => keyOf(game) === profile.favoriteGame!.key) : null;
    if (favorite) return { game: favorite, label: l("Jogo em destaque") };
    const most = [...games].sort((a, b) => (b.playTimeInMilliseconds ?? 0) - (a.playTimeInMilliseconds ?? 0))[0];
    return most && (most.playTimeInMilliseconds ?? 0) > 0 ? { game: most, label: l("Mais jogado") } : null;
  }, [profile?.favoriteGame, games]);

  const showcaseLogo = showcaseGame?.game.customLogoImageUrl || showcaseGame?.game.logoImageUrl || null;

  if (!profile) return <p className="mprof__muted">{l("Carregando perfil…")}</p>;

  const synced = driveEnabled && !!profile.syncedAt && profile.syncedAt === profile.updatedAt;
  const shelf = profile.featured.length ? profile.featured : unlocked.slice(0, 6);
  const level = progress?.level ?? 0;
  const achievementsOf = (game: LibraryGame) => {
    const list = unlockedByGame.get(keyOf(game)) ?? [];
    const done = Math.max(game.unlockedAchievementCount ?? 0, list.length);
    const known = Math.max(totals[keyOf(game)] ?? 0, game.achievementCount ?? 0);
    // Sem o total conhecido, mostra só quantas foram desbloqueadas.
    const total = known >= done ? known : 0;
    return { list, done, total };
  };

  const levelStyle = { "--level-hue": String(levelHue(level)) } as CSSProperties;

  return (
    <div className={`mprof${profile.background ? " mprof--has-bg" : ""}${profile.bannerStyle === "escuro" ? " mprof--banner-escuro" : ""}`}>
      {/* Cabeçalho ------------------------------------------------------------------------ */}
      {/* Fundo da página (imagem ou GIF animado), atrás de tudo — separado do banner. */}
      {profile.background && (
        <div className="mprof__page-bg" aria-hidden="true">
          <img src={profile.background} alt="" />
        </div>
      )}

      <header className="mprof__head">
        <div className="mprof__banner" aria-hidden="true">
          {profile.banner ? <img src={profile.banner} alt="" /> : <span className="mprof__banner-empty" />}
        </div>

        <div className="mprof__head-inner">
          <div className={`mprof__avatar${gameRunning ? " mprof__avatar--playing" : ""}`}>
            {profile.avatar ? <img src={profile.avatar} alt="" /> : <PersonIcon size={56} />}
          </div>

          <div className="mprof__identity">
            <h1>{profile.nickname}</h1>
            {gameRunning && (
              <p className="mprof__presence">
                <i aria-hidden="true" />
                {l("Jogando agora")}
                <strong>{gameRunning.title}</strong>
              </p>
            )}
            {profile.bio ? (
              <p className="mprof__bio">{profile.bio}</p>
            ) : (
              <button type="button" className="mprof__bio mprof__bio--empty" onClick={() => setEditing(true)}>
                {l("Escreva algo sobre você…")}
              </button>
            )}
          </div>

          <aside className="mprof__level-box" style={levelStyle}>
            <div className="mprof__level-line">
              <span>{l("Nível")}</span>
              <span className="mprof__level-ring">{level}</span>
            </div>
            {progress && (
              <div
                className="mprof__xp"
                title={l("Conquistas {{achievements}} XP + platinas {{platinums}} XP", {
                  achievements: formatXp(progress.achievementXp ?? progress.total),
                  platinums: formatXp(progress.platinumXp ?? 0),
                })}
              >
                <div className="mprof__xp-bar">
                  <span style={{ width: `${levelProgress(progress).percent}%` }} />
                </div>
                <small>
                  {l("{{total}} / {{next}} XP · faltam {{missing}} para o nível {{level}}", {
                    total: formatXp(progress.total),
                    next: formatXp(levelProgress(progress).next),
                    missing: formatXp(levelProgress(progress).missing),
                    level: levelProgress(progress).nextLevel,
                  })}
                </small>
              </div>
            )}
            <button type="button" className="mprof__edit" onClick={() => setEditing(true)}>
              <PencilIcon size={14} />
              {l("Editar perfil")}
            </button>
          </aside>
        </div>
      </header>

      <div className="mprof__body">
        {/* Coluna principal ------------------------------------------------------------------ */}
        <main className="mprof__main">
          {showcaseGame && (
            <section className="mprof__panel mprof__showcase">
              <h2 className="mprof__panel-title">{showcaseGame.label}</h2>
              <button
                type="button"
                className="mprof__favorite"
                onClick={() => navigate(buildGameDetailsPath(showcaseGame.game))}
              >
                {heroOf(showcaseGame.game) && (
                  <img className="mprof__favorite-art" src={heroOf(showcaseGame.game)!} alt="" loading="lazy" />
                )}
                <span className="mprof__favorite-shade" />
                <span className="mprof__favorite-content">
                  {showcaseLogo && showcaseLogo !== brokenLogo ? (
                    <img
                      className="mprof__favorite-logo"
                      src={showcaseLogo}
                      alt={showcaseGame.game.title}
                      onError={() => setBrokenLogo(showcaseLogo)}
                    />
                  ) : (
                    <strong className="mprof__favorite-title">{showcaseGame.game.title}</strong>
                  )}
                  <span className="mprof__favorite-stats">
                    <span>
                      <strong>{formatPlaytime(showcaseGame.game.playTimeInMilliseconds ?? 0)}</strong>
                      <small>{l("registradas")}</small>
                    </span>
                    {(() => {
                      const { done, total } = achievementsOf(showcaseGame.game);
                      return total > 0 || done > 0 ? (
                        <span>
                          <strong>{total ? `${done}/${total}` : done}</strong>
                          <small>{l("conquistas")}</small>
                        </span>
                      ) : null;
                    })()}
                    {showcaseGame.game.lastTimePlayed && (
                      <span>
                        <strong>{new Date(showcaseGame.game.lastTimePlayed).toLocaleDateString(locale(), { day: "numeric", month: "short" })}</strong>
                        <small>{l("última sessão")}</small>
                      </span>
                    )}
                  </span>
                </span>
              </button>
            </section>
          )}

          <section className="mprof__panel">
            <div className="mprof__panel-head">
              <h2 className="mprof__panel-title">
                {profile.featured.length ? l("Vitrine de conquistas") : l("Conquistas recentes")}
              </h2>
              <button type="button" className="mprof__panel-link" onClick={() => navigate("/achievements-stats")}>
                {l("Ver todas")} <ChevronRightIcon size={14} />
              </button>
            </div>
            <div className="mprof__trophies">
              <div className="mprof__trophy-numbers">
                <span>
                  <strong>{unlocked.length}</strong>
                  <small>{l("Conquistas")}</small>
                </span>
                <span>
                  <strong>{progress?.platinums ?? 0}</strong>
                  <small>{l("Platinados")}</small>
                </span>
              </div>
              {shelf.length ? (
                <div className="mprof__trophy-shelf">
                  {shelf.map((item) => (
                    <span key={item.id} className="mprof__trophy" title={`${item.displayName} — ${item.gameTitle}${item.description ? "\n" + item.description : ""}`}>
                      {item.icon ? <img src={item.icon} alt="" loading="lazy" /> : <TrophyIcon size={22} />}
                    </span>
                  ))}
                </div>
              ) : (
                <p className="mprof__muted">{l("Nenhuma conquista desbloqueada ainda.")}</p>
              )}
            </div>
            {progress && Object.keys(progress.tiers).length > 0 && (
              <div className="mprof__tiers">
                {TIER_LABELS.filter(([id]) => progress.tiers[id]).map(([id, label]) => (
                  <span key={id} style={{ "--tier": TIER_COLORS[id] } as CSSProperties}>
                    <i aria-hidden="true" />
                    {l(label)} <strong>{progress.tiers[id]}</strong>
                  </span>
                ))}
              </div>
            )}
          </section>

          <section className="mprof__panel mprof__activity">
            <div className="mprof__panel-head mprof__panel-head--bar">
              <h2 className="mprof__panel-title">{l("Atividade recente")}</h2>
              <span className="mprof__panel-meta">
                {playedLately
                  ? ln(playedLately, "{{count}} jogo nas últimas 2 semanas", "{{count}} jogos nas últimas 2 semanas")
                  : l("{{tempo}} no total", { tempo: formatPlaytime(totalPlaytime) })}
              </span>
            </div>
            {recentGames.length ? (
              <div className="mprof__activity-list">
                {recentGames.map((game) => {
                  const capsule = capsuleOf(game);
                  const { list, done, total } = achievementsOf(game);
                  return (
                    <article key={game.id} className="mprof__game">
                      <button
                        type="button"
                        className="mprof__game-main"
                        onClick={() => navigate(buildGameDetailsPath(game))}
                      >
                        <span className="mprof__game-capsule">
                          {capsule ? <img src={capsule} alt="" loading="lazy" /> : <span>{game.title.slice(0, 1)}</span>}
                        </span>
                        <span className="mprof__game-title">{game.title}</span>
                        <span className="mprof__game-meta">
                          <span>{l("{{tempo}} registradas", { tempo: formatPlaytime(game.playTimeInMilliseconds ?? 0) })}</span>
                          <span>{lastPlayedText(game.lastTimePlayed)}</span>
                        </span>
                      </button>
                      {(total > 0 || done > 0) && (
                        <div className="mprof__game-achievements">
                          <TrophyIcon size={16} />
                          <div className="mprof__game-progress">
                            <span>{total ? l("{{done}} / {{total}} conquistas", { done, total }) : ln(done, "{{count}} conquista", "{{count}} conquistas")}</span>
                            <span className="mprof__game-bar">
                              <span style={{ width: `${total ? (done / total) * 100 : 100}%` }} />
                            </span>
                          </div>
                          <span className="mprof__game-icons">
                            {list.slice(0, 6).map((item) => (
                              <span key={item.id} title={item.displayName}>
                                {item.icon ? <img src={item.icon} alt="" loading="lazy" /> : <TrophyIcon size={14} />}
                              </span>
                            ))}
                          </span>
                        </div>
                      )}
                    </article>
                  );
                })}
              </div>
            ) : (
              <p className="mprof__muted">{l("Os jogos abertos pelo Medusa aparecem aqui.")}</p>
            )}
            <div className="mprof__activity-foot">
              <button type="button" onClick={() => navigate("/library")}>
                {l("Biblioteca")}
              </button>
              <button type="button" onClick={() => navigate("/achievements-stats")}>
                {l("Conquistas")}
              </button>
            </div>
          </section>
        </main>

        {/* Coluna lateral ---------------------------------------------------------------------- */}
        <aside className="mprof__side">
          <section className={`mprof__side-block mprof__cloud${synced ? " mprof__cloud--ok" : ""}`}>
            {gameRunning && (
              <button
                type="button"
                className="mprof__playing"
                onClick={() => navigate(buildGameDetailsPath({ shop: gameRunning.shop, objectId: gameRunning.objectId, title: gameRunning.title }))}
              >
                {gameRunning.iconUrl && <img src={gameRunning.iconUrl} alt="" />}
                <span>
                  <small>{l("Jogando agora")}</small>
                  {gameRunning.title}
                </span>
              </button>
            )}
            <div className="mprof__cloud-status">
              <span className="mprof__cloud-icon" aria-hidden="true">
                <CloudIcon size={20} />
                {synced && (
                  <span className="mprof__cloud-check">
                    <CheckCircleIcon size={12} />
                  </span>
                )}
              </span>
              <span className="mprof__cloud-text">
                <strong>
                  {!driveEnabled ? l("Só neste PC") : synced ? l("Sincronizado com o Drive") : l("Alterações para enviar")}
                </strong>
                <small>
                  {!driveEnabled
                    ? l("Ative “Salvar no Drive” nos Ajustes")
                    : synced
                      ? formatDate(profile.syncedAt)
                      : l("O perfil ainda não foi enviado ao Google Drive")}
                </small>
              </span>
            </div>
            {driveEnabled && (
              <div className="mprof__cloud-actions">
                <button type="button" disabled={busy} onClick={() => void push()}>
                  <UploadIcon size={14} /> {l("Enviar")}
                </button>
                <button type="button" disabled={busy} onClick={() => void pull()}>
                  <DownloadIcon size={14} /> {l("Baixar")}
                </button>
              </div>
            )}
            {message && (
              <p role="status" className="mprof__muted">
                {message}
              </p>
            )}
          </section>
          <nav className="mprof__side-block mprof__counts" aria-label={l("Resumo")}>
            <button type="button" onClick={() => navigate("/library")}>
              {l("Jogos")} <strong>{games.length}</strong>
            </button>
            <button type="button" onClick={() => navigate("/achievements-stats")}>
              {l("Conquistas")} <strong>{unlocked.length}</strong>
            </button>
            <button
              type="button"
              onClick={() => navigate("/achievements-stats")}
              title={progress?.platinumGames.map((game) => game.title).join(", ") || undefined}
            >
              {l("Platinados")} <strong>{progress?.platinums ?? 0}</strong>
            </button>
            <span>
              {l("Tempo de jogo")} <strong>{formatPlaytime(totalPlaytime)}</strong>
            </span>
            {progress && (
              <span>
                {l("XP total")} <strong>{formatXp(progress.total)}</strong>
              </span>
            )}
          </nav>


        </aside>
      </div>

      <EditProfileModal visible={editing} profile={profile} onClose={() => setEditing(false)} onSaved={onSaved} />
    </div>
  );
}
