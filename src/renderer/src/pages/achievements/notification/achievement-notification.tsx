import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AchievementCustomNotificationPosition,
  AchievementNotificationInfo,
} from "@types";
import {
  injectCustomCss,
  removeCustomCss,
  getAchievementSoundUrl,
  getAchievementSoundVolume,
} from "@renderer/helpers";
import { BRAND_ICON_DATA_URL } from "@shared";
import { AchievementNotificationItem } from "@renderer/components/achievements/notification/achievement-notification";
import { levelDBService } from "@renderer/services/leveldb.service";
import app from "../../../app.scss?inline";
import styles from "../../../components/achievements/notification/achievement-notification.scss?inline";
import root from "react-shadow";

// A Medusa: 5 s na tela (a entrada leva ~1,1 s) + 450 ms de saída. Temporizadores simples: antes
// um requestAnimationFrame rodava a cada quadro, para sempre, na janela das conquistas.
const NOTIFICATION_TIMEOUT = 5000;
const CLOSING_DURATION = 450;

export function AchievementNotification() {
  const { t } = useTranslation("achievement");

  const [isClosing, setIsClosing] = useState(false);
  const [isVisible, setIsVisible] = useState(false);
  const [position, setPosition] =
    useState<AchievementCustomNotificationPosition>("top-left");

  const [achievements, setAchievements] = useState<
    AchievementNotificationInfo[]
  >([]);
  const [currentAchievement, setCurrentAchievement] =
    useState<AchievementNotificationInfo | null>(null);

  const achievementAnimation = useRef(-1);
  const closingAnimation = useRef(-1);

  const [shadowRootRef, setShadowRootRef] = useState<HTMLElement | null>(null);

  const playAudio = useCallback(async () => {
    try {
      const soundUrl = await getAchievementSoundUrl();
      const volume = await getAchievementSoundVolume();
      if (volume <= 0) return;
      const audio = new Audio(soundUrl);
      audio.volume = Math.min(1, volume);
      await audio.play();
    } catch (error) {
      console.error("Falha ao tocar o som da conquista", error);
    }
  }, []);

  useEffect(() => {
    const unsubscribe = window.electron.onCombinedAchievementsUnlocked(
      (gameCount, achievementCount, position) => {
        if (gameCount === 0 || achievementCount === 0) return;

        setPosition(position);

        setAchievements([
          {
            title: t("new_achievements_unlocked", {
              gameCount,
              achievementCount,
            }),
            isHidden: false,
            isRare: false,
            isPlatinum: false,
            iconUrl: BRAND_ICON_DATA_URL,
          },
        ]);
      }
    );

    return () => {
      unsubscribe();
    };
  }, [t]);

  useEffect(() => {
    const unsubscribe = window.electron.onAchievementUnlocked(
      (position, achievements) => {
        if (!achievements?.length) return;
        if (position) {
          setPosition(position);
        }

        setAchievements((ach) => ach.concat(achievements));
      }
    );

    return () => {
      unsubscribe();
    };
  }, []);

  // Depois de assinar os eventos acima (efeitos rodam em ordem): avisa que já pode receber. A
  // janela abre sob demanda e a primeira notificação só é enviada depois deste aviso.
  useEffect(() => {
    window.electron.achievementNotificationReady?.();
  }, []);

  // Um som para cada conquista que aparece na tela. O pedido para reiniciar não é uma conquista: sem som.
  useEffect(() => {
    if (currentAchievement && currentAchievement.kind !== "restart") void playAudio();
  }, [currentAchievement, playAudio]);

  const hasAchievementsPending = achievements.length > 0;

  const startAnimateClosing = useCallback(() => {
    window.clearTimeout(closingAnimation.current);
    window.clearTimeout(achievementAnimation.current);

    setIsClosing(true);

    closingAnimation.current = window.setTimeout(() => {
      setIsVisible(false);
      setAchievements((current) => current.slice(1));
    }, CLOSING_DURATION);
  }, []);

  useEffect(() => {
    if (hasAchievementsPending) {
      setIsClosing(false);
      setIsVisible(true);

      window.clearTimeout(closingAnimation.current);
      window.clearTimeout(achievementAnimation.current);
      achievementAnimation.current = window.setTimeout(startAnimateClosing, NOTIFICATION_TIMEOUT);
    }
  }, [hasAchievementsPending, startAnimateClosing, currentAchievement]);

  useEffect(() => {
    if (achievements.length) {
      setCurrentAchievement(achievements[0]);
    }
  }, [achievements]);

  const loadAndApplyTheme = useCallback(async () => {
    if (!shadowRootRef) return;
    const allThemes = (await levelDBService.values("themes")) as {
      isActive?: boolean;
      code?: string;
    }[];
    const activeTheme = allThemes.find((theme) => theme.isActive);
    if (activeTheme?.code) {
      injectCustomCss(activeTheme.code, shadowRootRef);
    } else {
      removeCustomCss(shadowRootRef);
    }
  }, [shadowRootRef]);

  useEffect(() => {
    loadAndApplyTheme();
  }, [loadAndApplyTheme]);

  useEffect(() => {
    const unsubscribe = window.electron.onCustomThemeUpdated(() => {
      loadAndApplyTheme();
    });

    return () => unsubscribe();
  }, [loadAndApplyTheme]);

  return (
    <root.div>
      <style type="text/css">
        {app} {styles}
      </style>
      <section ref={setShadowRootRef}>
        {isVisible && currentAchievement && (
          <AchievementNotificationItem
            achievement={currentAchievement}
            isClosing={isClosing}
            position={position}
          />
        )}
      </section>
    </root.div>
  );
}
