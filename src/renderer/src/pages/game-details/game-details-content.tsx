import { useContext, useEffect, useMemo, useState } from "react";
import { PencilIcon } from "@renderer/components/icons";
import { useTranslation } from "react-i18next";

import { HeroPanel } from "./hero";
import {
  GameAchievementsCard,
  GameCloudCard,
  GameDescription,
  GamePlayStats,
  GameShowcase,
} from "./overview/game-overview";
import { GameLanguageSection } from "./sidebar/game-language-section";
import { Sidebar } from "./sidebar/sidebar";
import { GameTranslationCard } from "./translations/game-translation-card";
import { GameLogo } from "./game-logo";

import { gameDetailsContext } from "@renderer/context";
import { lmsg } from "@shared/l";

import "./game-details.scss";
import "./hero.scss";

const processMediaElements = (document: Document) => {
  const $images = Array.from(document.querySelectorAll("img"));
  $images.forEach(($image) => {
    $image.loading = "lazy";
    $image.removeAttribute("width");
    $image.removeAttribute("height");
    $image.removeAttribute("style");
    $image.style.maxWidth = "100%";
    $image.style.width = "auto";
    $image.style.height = "auto";
    $image.style.boxSizing = "border-box";
  });

  // Handle videos the same way
  const $videos = Array.from(document.querySelectorAll("video"));
  $videos.forEach(($video) => {
    $video.removeAttribute("width");
    $video.removeAttribute("height");
    $video.removeAttribute("style");
    $video.style.maxWidth = "100%";
    $video.style.width = "auto";
    $video.style.height = "auto";
    $video.style.boxSizing = "border-box";
  });
};

const getImageWithCustomPriority = (
  customUrl: string | null | undefined,
  originalUrl: string | null | undefined,
  fallbackUrl?: string | null | undefined
) => {
  return customUrl || originalUrl || fallbackUrl || "";
};

export function GameDetailsContent() {
  const { t } = useTranslation("game_details");

  const {
    objectId,
    shopDetails,
    game,
    hasNSFWContentBlocked,
    shop,
    setShowGameOptionsModal,
    setGameOptionsInitialCategory,
  } = useContext(gameDetailsContext);

  const aboutTheGame = useMemo(() => {
    const aboutTheGame = shopDetails?.about_the_game;
    if (aboutTheGame) {
      const document = new DOMParser().parseFromString(
        aboutTheGame,
        "text/html"
      );

      processMediaElements(document);

      return document.body.outerHTML;
    }

    if (game?.shop === "custom") {
      // Medusa: jogo que não foi achado na Steam — diz o porquê, em vez de deixar a página vazia.
      const identify = (game as { libreIdentify?: { status: string; reason: string } }).libreIdentify;
      if (identify && identify.status !== "ok" && identify.reason) {
        const text = lmsg(identify.reason).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c] ?? c);
        return `<p class="game-details__identify-note">${text}</p>`;
      }
      return "";
    }

    return t("no_shop_details");
  }, [shopDetails, t, game]);

  const [backdropOpacity, setBackdropOpacity] = useState(1);

  useEffect(() => {
    setBackdropOpacity(1);
  }, [objectId]);

  const handleCloudSaveButtonClick = () => {
    setGameOptionsInitialCategory("save_backups");
    setShowGameOptionsModal(true);
  };

  const handleEditGameClick = () => {
    setGameOptionsInitialCategory("assets");
    setShowGameOptionsModal(true);
  };

  const isCustomGame = game?.shop === "custom";

  const ownHero = isCustomGame
    ? game?.libraryHeroImageUrl || game?.iconUrl || ""
    : getImageWithCustomPriority(
        game?.customHeroImageUrl,
        shopDetails?.assets?.libraryHeroImageUrl
      );
  // A Medusa: o fundo tenta a arte do próprio jogo; se não existir ou falhar ao carregar, usa a de
  // um jogo parecido (esmaecida). Nunca mostra o ícone de imagem quebrada.
  const [failedHero, setFailedHero] = useState<string | null>(null);
  const ownHeroOk = ownHero && ownHero !== failedHero ? ownHero : "";
  const similarHero = shopDetails?.assets?.fallbackArt?.image ?? null;
  const fallbackHero = !ownHeroOk && similarHero && similarHero !== failedHero ? similarHero : null;
  const heroImage = ownHeroOk || fallbackHero || "";
  // Jogo cuja única arte é a capa vertical (ex.: fora da Steam, capa da Wikipédia): fundo desfocado
  // com o pôster inteiro por cima, em vez de esticar a capa.
  const heroPoster =
    !isCustomGame && ownHeroOk && shopDetails?.assets?.artPoster && !game?.customHeroImageUrl
      ? shopDetails.assets.coverImageUrl || ownHeroOk
      : null;


  return (
    <div
      className={`game-details__wrapper ${hasNSFWContentBlocked ? "game-details__wrapper--blurred" : ""}`}
    >
      {/* Medusa: página do jogo em seções — capa imersiva com logo e gêneros; barra de ações;
          vitrine (capturas + resumo + ficha) ao lado da coluna de status; avaliações e requisitos;
          descrição completa ao lado de duração, idiomas e compatibilidade. */}
      <section className="game-details__container">
        <div className="game-details__hero">
          {heroImage && (
            <img
              key={heroImage}
              src={heroImage}
              className={`game-details__hero-image${fallbackHero ? " game-details__hero-image--fallback" : ""}${heroPoster ? " game-details__hero-image--poster-backdrop" : ""}`}
              alt={game?.title}
              onError={() => setFailedHero(heroImage)}
            />
          )}
          {heroPoster && (
            <img
              key={"poster:" + heroPoster}
              src={heroPoster}
              className="game-details__hero-poster"
              alt=""
              aria-hidden
            />
          )}

          <div
            className="game-details__hero-logo-backdrop"
            style={{ opacity: backdropOpacity }}
          >
            <div className="game-details__hero-content">
              <GameLogo game={game} shopDetails={shopDetails} />
            </div>
          </div>
        </div>

        <div className="game-details__hero-panel">
          <HeroPanel
            hidePlaytime
            stats={<GamePlayStats />}
            extraActions={
              game && (
                <button
                  type="button"
                  className="game-details__edit-custom-game-button"
                  onClick={handleEditGameClick}
                  title={t("edit_game_modal_button")}
                  aria-label={t("edit_game_modal_button")}
                >
                  <PencilIcon size={16} />
                </button>
              )
            }
          />
        </div>

        <div className={`game-page${shop === "custom" ? " game-page--custom" : ""}`}>
          <div className="game-page__main">
            <GameShowcase />
            {aboutTheGame && <GameDescription html={aboutTheGame} />}
            {/* Idiomas no lugar dos requisitos (que foram para a coluna lateral); as avaliações
                ficam no painel ao lado do vídeo. */}
            {(shop !== "custom" || shopDetails) && <GameLanguageSection split />}
          </div>

          <aside className="game-page__side">
            <GameAchievementsCard />
            <GameTranslationCard />
            {/* Todo jogo sincroniza os saves com o Drive ao fechar, inclusive os adicionados pelo .exe. */}
            <GameCloudCard onOpen={handleCloudSaveButtonClick} />
            {shop !== "custom" && <Sidebar parts={["hltb", "requirements", "protondb"]} />}
            {/* Jogo personalizado com o mesmo nome de um jogo da Steam: requisitos desse jogo. */}
            {shop === "custom" && shopDetails && <Sidebar parts={["requirements"]} />}
          </aside>
        </div>
      </section>
    </div>
  );
}
