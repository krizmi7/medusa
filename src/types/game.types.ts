export type GameShop = "steam" | "custom";

export type ShortcutLocation = "desktop" | "start_menu";

/** De onde veio a prova de uma conquista. Os tipos nunca se confundem na interface. */
export type AchievementOrigin = "medusa-local" | "goldberg" | "emulador" | "steam-importado";

export interface UnlockedAchievement {
  name: string;
  unlockTime: number;
  /** Ausente nas conquistas registradas antes de a Medusa guardar a origem. */
  origin?: AchievementOrigin;
}

/** Quanto falta para uma conquista de contagem, como o emulador gravou ("12 de 20"). */
export interface AchievementProgress {
  value: number;
  max: number;
}

export interface SteamAchievement {
  name: string;
  displayName: string;
  description?: string;
  icon: string;
  icongray: string;
  hidden: boolean;
  points?: number;
  /** % de jogadores da Steam que desbloquearam (usado para raridade e ordenação). */
  percent?: number;
}

export interface UserAchievement extends SteamAchievement {
  unlocked: boolean;
  unlockTime: number | null;
  origin?: AchievementOrigin;
  /** Só nas bloqueadas. */
  progress?: AchievementProgress;
}

/** Resumo público das análises de um jogo na loja Steam (sem login). */
export interface SteamReviewScore {
  /** 1 (extremamente negativas) a 9 (extremamente positivas); 0 = poucas análises. */
  score: number;
  /** Porcentagem de análises positivas (0–100). */
  positivePercent: number;
  totalReviews: number;
}

export interface SteamReviewSummary {
  appId: string;
  /** Todas as análises, em todos os idiomas. */
  overall: SteamReviewScore;
  /** Só as análises no idioma do launcher (quando diferente de inglês e houver análises). */
  language: (SteamReviewScore & { code: string }) | null;
  fetchedAt: number;
}
