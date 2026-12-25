import {
  AchievementCustomNotificationPosition,
  AchievementNotificationInfo,
} from "@types";
import cn from "classnames";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { MedalIcon } from "@phosphor-icons/react";
import { EyeClosedIcon } from "@renderer/components/icons";
import { BRAND_ICON_DATA_URL } from "@shared";
import "./achievement-notification.scss";
import { l } from "@shared/l";

interface AchievementNotificationProps {
  position: AchievementCustomNotificationPosition;
  achievement: AchievementNotificationInfo;
  isClosing: boolean;
}

/**
 * A Medusa — aviso de conquista no estilo dos consoles Xbox: um círculo com o troféu surge com um
 * "pop" e um anel de luz, a pílula se abre para o lado revelando o texto e o troféu gira para mostrar
 * o ícone da conquista. Ao fechar, a pílula recolhe de volta para o círculo.
 *
 * Desempenho: só transform/opacity/clip-path em CSS (nada de JS por quadro, nada de animar largura).
 */
export function AchievementNotificationItem({
  position,
  achievement,
  isClosing,
}: Readonly<AchievementNotificationProps>) {
  const { t } = useTranslation("achievement");
  const base = "achievement-notification";
  const [iconFailed, setIconFailed] = useState(false);
  useEffect(() => setIconFailed(false), [achievement.iconUrl]);

  // A foto/logo da Medusa nunca aparece no aviso: sem ícone próprio da conquista (ou do jogo), o
  // círculo mostra só o troféu e não gira.
  const iconUrl =
    achievement.iconUrl && achievement.iconUrl !== BRAND_ICON_DATA_URL && !iconFailed
      ? achievement.iconUrl
      : null;

  const headings = {
    achievement: t("achievement_unlocked"),
    level: l("Subiu de nível"),
    platinum: l("Platina conquistada"),
    restart: l("Reinicie o jogo"),
  };
  const heading =
    headings[
      achievement.isPlatinum ? "platinum" : (achievement.kind ?? "achievement")
    ];

  return (
    <div
      className={cn(base, `${base}--${position}`, {
        [`${base}--closing`]: isClosing,
        [`${base}--hidden`]: achievement.isHidden,
        [`${base}--rare`]: achievement.isRare,
        [`${base}--platinum`]: achievement.isPlatinum,
        [`${base}--level`]: achievement.kind === "level",
        [`${base}--trophy-only`]: !iconUrl,
      })}
    >
      <div className={`${base}__toast`}>
        <div className={`${base}__pill`}>
          <span className={`${base}__shine`} aria-hidden="true" />
          <div className={`${base}__text`}>
            <p className={`${base}__heading`}>
              <span>{heading}</span>
              {achievement.rarity && (
                <span className={`${base}__rarity`} data-rarity={achievement.rarity.id}>
                  {" · "}
                  {achievement.rarity.label}
                </span>
              )}
            </p>
            <p className={`${base}__title`}>
              {achievement.isHidden && (
                <span className={`${base}__hidden-icon`}>
                  <EyeClosedIcon size={14} />
                </span>
              )}
              {achievement.title}
            </p>
            {achievement.description && <p className={`${base}__description`}>{achievement.description}</p>}
          </div>
          {achievement.points !== undefined && (
            <span className={`${base}__points`}>
              <MedalIcon weight="fill" className={`${base}__points-icon`} />
              {achievement.points}
              {achievement.xp !== undefined && " XP"}
            </span>
          )}
        </div>

        <div className={`${base}__badge`}>
          <span className={`${base}__ring`} aria-hidden="true" />
          <div className={`${base}__flip`}>
            <span className={`${base}__trophy`} aria-hidden="true" />
            {iconUrl && (
              <img
                className={`${base}__icon`}
                src={iconUrl}
                alt=""
                onError={() => setIconFailed(true)}
              />
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
