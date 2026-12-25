import { useCallback, useEffect, useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { CheckIcon, ClockIcon, TrophyIcon, ToolsIcon } from "@renderer/components/icons";
import { MedusaEyes } from "@renderer/components/medusa-logo/medusa-eyes";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import { logger } from "@renderer/logger";
import type { Game, GameShop, ShopAssets } from "@types";
import "./game-launcher.scss";
import { l, lmsg } from "@shared/l";
import { SerpentProgress } from "./serpent-progress";

type PreflightStatus = "idle" | "checking" | "downloading" | "installing" | "complete" | "error";

/** Imagem medida: só é usada no formato que ela tem de verdade (nunca esticada). */
interface Probed {
  url: string;
  width: number;
  height: number;
}
type Shape = "wide" | "portrait" | "square";
const shapeOf = (image: Probed): Shape => {
  const ratio = image.width / image.height;
  if (ratio >= 1.3) return "wide";
  if (ratio <= 0.8) return "portrait";
  return "square";
};

const clean = (url: string | null | undefined) => (url ?? "").replaceAll("\\", "/").trim();
const unique = (list: (string | null | undefined)[]) => [...new Set(list.map(clean).filter(Boolean))];

/** Carrega a imagem e devolve o tamanho real (null se não existir ou demorar demais). */
function probe(url: string, timeoutMs = 4000): Promise<Probed | null> {
  return new Promise((resolve) => {
    const image = new Image();
    const timer = window.setTimeout(() => resolve(null), timeoutMs);
    image.onload = () => {
      window.clearTimeout(timer);
      resolve(image.naturalWidth && image.naturalHeight ? { url, width: image.naturalWidth, height: image.naturalHeight } : null);
    };
    image.onerror = () => {
      window.clearTimeout(timer);
      resolve(null);
    };
    image.src = url;
  });
}

const firstOk = async (urls: string[]) => (await Promise.all(urls.map((url) => probe(url)))).filter((item): item is Probed => !!item);

/**
 * Escolhe as imagens da tela pelo formato real:
 *  - arte: a larga (hero) com boa resolução; sem ela, qualquer imagem larga; sem nenhuma, a capa ou o
 *    ícone desfocados (modo "blur"), nunca uma imagem pequena ampliada nítida;
 *  - logo: o logo do jogo, se existir (senão o título em texto).
 */
function useLauncherArt(game: Game | null, assets: ShopAssets | null, shop: GameShop | null, objectId: string | null) {
  const [art, setArt] = useState<{
    backdrop: Probed | null;
    backdropMode: "hero" | "blur" | "none";
    logo: Probed | null;
    done: boolean;
  }>({ backdrop: null, backdropMode: "none", logo: null, done: false });

  // Jogo adicionado pelo .exe: usa as artes do jogo da Steam ligado a ele (libreSteamAppId).
  const steamId = shop === "steam" ? objectId : game?.libreSteamAppId ?? null;
  const steam = (file: string) => (steamId && /^\d+$/.test(steamId) ? `https://shared.steamstatic.com/store_item_assets/steam/apps/${steamId}/${file}` : "");
  const heroes = unique([game?.customHeroImageUrl, assets?.libraryHeroImageUrl, game?.libraryHeroImageUrl, steam("library_hero.jpg")]);
  const covers = unique([game?.customCoverImageUrl, assets?.coverImageUrl, steam("library_600x900_2x.jpg"), steam("library_600x900.jpg")]);
  const wides = unique([assets?.capsuleImageUrl, assets?.libraryImageUrl, steam("header.jpg")]);
  const icons = unique([game?.customIconUrl, assets?.iconUrl, game?.iconUrl]);
  const logos = unique([game?.customLogoImageUrl, assets?.logoImageUrl, game?.logoImageUrl, steam("logo.png")]);
  const key = JSON.stringify([heroes, covers, wides, icons, logos]);
  const ready = !!game || !!assets;

  useEffect(() => {
    if (!ready) return;
    let alive = true;
    (async () => {
      const [heroOk, coverOk, wideOk, iconOk, logoOk] = await Promise.all([firstOk(heroes), firstOk(covers), firstOk(wides), firstOk(icons), firstOk(logos)]);
      if (!alive) return;
      const all = [...heroOk, ...coverOk, ...wideOk, ...iconOk];
      const wideGood = (image: Probed) => shapeOf(image) === "wide" && image.width >= 600;
      const backdrop = heroOk.find(wideGood) ?? all.find(wideGood) ?? all.find((image) => shapeOf(image) === "wide") ?? null;
      const blurSource = backdrop ? null : coverOk[0] ?? iconOk[0] ?? null;
      setArt({
        backdrop: backdrop ?? blurSource,
        backdropMode: backdrop ? "hero" : blurSource ? "blur" : "none",
        logo: logoOk.find((image) => image.width >= 64) ?? null,
        done: true,
      });
    })().catch((error) => {
      logger.error("Tela de carregamento: imagens", error);
      if (alive) setArt((current) => ({ ...current, done: true }));
    });
    return () => {
      alive = false;
    };
    // key resume as listas de URLs (mudam só quando o jogo/arte mudam)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, ready]);

  return art;
}

export default function GameLauncher() {
  const { t } = useTranslation("game_launcher");
  const [searchParams] = useSearchParams();

  const shop = searchParams.get("shop") as GameShop;
  const objectId = searchParams.get("objectId");

  const startsWithSaveCheck = searchParams.get("checkSaves") === "true";
  const [checkingSaves, setCheckingSaves] = useState(startsWithSaveCheck);
  const [saveStep, setSaveStep] = useState<string | null>(null);
  const [saveResult, setSaveResult] = useState<string | null>(null);
  const [game, setGame] = useState<Game | null>(null);
  const [gameAssets, setGameAssets] = useState<ShopAssets | null>(null);
  const [loadedInfo, setLoadedInfo] = useState(false);
  const [windowShown, setWindowShown] = useState(false);
  const [isMainWindowOpen, setIsMainWindowOpen] = useState(false);
  const [preflightStatus, setPreflightStatus] = useState<PreflightStatus>("idle");
  const [preflightDetail, setPreflightDetail] = useState<string | null>(null);
  const [preflightStarted, setPreflightStarted] = useState(false);
  const [protonVersion, setProtonVersion] = useState<string | null>(null);

  const formatPlayTime = useCallback(
    (playTimeInMilliseconds = 0) => {
      const minutes = playTimeInMilliseconds / 60000;
      if (minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME) {
        return t("amount_minutes_short", { amount: minutes.toFixed(0) });
      }
      return t("amount_hours_short", { amount: (minutes / 60).toFixed(1) });
    },
    [t]
  );

  useEffect(() => {
    if (shop && objectId) {
      Promise.all([
        window.electron.getGameByObjectId(shop, objectId).then(setGame),
        window.electron.getGameAssets(objectId, shop).then(setGameAssets),
      ])
        .catch((error) => logger.error("Tela de carregamento: dados do jogo", error))
        .finally(() => setLoadedInfo(true));
    } else {
      setLoadedInfo(true);
    }
    window.electron.isMainWindowOpen().then(setIsMainWindowOpen);
  }, [shop, objectId]);

  useEffect(() => {
    if (!window.electron.onPreflightProgress) return;
    const unsubscribe = window.electron.onPreflightProgress(({ status, detail }) => {
      if (status === "saves-step") {
        setCheckingSaves(true);
        setSaveStep(detail);
        return;
      }
      setCheckingSaves(false);
      if (status === "saves-ready") {
        setSaveResult(detail);
        return;
      }
      setPreflightStarted(true);
      setPreflightStatus(status as PreflightStatus);
      setPreflightDetail(detail);
    });
    return () => unsubscribe();
  }, []);

  const isPreflightDone = preflightStatus === "complete" || preflightStatus === "error";
  // Sem preflight em 3 s (fora do Windows ou não necessário), segue como concluído.
  const [preflightTimeout, setPreflightTimeout] = useState(false);
  useEffect(() => {
    if (preflightStarted) return;
    const timer = setTimeout(() => setPreflightTimeout(true), 3000);
    return () => clearTimeout(timer);
  }, [preflightStarted]);
  const canAutoClose = isPreflightDone || (!preflightStarted && preflightTimeout);

  useEffect(() => {
    if (!windowShown || !canAutoClose || checkingSaves) return;
    const timer = setTimeout(() => window.electron.closeGameLauncherWindow(), 5000);
    return () => clearTimeout(timer);
  }, [windowShown, canAutoClose, checkingSaves]);

  const art = useLauncherArt(loadedInfo ? game : null, loadedInfo ? gameAssets : null, shop, objectId);
  const artDone = art.done || (loadedInfo && !game && !gameAssets);

  useEffect(() => {
    let cancelled = false;
    const isWindowsExecutable = game?.executablePath?.toLowerCase().endsWith(".exe") ?? false;
    if (window.electron.platform !== "linux" || !shop || !objectId || !isWindowsExecutable) {
      setProtonVersion(null);
      return;
    }
    window.electron.getGameLaunchProtonVersion(shop, objectId).then((version) => {
      if (!cancelled) setProtonVersion(version);
    });
    return () => {
      cancelled = true;
    };
  }, [game?.executablePath, objectId, shop]);

  // Mostra a janela quando as imagens já foram escolhidas (sem "pulo" de layout); com a conferência
  // de saves, mostra na hora (a etapa aparece enquanto as imagens terminam).
  useEffect(() => {
    if (windowShown) return;
    if (startsWithSaveCheck || artDone) {
      void window.electron.showGameLauncherWindow().then((stillChecking) => {
        if (!stillChecking) setCheckingSaves(false);
      });
      setWindowShown(true);
    }
  }, [artDone, windowShown, startsWithSaveCheck]);

  const statusMessage = useMemo(() => {
    if (checkingSaves) return (saveStep && lmsg(saveStep)) ?? l("Conferindo os saves com o Google Drive");
    switch (preflightStatus) {
      case "checking":
        return t("preflight_checking");
      case "downloading":
        return t("preflight_downloading");
      case "installing":
        return preflightDetail ? t("preflight_installing_detail", { detail: preflightDetail }) : t("preflight_installing");
      default:
        return l("Abrindo o jogo");
    }
  }, [preflightStatus, preflightDetail, checkingSaves, saveStep, t]);

  const isPreflightRunning = preflightStatus === "checking" || preflightStatus === "downloading" || preflightStatus === "installing";
  const busy = checkingSaves || isPreflightRunning || !canAutoClose;

  const gameTitle = game?.title ?? gameAssets?.title ?? "";
  const playTime = game?.playTimeInMilliseconds ?? 0;
  const achievementCount = game?.achievementCount ?? 0;
  const unlockedAchievements = game?.unlockedAchievementCount ?? 0;

  // As etapas que esta abertura tem de verdade, na ordem em que acontecem.
  const steps = [
    ...(startsWithSaveCheck ? [{ id: "saves", label: l("Saves") }] : []),
    { id: "components", label: l("Componentes") },
    { id: "game", label: l("Jogo") },
  ];
  const currentStep = checkingSaves ? "saves" : busy ? "components" : "game";
  const stepIndex = steps.findIndex(({ id }) => id === currentStep);
  // Durante uma etapa, a serpente vai até quase o fim do trecho dela.
  const reached = busy ? (stepIndex + 0.8) / (steps.length - 1 || 1) : 1;

  const handleOpenMedusa = () => {
    window.electron.openMainWindow();
    window.electron.closeGameLauncherWindow();
  };

  return (
    <div className="game-launcher">
      <div className={`game-launcher__art game-launcher__art--${art.backdropMode}`} aria-hidden="true">
        {art.backdrop ? <img src={art.backdrop.url} alt="" /> : artDone && <MedusaEyes />}
      </div>

      <header className="game-launcher__game">
        <span className="game-launcher__eyebrow">{busy ? l("Preparando") : l("Iniciando")}</span>
        {art.logo ? (
          <img
            src={art.logo.url}
            alt={gameTitle}
            className="game-launcher__logo"
            style={{ aspectRatio: `${art.logo.width} / ${art.logo.height}` }}
          />
        ) : (
          <h1 className="game-launcher__title">{gameTitle}</h1>
        )}
        <div className="game-launcher__stats">
          {playTime > 0 && (
            <span title={l("Tempo de jogo")}>
              <ClockIcon size={12} />
              {l("{{tempo}} jogados", { tempo: formatPlayTime(playTime) })}
            </span>
          )}
          {achievementCount > 0 && (
            <span title={l("Conquistas")}>
              <TrophyIcon size={12} />
              {unlockedAchievements}/{achievementCount}
            </span>
          )}
          {protonVersion && (
            <span>
              <ToolsIcon size={12} />
              {protonVersion}
            </span>
          )}
        </div>
      </header>

      <footer className="game-launcher__journey">
        <div className="game-launcher__now">
          <p title={statusMessage} role="status">
            {saveResult && !checkingSaves ? saveResult : statusMessage}
          </p>
          {!isMainWindowOpen && (
            <button type="button" className="game-launcher__button" onClick={handleOpenMedusa}>
              {t("open_hydra")}
            </button>
          )}
        </div>
        <SerpentProgress target={Math.min(1, reached)} isMoving={busy} />
        <ol className="game-launcher__steps">
          {steps.map(({ id, label }, at) => {
            const state = at < stepIndex ? "done" : at === stepIndex ? "current" : "next";
            return (
              <li key={id} className={`game-launcher__step game-launcher__step--${state}`}>
                {state === "done" && <CheckIcon size={11} />}
                {label}
              </li>
            );
          })}
        </ol>
      </footer>
    </div>
  );
}
