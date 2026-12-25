import type { AchievementOrigin, UserAchievement } from "@types";
import { l, locale, msg } from "@shared/l";

/** Os três tipos de conquista nunca se confundem: nome, explicação e cor próprios. */
export const ACHIEVEMENT_ORIGINS: Record<
  AchievementOrigin,
  { label: string; hint: string; tone: "medusa" | "emulator" | "steam" }
> = {
  "medusa-local": {
    label: msg("Local da Medusa"),
    hint: msg("comprovada pelo save ou pelo jogo"),
    tone: "medusa",
  },
  goldberg: {
    label: "Goldberg",
    hint: msg("registrada pelo emulador"),
    tone: "emulator",
  },
  emulador: {
    label: msg("Emulador"),
    hint: msg("registrada pelo emulador"),
    tone: "emulator",
  },
  "steam-importado": {
    label: "Steam",
    hint: msg("cópia do que a Steam guarda"),
    tone: "steam",
  },
};

/** Mesmas faixas de libre/progression.cjs. */
const TIERS = [
  { min: 50, label: msg("Comum") },
  { min: 25, label: msg("Incomum") },
  { min: 10, label: msg("Rara") },
  { min: 3, label: msg("Épica") },
  { min: 1, label: msg("Lendária") },
  { min: 0, label: msg("Mítica") },
];

const formatPercent = (percent: number) =>
  percent.toLocaleString(locale(), { maximumFractionDigits: 1 });

export function getRarityText(percent: number | null | undefined) {
  if (typeof percent !== "number" || !Number.isFinite(percent)) return "";

  const tier = TIERS.find((item) => percent >= item.min) ?? TIERS[5];

  return l("{{tier}}, {{percent}}% dos jogadores", {
    tier: l(tier.label),
    percent: formatPercent(percent),
  });
}

export function getPercentText(percent: number | null | undefined) {
  return typeof percent === "number" && Number.isFinite(percent)
    ? `${formatPercent(percent)}%`
    : "";
}

export function getUnlockText(time: number | null | undefined) {
  if (!time) return "";

  // Alguns arquivos de emulador guardam segundos, outros milissegundos.
  const date = new Date(time > 1e12 ? time : time * 1000);
  if (Number.isNaN(date.getTime())) return "";

  return date.toLocaleString(locale(), {
    day: "2-digit",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Oculta e ainda bloqueada: não revela o que é. */
export const isSecret = (achievement: UserAchievement) =>
  achievement.hidden && !achievement.unlocked && !achievement.description;

/** Desbloqueadas primeiro (mais novas antes); depois as mais fáceis de conseguir. */
export function sortAchievements(achievements: UserAchievement[]) {
  return [...achievements].sort((a, b) => {
    if (a.unlocked !== b.unlocked) return a.unlocked ? -1 : 1;
    if (a.unlocked) return (b.unlockTime ?? 0) - (a.unlockTime ?? 0);
    return (b.percent ?? -1) - (a.percent ?? -1);
  });
}
