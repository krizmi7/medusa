import type { Downloader } from "@shared";
import type {
  AchievementProgress,
  GameShop,
  SteamAchievement,
  UnlockedAchievement,
} from "./game.types";
import type { DownloadStatus } from "./download.types";

export interface Auth {
  accessToken: string;
  refreshToken: string;
  tokenExpirationTimestamp: number;
}

export interface User {
  id: string;
  displayName: string;
  profileImageUrl: string | null;
  backgroundImageUrl: string | null;
  /* Local-only profile fields (no remote account) */
  username?: string;
  bio?: string;
  profileVisibility?: "PUBLIC" | "PRIVATE" | "FRIENDS";
}

export interface Game {
  title: string;
  iconUrl: string | null;
  libraryHeroImageUrl: string | null;
  logoImageUrl: string | null;
  customIconUrl?: string | null;
  customLogoImageUrl?: string | null;
  customHeroImageUrl?: string | null;
  /** Capa vertical escolhida pelo usuário (biblioteca e janela de abertura). */
  customCoverImageUrl?: string | null;
  /** AppID da Steam descoberto para jogos personalizados (imagens, conquistas, avaliações). */
  libreSteamAppId?: string;
  /** Identificação na Steam de um jogo adicionado pelo .exe (resultado e motivo, para a página do jogo). */
  libreIdentify?: {
    status: "ok" | "none" | "offline";
    source: string | null;
    term: string | null;
    reason: string;
    at: number;
    sig: string;
  };
  /** Tempo de jogo por PC (para não perder nem duplicar horas na sincronização). Ver playtime-ledger.ts. */
  libreTempo?: {
    base: number;
    devices: Record<string, number>;
    floor: number;
    shown: number;
  };
  /** Entrada repetida que foi juntada a outra: chave "loja:id" da que ficou (esta fica como removida). */
  libreUnitedInto?: string;
  originalIconPath?: string | null;
  originalLogoPath?: string | null;
  originalHeroPath?: string | null;
  customOriginalIconPath?: string | null;
  customOriginalLogoPath?: string | null;
  customOriginalHeroPath?: string | null;
  customOriginalCoverPath?: string | null;
  playTimeInMilliseconds: number;
  unsyncedDeltaPlayTimeInMilliseconds?: number;
  lastTimePlayed: Date | null;
  addedToLibraryAt?: Date | null;
  objectId: string;
  shop: GameShop;
  remoteId: string | null;
  collectionIds?: string[];
  isDeleted: boolean;
  winePrefixPath?: string | null;
  protonPath?: string | null;
  executablePath?: string | null;
  /** Onde o jogo estava quando os arquivos dele sumiram do PC. */
  missingExecutablePath?: string | null;
  launchOptions?: string | null;
  autoRunMangohud?: boolean | null;
  autoRunGamemode?: boolean | null;
  favorite?: boolean;
  achievementCount?: number;
  unlockedAchievementCount?: number;
  automaticCloudSync?: boolean;
  hasManuallyUpdatedPlaytime?: boolean;
  newDownloadOptionsCount?: number;
  installedSizeInBytes?: number | null;
  installerSizeInBytes?: number | null;
  steamShortcutAppId?: number;
}

export interface Download {
  shop: GameShop;
  objectId: string;
  uri: string;
  folderName: string | null;
  downloadPath: string;
  progress: number;
  downloader: Downloader;
  bytesDownloaded: number;
  fileSize: number | null;
  shouldSeed: boolean;
  status: DownloadStatus | null;
  queued: boolean;
  pinnedToHero?: boolean;
  /** Quando o download começou. */
  timestamp: number;
  /** Quando terminou (não existe nos downloads antigos). */
  finishedAt?: number;
  /** A pessoa tirou da lista de terminados: os arquivos continuam no disco. */
  dismissed?: boolean;
  extracting: boolean;
  extractionProgress?: number;
  automaticallyExtract: boolean;
  automaticallyDeleteArchiveFiles: boolean;
  fileIndices?: number[];
  selectedFilesSize?: number | null;
}

export interface DownloadLayoutState {
  version: 1;
  queueOrder: string[];
  pausedOrder: string[];
}

export interface GameAchievement {
  achievements: SteamAchievement[];
  unlockedAchievements: UnlockedAchievement[];
  updatedAt: number | undefined;
  language: string | undefined;
  /** Último "Resetar conquistas": as do Drive anteriores a esta data não voltam. */
  resetAt?: number;
  /** Progresso das conquistas de contagem, pelo nome. */
  progress?: Record<string, AchievementProgress>;
}

export type AchievementCustomNotificationPosition =
  | "top-left"
  | "top-center"
  | "top-right"
  | "bottom-left"
  | "bottom-center"
  | "bottom-right";

export interface DownloadDirectoryPreference {
  path: string;
  createdAt: string;
  source: "manual" | "auto";
}

export interface UserPreferences {
  downloadsPath?: string | null;
  downloadDirectories?: DownloadDirectoryPreference[];
  optionalDownloadsPaths?: string[];
  ggDealsApiKey?: string | null;
  language?: string;
  realDebridApiToken?: string | null;
  premiumizeApiToken?: string | null;
  allDebridApiToken?: string | null;
  torBoxApiToken?: string | null;
  preferQuitInsteadOfHiding?: boolean;
  runAtStartup?: boolean;
  startMinimized?: boolean;
  launchToLibraryPage?: boolean;
  launchInBigPicture?: boolean;
  /** Medusa: janela compacta e sem tarefas de fundo dispensáveis. */
  liteMode?: boolean;
  disableNsfwAlert?: boolean;
  enableAutoInstall?: boolean;
  seedAfterDownloadComplete?: boolean;
  showHiddenAchievementsDescription?: boolean;
  showDownloadSpeedInMegabits?: boolean;
  downloadNotificationsEnabled?: boolean;
  repackUpdatesNotificationsEnabled?: boolean;
  achievementNotificationsEnabled?: boolean;
  achievementCustomNotificationsEnabled?: boolean;
  achievementCustomNotificationPosition?: AchievementCustomNotificationPosition;
  achievementSoundVolume?: number;
  showDownloadSpeedInMegabytes?: boolean;
  extractFilesByDefault?: boolean;
  deleteArchiveFilesAfterExtractionByDefault?: boolean;
  enableSteamAchievements?: boolean;
  autoplayGameTrailers?: boolean;
  hideToTrayOnGameStart?: boolean;
  enableNewDownloadOptionsBadges?: boolean;
  createStartMenuShortcut?: boolean;
  maxDownloadSpeedBytesPerSecond?: number | null;
  defaultProtonPath?: string | null;
  autoRunMangohud?: boolean;
  autoRunGamemode?: boolean;
}

export interface ScreenState {
  x?: number;
  y?: number;
  height: number;
  width: number;
  isMaximized: boolean;
}

/** Medusa — item da biblioteca na janela do Modo Lite (só o necessário para listar e jogar). */
export interface LiteGame {
  id: string;
  shop: GameShop;
  objectId: string;
  title: string;
  iconUrl: string | null;
  executablePath: string | null;
  launchOptions: string | null;
  playTimeInMilliseconds: number;
  lastTimePlayed: string | null;
  favorite: boolean;
  download: Pick<
    Download,
    "status" | "progress" | "queued" | "extracting" | "fileSize"
  > | null;
}
