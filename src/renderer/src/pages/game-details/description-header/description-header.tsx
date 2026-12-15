import { useTranslation } from "react-i18next";
import { useContext } from "react";
import { CalendarIcon, OrganizationIcon, TagIcon, ToolsIcon } from "@renderer/components/icons";
import { gameDetailsContext } from "@renderer/context";
import "./description-header.scss";

/** Medusa: faixa de fatos do jogo (lançamento, publicadora, desenvolvedora) no topo do conteúdo. */
export function DescriptionHeader() {
  const { shopDetails } = useContext(gameDetailsContext);
  const { t } = useTranslation("game_details");

  if (!shopDetails) return null;

  const publisher = Array.isArray(shopDetails.publishers) ? shopDetails.publishers[0] : null;
  const developers = (shopDetails as { developers?: string[] }).developers;
  const developer = Array.isArray(developers) ? developers[0] : null;
  const genres = (shopDetails as { genres?: { description?: string }[] }).genres;
  const genreText = Array.isArray(genres)
    ? genres
        .map((genre) => genre?.description)
        .filter(Boolean)
        .slice(0, 3)
        .join(" · ")
    : "";

  return (
    <div className="description-header">
      {shopDetails.release_date?.date && (
        <div className="description-header__fact">
          <CalendarIcon size={14} />
          <span>
            {t("release_date", {
              date: shopDetails.release_date.date,
            })}
          </span>
        </div>
      )}

      {publisher && (
        <div className="description-header__fact">
          <OrganizationIcon size={14} />
          <span>{t("publisher", { publisher })}</span>
        </div>
      )}

      {genreText && (
        <div className="description-header__fact">
          <TagIcon size={14} />
          <span>{genreText}</span>
        </div>
      )}

      {developer && developer !== publisher && (
        <div className="description-header__fact">
          <ToolsIcon size={14} />
          <span>{developer}</span>
        </div>
      )}
    </div>
  );
}
