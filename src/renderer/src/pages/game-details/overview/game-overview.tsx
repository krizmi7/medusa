import { sanitizeRichHtml } from "@shared";
import { SteamReviewsInline } from "../sidebar/steam-reviews-section";
import { type ReactNode, useContext, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ArchiveIcon,
  CalendarIcon,
  ChevronDownIcon,
  ChevronUpIcon,
  ClockIcon,
  HistoryIcon,
  OrganizationIcon,
  ToolsIcon,
  TrophyIcon,
} from "@renderer/components/icons";
import { gameDetailsContext } from "@renderer/context";
import { useDriveSituation, useToast, type DriveSituation } from "@renderer/hooks";
import { Link } from "@renderer/components/link/link";
import { AchievementIcon } from "@renderer/components/achievements/achievement-icon";
import { buildGameAchievementPath } from "@renderer/helpers";
import { GallerySlider } from "../gallery-slider/gallery-slider";
import "./game-overview.scss";
import { l, lmsg, ln, msg } from "@shared/l";

/**
 * Medusa — página do jogo, organizada como uma biblioteca/loja de PC:
 *  - barra de jogar com tempo de jogo e última sessão (GamePlayStats);
 *  - vitrine: capturas à esquerda; à direita, cápsula do jogo, resumo, ficha e gêneros;
 *  - descrição completa recolhível, avaliações e requisitos;
 *  - coluna lateral: conquistas, salvar na nuvem e os cartões de duração/idiomas.
 */

function formatPlaytime(ms: number) {
  const minutes = Math.round(ms / 60_000);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest ? `${hours} h ${rest} min` : `${hours} h`;
}

function formatRelative(value: string | Date | null | undefined) {
  if (!value) return null;
  const diff = Date.now() - new Date(value).getTime();
  const minutes = Math.round(diff / 60_000);
  if (minutes < 60) return minutes <= 1 ? l("agora há pouco") : l("há {{count}} min", { count: minutes });
  const hours = Math.round(minutes / 60);
  if (hours < 24) return l("há {{count}} h", { count: hours });
  const days = Math.round(hours / 24);
  if (days < 30) return days === 1 ? l("ontem") : l("há {{count}} dias", { count: days });
  const months = Math.round(days / 30);
  return months < 12 ? ln(months, "há {{count}} mês", "há {{count}} meses") : l("há mais de um ano");
}

const genreName = (genre: unknown) =>
  (genre as { description?: string; name?: string })?.description ?? (genre as { name?: string })?.name ?? "";

/** Tempo de jogo e última sessão, na própria barra de jogar. */
export function GamePlayStats() {
  const { game } = useContext(gameDetailsContext);
  if (!game) return null;
  const playtime = game.playTimeInMilliseconds ?? 0;
  const last = formatRelative(game.lastTimePlayed);
  return (
    <div className="game-playstats">
      <div className="game-playstats__item">
        <ClockIcon size={16} />
        <span>
          <small>{l("Tempo de jogo")}</small>
          <strong>{playtime > 0 ? formatPlaytime(playtime) : l("Nunca jogado")}</strong>
        </span>
      </div>
      {last && (
        <div className="game-playstats__item">
          <HistoryIcon size={16} />
          <span>
            <small>{l("Última sessão")}</small>
            <strong>{last}</strong>
          </span>
        </div>
      )}
    </div>
  );
}

/** Vitrine: capturas + painel com cápsula, resumo, ficha técnica e gêneros. */
export function GameShowcase() {
  const { shopDetails, game, shop, objectId } = useContext(gameDetailsContext);
  const [capsuleFailed, setCapsuleFailed] = useState(false);

  // Cápsula horizontal do jogo (a mesma imagem das listas): identifica o jogo ao lado das capturas.
  const capsule =
    shopDetails?.assets?.libraryImageUrl ??
    (game as { libraryImageUrl?: string | null } | null)?.libraryImageUrl ??
    (shop === "steam" && objectId ? `https://cdn.akamai.steamstatic.com/steam/apps/${objectId}/header.jpg` : null);
  useEffect(() => setCapsuleFailed(false), [capsule]);

  const facts = useMemo(() => {
    if (!shopDetails) return [];
    const list: { icon: ReactNode; label: string; value: string }[] = [];
    if (shopDetails.release_date?.date)
      list.push({ icon: <CalendarIcon size={14} />, label: l("Lançamento"), value: shopDetails.release_date.date });
    const developer = shopDetails.developers?.[0];
    const publisher = shopDetails.publishers?.[0];
    if (developer) list.push({ icon: <ToolsIcon size={14} />, label: l("Desenvolvedor"), value: developer });
    if (publisher && publisher !== developer)
      list.push({ icon: <OrganizationIcon size={14} />, label: l("Publicador"), value: publisher });
    return list;
  }, [shopDetails]);

  // Avaliações da Steam: do próprio jogo, ou do jogo da Steam ligado a um jogo personalizado.
  const reviewsId =
    shop !== "custom" ? objectId : shopDetails?.steam_appid ? String(shopDetails.steam_appid) : null;
  const reviewsShop = shop !== "custom" ? shop : "steam";
  const genres = (shopDetails?.genres ?? []).map(genreName).filter(Boolean).slice(0, 5);
  const summary = shopDetails?.short_description?.trim();
  const hasPanel = Boolean(summary || facts.length || genres.length || capsule);
  const posterArt = shopDetails?.assets?.coverImageUrl || shopDetails?.assets?.libraryImageUrl || null;
  // Nada para mostrar (jogo personalizado sem jogo da Steam correspondente): sem quadro vazio.
  if (!hasPanel && !shopDetails?.screenshots?.length && !posterArt) return null;

  return (
    <section className={`game-showcase${hasPanel ? "" : " game-showcase--media-only"}`}>
      <div className="game-showcase__media">
        {shopDetails?.screenshots?.length ? (
          <GallerySlider />
        ) : (
          // A Medusa: jogo sem capturas (pacote sem mídia, jogo fora da Steam) mostra a capa inteira.
          posterArt && (
            <div className="game-showcase__poster">
              <img className="poster-backdrop" src={posterArt} alt="" aria-hidden />
              <img className="poster-image game-showcase__poster-image" src={posterArt} alt={shopDetails?.name ?? ""} />
            </div>
          )
        )}
      </div>

      {hasPanel && (
        <div className="game-showcase__panel">
          {capsule && !capsuleFailed && (
            <img
              className="game-showcase__capsule"
              src={capsule}
              alt=""
              loading="lazy"
              onError={() => setCapsuleFailed(true)}
            />
          )}
          {summary && <p className="game-showcase__summary" dangerouslySetInnerHTML={{ __html: sanitizeRichHtml(summary) }} />}
          {(facts.length > 0 || reviewsId) && (
            <dl className="game-showcase__facts">
              {facts.map((fact) => (
                <div key={fact.label} className="game-showcase__fact">
                  <dt>
                    {fact.icon}
                    {fact.label}
                  </dt>
                  <dd title={fact.value}>{fact.value}</dd>
                </div>
              ))}
              {/* Avaliação da Steam como mais uma linha da ficha, logo abaixo do desenvolvedor. */}
              {reviewsId && <SteamReviewsInline objectId={reviewsId} shop={reviewsShop} />}
            </dl>
          )}
          {genres.length > 0 && (
            <div className="game-showcase__tags">
              {genres.map((genre) => (
                <span key={genre} className="game-showcase__tag">
                  {genre}
                </span>
              ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
}

/** Descrição completa, recolhida por padrão quando é longa. */
export function GameDescription({ html }: Readonly<{ html: string }>) {
  const ref = useRef<HTMLDivElement>(null);
  const [expanded, setExpanded] = useState(false);
  const [long, setLong] = useState(false);

  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    setExpanded(false);
    const check = () => setLong(element.scrollHeight > 460);
    check();
    const observer = new ResizeObserver(check);
    observer.observe(element);
    return () => observer.disconnect();
  }, [html]);

  return (
    <article className={`game-description${long && !expanded ? " game-description--collapsed" : ""}`}>
      <h2 className="game-description__title">{l("Sobre este jogo")}</h2>
      <div ref={ref} className="game-description__body game-details__description" dangerouslySetInnerHTML={{ __html: sanitizeRichHtml(html) }} />
      {long && (
        <button type="button" className="game-description__toggle" onClick={() => setExpanded((value) => !value)}>
          {expanded ? <ChevronUpIcon size={16} /> : <ChevronDownIcon size={16} />}
          {expanded ? l("Mostrar menos") : l("Ler descrição completa")}
        </button>
      )}
    </article>
  );
}

interface TrackingReport {
  status: "tracking" | "waiting" | "unsupported" | "no-executable";
  title: string;
  detail: string;
  modDll?: "applied" | "available" | "testing";
  sources: { label: string; path: string; found: boolean }[];
  appIds: { id: string; source: string }[];
  coverage?: { detectable: number; total: number };
  emulatorSetup?: { changes: string[]; problems: string[]; notes: string[] };
  origin?: "medusa-local" | "goldberg" | "emulador" | "steam-importado" | null;
  localSetup?: {
    available: boolean;
    label: string;
    stale: boolean;
    configured: boolean;
    notDetectable?: { reason: string; names: string[] }[];
  };
}

/** De onde vêm as conquistas — os três tipos nunca se confundem. */
export const ORIGIN_TEXT: Record<string, { label: string; hint: string }> = {
  "medusa-local": {
    label: msg("Local da Medusa"),
    hint: msg("Liberadas pelo Medusa a partir do save. Contam no seu perfil; não vão para a Steam."),
  },
  goldberg: {
    label: "Goldberg",
    hint: msg("Registradas pelo emulador Goldberg. Não vão para a sua conta Steam."),
  },
  emulador: {
    label: msg("Emulador"),
    hint: msg("Lidas do arquivo de um emulador. Não vão para a sua conta Steam."),
  },
  "steam-importado": {
    label: "Steam",
    hint: msg("Cópia do que a Steam guarda no PC."),
  },
};

/** Como o Medusa acompanha as conquistas deste jogo (e por que não, quando não dá). */
/** `refreshKey`: muda quando algo que pode alterar a situação muda (executável, partida ou conquistas). */
function AchievementTracking({ shop, objectId, refreshKey }: Readonly<{ shop: string; objectId: string; refreshKey: unknown }>) {
  const [report, setReport] = useState<TrackingReport | null>(null);
  const [open, setOpen] = useState(false);
  const [asked, setAsked] = useState(0);
  const [isBusy, setIsBusy] = useState(false);
  const { game } = useContext(gameDetailsContext);
  const { showErrorToast } = useToast();
  useEffect(() => {
    let alive = true;
    const ask = () =>
      window.electron.hydraApi
        .post<TrackingReport | null>("/local/achievements/tracking", { data: { shop, objectId } })
        .then((result) => alive && setReport(result))
        .catch(() => alive && setReport(null));
    ask();
    // De volta da pasta do jogo: os arquivos podem ter mudado.
    window.addEventListener("focus", ask);
    return () => {
      alive = false;
      window.removeEventListener("focus", ask);
    };
  }, [shop, objectId, refreshKey, asked]);
  if (!report) return null;

  const post = <T,>(url: string, data: Record<string, unknown>) => window.electron.hydraApi.post<T>(url, { data });

  const applyDll = async () => {
    const apply = () => post<"applied" | "test" | "no-dll">("/local/mod-dll/game", { shop, objectId, apply: true });
    let result = await apply();
    if (result === "no-dll") {
      const { filePaths } = await window.electron.showOpenDialog({
        properties: ["openFile"],
        filters: [{ name: "steam_api", extensions: ["dll"] }],
      });
      if (!filePaths?.[0]) return;
      await post("/local/mod-dll", { add: filePaths[0] });
      result = await apply();
      if (result === "no-dll") throw Error(msg("Este jogo precisa da outra steam_api (32 ou 64 bits). A que você escolheu ficou guardada para os outros jogos."));
    }
    // Falta ver o jogo rodar: ele abre, e a DLL entra quando fechar.
    if (result === "test" && game?.executablePath)
      await window.electron.openGame(game.shop, game.objectId, game.executablePath, game.launchOptions);
  };

  const run = (action: () => Promise<unknown>) => {
    setIsBusy(true);
    action()
      .catch((error) => showErrorToast(l("Não foi possível trocar a DLL"), lmsg(error instanceof Error ? error.message : String(error))))
      .finally(() => {
        setIsBusy(false);
        setAsked((count) => count + 1);
      });
  };

  const origin = report.origin ? ORIGIN_TEXT[report.origin] : null;
  // Sem botão: as conquistas pelo save são ativadas sozinhas pelo Medusa quando a versão do jogo é
  // reconhecida, e a análise é refeita sozinha quando o jogo ou as regras mudam.
  const sources = report.sources.filter((source) => source.found);
  const shown = sources.length ? sources : report.sources;
  return (
    <div className={`game-panel__tracking game-panel__tracking--${report.status}`}>
      <button type="button" className="game-panel__tracking-head" onClick={() => setOpen(!open)} aria-expanded={open}>
        <span className="game-panel__tracking-dot" aria-hidden="true" />
        <span className="game-panel__tracking-title">{lmsg(report.title)}</span>
        {origin && (
          <span className="game-panel__tracking-origin" title={l(origin.hint)}>
            {l(origin.label)}
          </span>
        )}
        {open ? <ChevronUpIcon size={14} /> : <ChevronDownIcon size={14} />}
      </button>
      {open && (
        <div className="game-panel__tracking-body">
          <p>{lmsg(report.detail)}</p>
          {origin && <p className="game-panel__tracking-meta">{l(origin.hint)}</p>}

          {report.emulatorSetup &&
            (report.emulatorSetup.changes.length > 0 ||
              report.emulatorSetup.problems.length > 0 ||
              report.emulatorSetup.notes.length > 0) && (
              <div className="game-panel__tracking-setup">
                {report.emulatorSetup.changes.map((text) => (
                  <p key={text} className="game-panel__tracking-ok">{l("Ajustado: {{texto}}", { texto: lmsg(text) })}</p>
                ))}
                {[...report.emulatorSetup.problems, ...report.emulatorSetup.notes].map((text) => (
                  <p key={text} className="game-panel__tracking-warn">{lmsg(text)}</p>
                ))}
              </div>
            )}

          {report.modDll === "applied" && (
            <button
              type="button"
              className="game-panel__tracking-action"
              disabled={isBusy}
              onClick={() => run(() => post("/local/mod-dll/game", { shop, objectId }))}
            >
              {l("Voltar à DLL original")}
            </button>
          )}
          {(shown.length > 0 || report.appIds.length > 0) && (
            <details className="game-panel__tracking-more">
              <summary>{l("Arquivos lidos")}</summary>
              {report.appIds.length > 0 && (
                <p className="game-panel__tracking-meta">
                  AppID: {report.appIds.map((item) => item.id).join(" · ")}
                </p>
              )}
              <ul className="game-panel__tracking-sources">
                {shown.slice(0, 6).map((source) => (
                  <li key={source.path} title={source.path}>
                    <strong>{lmsg(source.label)}</strong>
                    <span>{source.path}</span>
                    {!source.found && <em>{l("ainda não existe")}</em>}
                  </li>
                ))}
              </ul>
            </details>
          )}
        </div>
      )}
      {(report.modDll === "available" || report.modDll === "testing") && (
        <button
          type="button"
          className="game-panel__apply-dll"
          disabled={isBusy || report.modDll === "testing"}
          onClick={() => run(applyDll)}
        >
          {report.modDll === "testing" ? l("Entra ao fechar o jogo") : l("Aplicar DLL")}
        </button>
      )}
    </div>
  );
}

/** Conquistas: progresso + últimas desbloqueadas e próximas. */
export function GameAchievementsCard() {
  const { achievements, shop, objectId, gameTitle, game } = useContext(gameDetailsContext);
  const unlocked = achievements?.filter((item) => item.unlocked) ?? [];
  const total = achievements?.length ?? 0;
  const executablePath = game?.executablePath ?? null;
  const lastPlayed = game?.lastTimePlayed ? String(game.lastTimePlayed) : "";
  // Uma lista nova a cada mudança: `achievements` também chega de novo quando a Medusa relê o jogo.
  const refreshKey = useMemo(() => ({ achievements, executablePath, lastPlayed }), [achievements, executablePath, lastPlayed]);
  const preview = useMemo(() => {
    if (!achievements?.length) return [];
    const done = achievements
      .filter((item) => item.unlocked)
      .sort((a, b) => (b.unlockTime ?? 0) - (a.unlockTime ?? 0));
    const pending = achievements.filter((item) => !item.unlocked);
    return [...done, ...pending].slice(0, 12);
  }, [achievements]);
  if (!total || !objectId) return null;

  const percent = Math.round((unlocked.length / total) * 100);
  const path = buildGameAchievementPath({ shop, objectId, title: gameTitle });

  return (
    <section className="game-panel game-panel--achievements">
      <header className="game-panel__header">
        <span className="game-panel__icon">
          <TrophyIcon size={16} />
        </span>
        <div className="game-panel__heading">
          <span className="game-panel__label">{l("Conquistas")}</span>
          <strong className="game-panel__value">
            {unlocked.length} <span>/ {total}</span>
          </strong>
        </div>
        <span className="game-panel__percent">{percent}%</span>
      </header>
      <div className="game-panel__bar">
        <span style={{ width: `${percent}%` }} />
      </div>
      <div className="game-panel__achievements">
        {preview.map((item) => (
          <Link key={item.name} to={path} className="game-panel__achievement" title={item.displayName}>
            <AchievementIcon
              src={item.unlocked ? item.icon : item.icongray || item.icon}
              alt={item.displayName}
              locked={!item.unlocked}
              size={40}
            />
          </Link>
        ))}
      </div>
      {game && <AchievementTracking shop={shop} objectId={objectId} refreshKey={refreshKey} />}
      <Link to={path} className="game-panel__link">
        {l("Ver todas as conquistas")}
      </Link>
    </section>
  );
}

const cloudCardText = (drive: DriveSituation | null) => {
  if (!drive) return { title: l("Saves do jogo"), hint: l("Gerenciar saves e cópias de segurança") };
  if (!drive.enabled) return { title: l("Só neste PC"), hint: l("Gerenciar saves e cópias de segurança") };
  if (!drive.online) {
    return { title: l("Google Drive ligado"), hint: l("Sem internet: o save será enviado quando a conexão voltar") };
  }
  if (drive.status === "erro") {
    return { title: l("Erro no Google Drive"), hint: lmsg(drive.message ?? ""), badge: l("Erro") };
  }
  if (drive.isPending) {
    return {
      title: l("O último save não foi enviado"),
      hint: l("Ele está guardado neste PC, e a Medusa tenta de novo sozinha"),
      badge: l("Erro"),
    };
  }
  if (drive.status === "desconhecido") return { title: l("Google Drive ligado"), hint: l("Conferindo a conexão…") };
  return { title: l("Google Drive ligado"), hint: l("Sincroniza ao abrir e ao fechar o jogo"), badge: l("Ativo"), isFine: true };
};

/** Salvar na nuvem: estado do Google Drive; abre o gerenciador de saves do jogo. */
export function GameCloudCard({ onOpen }: Readonly<{ onOpen: () => void }>) {
  const { shop, objectId } = useContext(gameDetailsContext);
  const drive = useDriveSituation(shop, objectId);
  const { title, hint, badge, isFine } = cloudCardText(drive);

  return (
    <button type="button" className="game-panel game-panel--button" onClick={onOpen}>
      <header className="game-panel__header">
        <span className="game-panel__icon">
          <ArchiveIcon size={16} />
        </span>
        <div className="game-panel__heading">
          <span className="game-panel__label">{l("Salvar na nuvem")}</span>
          <strong className="game-panel__value game-panel__value--small">{title}</strong>
          <small className="game-panel__hint">{hint}</small>
        </div>
        {badge && <span className={`game-panel__badge${isFine ? "" : " game-panel__badge--error"}`}>{badge}</span>}
      </header>
    </button>
  );
}

interface CompatReport {
  engine: string | null;
  logPath: string | null;
  tools: { id: string; label: string; description: string; available: boolean }[];
  fixes: { id: string; label: string; description: string; enabled: boolean; auto: boolean }[];
  issues: { id: string; title: string; detail: string; fix: string | null; tool: string | null; at: number }[];
}

/**
 * A Medusa — compatibilidade do jogo: substitutos que ela entrega ao abrir (ex.: WMIC), ajustes de
 * abertura por jogo e problemas reconhecidos no registro do jogo. Nada disso altera os arquivos do jogo.
 * Oculto da interface (pedido do usuário): a lógica roda sozinha e avisa por notificação para
 * reiniciar o jogo. Para voltar a mostrar, use <GameCompatibilityCard /> na coluna lateral.
 */
export function GameCompatibilityCard() {
  const { game, shop, objectId } = useContext(gameDetailsContext);
  const [report, setReport] = useState<CompatReport | null>(null);
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState<string | null>(null);
  const executablePath = game?.executablePath ?? null;
  const lastPlayed = game?.lastTimePlayed ? String(game.lastTimePlayed) : "";

  useEffect(() => {
    if (!executablePath || window.electron.platform !== "win32") return;
    let alive = true;
    window.electron.hydraApi
      .post<CompatReport | null>("/local/compat/report", { data: { shop, objectId } })
      .then((result) => alive && setReport(result))
      .catch(() => alive && setReport(null));
    return () => {
      alive = false;
    };
  }, [shop, objectId, executablePath, lastPlayed]);

  useEffect(() => {
    if (report?.issues.length) setOpen(true);
  }, [report?.issues.length]);

  if (!report || !executablePath) return null;

  const tools = report.tools.filter((tool) => tool.available);
  const enabled = report.fixes.filter((fix) => fix.enabled);
  const toggle = (fixId: string, value: boolean) => {
    setSaving(fixId);
    window.electron.hydraApi
      .post<CompatReport | null>("/local/compat/set", { data: { shop, objectId, fix: fixId, enabled: value } })
      .then((result) => result && setReport(result))
      .finally(() => setSaving(null));
  };
  const status = report.issues.length
    ? ln(report.issues.length, "{{count}} problema reconhecido", "{{count}} problemas reconhecidos")
    : l("Nenhum problema encontrado");
  const hint = [
    tools.length ? l("Substitutos: {{lista}}", { lista: tools.map((tool) => tool.label).join(", ") }) : null,
    enabled.length ? l("Ajustes: {{lista}}", { lista: enabled.map((fix) => lmsg(fix.label)).join(", ") }) : null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <section className={`game-panel game-panel--compat${report.issues.length ? " game-panel--compat-alert" : ""}`}>
      <button type="button" className="game-panel__header game-panel__compat-head" onClick={() => setOpen((value) => !value)} aria-expanded={open}>
        <span className="game-panel__icon">
          <ToolsIcon size={16} />
        </span>
        <div className="game-panel__heading">
          <span className="game-panel__label">{l("Compatibilidade")}</span>
          <strong className="game-panel__value game-panel__value--small">{status}</strong>
          {hint && <small className="game-panel__hint">{hint}</small>}
        </div>
        {open ? <ChevronUpIcon size={14} /> : <ChevronDownIcon size={14} />}
      </button>

      {open && (
        <div className="game-panel__compat-body">
          {report.issues.map((issue) => (
            <div key={issue.id} className="game-panel__compat-issue">
              <strong>{lmsg(issue.title)}</strong>
              <p>{lmsg(issue.detail)}</p>
            </div>
          ))}

          {report.fixes.length > 0 && (
            <div className="game-panel__compat-fixes">
              <span className="game-panel__compat-subtitle">{l("Ajustes ao abrir este jogo")}</span>
              {report.fixes.map((fix) => (
                <label key={fix.id} className="game-panel__compat-fix" title={lmsg(fix.description)}>
                  <input
                    type="checkbox"
                    checked={fix.enabled}
                    disabled={saving === fix.id}
                    onChange={(event) => toggle(fix.id, event.target.checked)}
                  />
                  <span>
                    {lmsg(fix.label)}
                    {fix.auto && fix.enabled && <em> {l("(ligado pela Medusa)")}</em>}
                    <small>{lmsg(fix.description)}</small>
                  </span>
                </label>
              ))}
            </div>
          )}

          {tools.length > 0 && (
            <div className="game-panel__compat-tools">
              <span className="game-panel__compat-subtitle">{l("Substitutos do Windows (só para os jogos abertos pela Medusa)")}</span>
              {tools.map((tool) => (
                <p key={tool.id}>
                  <strong>{tool.label}</strong> — {lmsg(tool.description)}
                </p>
              ))}
            </div>
          )}

          {report.engine === "unity" && report.logPath && (
            <p className="game-panel__compat-meta" title={report.logPath}>
              {l("Registro lido: {{caminho}}", { caminho: report.logPath })}
            </p>
          )}
        </div>
      )}
    </section>
  );
}

/** Requisitos mínimos e recomendados lado a lado. */
export function GameRequirements() {
  const { shopDetails, gameTitle } = useContext(gameDetailsContext);
  const { t } = useTranslation("game_details");
  const minimum = shopDetails?.pc_requirements?.minimum;
  const recommended = shopDetails?.pc_requirements?.recommended;
  if (!minimum && !recommended) return null;

  return (
    <section className="game-requirements">
      <h2 className="game-requirements__title">{t("requirements")}</h2>
      <div className="game-requirements__columns">
        <div
          className="game-requirements__column"
          dangerouslySetInnerHTML={{
            __html: minimum ? sanitizeRichHtml(minimum) : t("no_minimum_requirements", { gameTitle }),
          }}
        />
        <div
          className="game-requirements__column"
          dangerouslySetInnerHTML={{
            __html: recommended ? sanitizeRichHtml(recommended) : t("no_recommended_requirements", { gameTitle }),
          }}
        />
      </div>
    </section>
  );
}
