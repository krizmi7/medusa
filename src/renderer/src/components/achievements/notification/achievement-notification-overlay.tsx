import { useCallback, useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import {
  AchievementCustomNotificationPosition,
  AchievementNotificationInfo,
} from "@types";
import {
  getAchievementSoundUrl,
  getAchievementSoundVolume,
} from "@renderer/helpers";
import { AchievementNotificationItem } from "./achievement-notification";

// A Medusa: 5 s na tela (a entrada leva ~1,1 s) + 450 ms de saída, com temporizadores simples
// (antes um requestAnimationFrame rodava a cada quadro, sem parar).
const NOTIFICATION_TIMEOUT = 5000;
const CLOSING_DURATION = 450;

const anchorByPosition: Record<
  AchievementCustomNotificationPosition,
  Pick<CSSProperties, "justifyContent" | "alignItems">
> = {
  "top-left": { justifyContent: "flex-start", alignItems: "flex-start" },
  "top-center": { justifyContent: "center", alignItems: "flex-start" },
  "top-right": { justifyContent: "flex-end", alignItems: "flex-start" },
  "bottom-left": { justifyContent: "flex-start", alignItems: "flex-end" },
  "bottom-center": { justifyContent: "center", alignItems: "flex-end" },
  "bottom-right": { justifyContent: "flex-end", alignItems: "flex-end" },
};

export function AchievementNotificationOverlay() {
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

  const playAudio = useCallback(async () => {
    const soundUrl = await getAchievementSoundUrl();
    const volume = await getAchievementSoundVolume();
    const audio = new Audio(soundUrl);
    audio.volume = volume;
    audio.play();
  }, []);

  useEffect(() => {
    const unsubscribe = window.electron.onInAppAchievementUnlocked(
      (nextPosition, nextAchievements) => {
        if (!nextAchievements?.length) return;
        if (nextPosition) setPosition(nextPosition);
        setAchievements((current) => current.concat(nextAchievements));
        playAudio();
      }
    );

    return () => unsubscribe();
  }, [playAudio]);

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
    if (!hasAchievementsPending) return;

    setIsClosing(false);
    setIsVisible(true);

    window.clearTimeout(closingAnimation.current);
    window.clearTimeout(achievementAnimation.current);
    achievementAnimation.current = window.setTimeout(startAnimateClosing, NOTIFICATION_TIMEOUT);
  }, [hasAchievementsPending, startAnimateClosing, currentAchievement]);

  useEffect(() => {
    if (achievements.length) {
      setCurrentAchievement(achievements[0]);
    }
  }, [achievements]);

  if (!isVisible || !currentAchievement) return null;

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        display: "flex",
        pointerEvents: "none",
        zIndex: 999999,
        ...anchorByPosition[position],
      }}
    >
      <AchievementNotificationItem
        achievement={currentAchievement}
        isClosing={isClosing}
        position={position}
      />
    </div>
  );
}
