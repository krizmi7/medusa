import { useCallback, useEffect, useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { ClockIcon, TrophyIcon, ToolsIcon } from "@renderer/components/icons";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import { darkenColor } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { average } from "color.js";
import type { Game, GameShop, ShopAssets } from "@types";
import "./game-launcher.scss";
import { l, lmsg } from "@shared/l";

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
 *  - fundo: a arte larga (hero) com boa resolução; sem ela, qualquer imagem larga; sem nenhuma, a capa
 *    ou o ícone desfocados (modo "blur"), nunca uma imagem pequena ampliada nítida;
 *  - miniatura: capa vertical > ícone quadrado > imagem larga, cada uma na caixa do seu formato;
 *  - logo: o logo do jogo, se existir (senão o título em texto).
 */
function useLauncherArt(game: Game | null, assets: ShopAssets | null, shop: GameShop | null, objectId: string | null) {
  const [art, setArt] = useState<{
    backdrop: Probed | null;
    backdropMode: "hero" | "blur" | "none";
    thumb: Probed | null;
    thumbShape: Shape | null;
    logo: Probed | null;
    done: boolean;
  }>({ backdrop: null, backdropMode: "none", thumb: null, thumbShape: null, logo: null, done: false });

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
      const portrait = coverOk.find((image) => shapeOf(image) === "portrait") ?? null;
      const square = iconOk.find((image) => shapeOf(image) === "square" && image.width >= 32) ?? null;
      const wideThumb = wideOk.find((image) => shapeOf(image) === "wide") ?? null;
      const thumb = portrait ?? square ?? wideThumb ?? null;
      setArt({
        backdrop: backdrop ?? blurSource,
        backdropMode: backdrop ? "hero" : blurSource ? "blur" : "none",
        thumb,
        thumbShape: thumb ? shapeOf(thumb) : null,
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
  const [accentColor, setAccentColor] = useState<string | null>(null);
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

  // Cor de destaque (fundo quando não há arte larga): média da miniatura ou do fundo.
  useEffect(() => {
    const source = art.thumb?.url ?? art.backdrop?.url;
    if (!source) return;
    let alive = true;
    const remote = /^https?:\/\//.test(source);
    (remote ? window.electron.getImageDataUrl(source) : Promise.resolve(source))
      .then((url) => (url ? average(url, { amount: 1, format: "hex" }) : null))
      .then((color) => {
        if (alive && color) setAccentColor(typeof color === "string" ? color : color.toString());
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [art.thumb?.url, art.backdrop?.url]);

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
        return t("launching_base");
    }
  }, [preflightStatus, preflightDetail, checkingSaves, saveStep, t]);

  const isPreflightRunning = preflightStatus === "checking" || preflightStatus === "downloading" || preflightStatus === "installing";
  const busy = checkingSaves || isPreflightRunning || !canAutoClose;

  const gameTitle = game?.title ?? gameAssets?.title ?? "";
  const playTime = game?.playTimeInMilliseconds ?? 0;
  const achievementCount = game?.achievementCount ?? 0;
  const unlockedAchievements = game?.unlockedAchievementCount ?? 0;
  const initials = gameTitle.trim().charAt(0).toUpperCase() || "?";

  const accentStyle = accentColor
    ? {
        background: `radial-gradient(120% 140% at 85% 0%, ${darkenColor(accentColor, 0.35, 0.55)} 0%, ${darkenColor(accentColor, 0.82)} 55%, #0e1116 100%)`,
      }
    : undefined;

  const handleOpenMedusa = () => {
    window.electron.openMainWindow();
    window.electron.closeGameLauncherWindow();
  };

  return (
    <div className="game-launcher" style={accentStyle}>
      {art.backdrop && (
        <img
          src={art.backdrop.url}
          alt=""
          aria-hidden="true"
          className={`game-launcher__backdrop game-launcher__backdrop--${art.backdropMode}`}
        />
      )}
      <div className="game-launcher__shade" />

      <div className="game-launcher__brand">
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
      </div>

      <div className="game-launcher__bar">
        <div className={`game-launcher__thumb game-launcher__thumb--${art.thumbShape ?? "none"}`}>
          {art.thumb ? (
            <img src={art.thumb.url} alt="" style={{ aspectRatio: `${art.thumb.width} / ${art.thumb.height}` }} />
          ) : (
            <span>{initials}</span>
          )}
        </div>

        <div className="game-launcher__state">
          <span className="game-launcher__eyebrow">{busy ? l("Preparando") : l("Iniciando")}</span>
          <p className="game-launcher__status" title={statusMessage}>
            {saveResult && !checkingSaves ? `✓ ${saveResult}` : statusMessage}
          </p>
          <span className={`game-launcher__progress${busy ? "" : " game-launcher__progress--done"}`}>
            <span />
          </span>
        </div>

        <div className="game-launcher__meta">
          {playTime > 0 && (
            <span className="game-launcher__stat" title={l("Tempo de jogo")}>
              <ClockIcon size={12} />
              {formatPlayTime(playTime)}
            </span>
          )}
          {achievementCount > 0 && (
            <span className="game-launcher__stat" title={l("Conquistas")}>
              <TrophyIcon size={12} />
              {unlockedAchievements}/{achievementCount}
            </span>
          )}
          {protonVersion && (
            <span className="game-launcher__stat">
              <ToolsIcon size={12} />
              {protonVersion}
            </span>
          )}
          {!isMainWindowOpen && (
            <button type="button" className="game-launcher__button" onClick={handleOpenMedusa}>
              {t("open_hydra")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
