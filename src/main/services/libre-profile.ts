import { exportProgression, mergeRemoteProgression } from "./progression";
import { app, net } from "electron";
import fs from "node:fs/promises";
import path from "node:path";
import { createHash, randomUUID } from "node:crypto";
import { db, gameAchievementsSublevel, gamesSublevel } from "@main/level";
import { ASSETS_PATH } from "@main/constants";
import type { Game, GameAchievement } from "@types";
import { getLocalUser, updateLocalUser } from "./user/local-user";
import { isOnline } from "./connectivity";
import { logger } from "./logger";
import { driveConfigPath, driveRun, preferences } from "./libre-runtime";
import { DRIVE_ROOT } from "./drive-folder";

/** Perfil do Medusa: salvo primeiro no PC; o arquivo PERFIL.json no Google Drive é uma cópia. */
export interface FeaturedAchievement {
  id: string;
  name: string;
  displayName: string;
  description?: string;
  icon: string;
  gameTitle: string;
  unlockTime: number | null;
}

/** Aparência do banner: "original" (brilho da imagem) ou "escuro" (imagem suavizada atrás do perfil). */
export type BannerStyle = "original" | "escuro";
const isBannerStyle = (value: unknown): value is BannerStyle => value === "original" || value === "escuro";

interface ProfileExtra {
  featured: FeaturedAchievement[];
  /** "Sobre mim" curto, mostrado embaixo do nickname. */
  bio?: string;
  /** Jogo da vitrine ("loja:id"); sem ele, o perfil mostra o mais jogado. */
  favoriteGame?: { key: string; title: string } | null;
  /** Fundo da página do perfil (imagem ou GIF animado) — separado do banner do cabeçalho. */
  background?: string | null;
  bannerStyle?: BannerStyle;
  updatedAt?: number;
  syncedAt?: number;
  /** MD5 do PERFIL.json que está no Drive (último enviado ou baixado): evita transferências repetidas. */
  remoteMd5?: string;
}

export interface LibreProfile {
  nickname: string;
  avatar: string | null;
  banner: string | null;
  background: string | null;
  bannerStyle: BannerStyle;
  featured: FeaturedAchievement[];
  bio: string;
  favoriteGame: { key: string; title: string } | null;
  updatedAt: number | null;
  syncedAt: number | null;
}

/** Formato do arquivo PERFIL.json no Google Drive. */
interface ProfileFile {
  formato: "hydra-livre-perfil";
  versao: 1;
  nickname: string;
  avatar: string | null;
  banner: string | null;
  /** Medusa: fundo da página do perfil (opcional — arquivos antigos não têm). */
  fundo?: string | null;
  /** Medusa: aparência do banner (opcional — arquivos antigos não têm). */
  estilo_banner?: BannerStyle;
  conquistas_destaque: {
    id: string;
    jogo: string;
    nome: string;
    descricao?: string;
    icone: string;
    desbloqueada_em: string | null;
  }[];
  atualizado_em: string;
  /** Medusa: "Sobre mim" e jogo da vitrine (opcionais — arquivos antigos não têm). */
  sobre?: string;
  jogo_favorito?: { id: string; titulo: string } | null;
  /** Medusa: livro de registros de XP (nível local). Junta-se ao local por união. */
  progressao?: unknown;
}

const EXTRA_KEY = "libre.profile";
const ACCOUNT_KEY = "libre.drive.account";
const REMOTE_FILE = DRIVE_ROOT + "/PERFIL.json";
const MAX_FEATURED = 6;
const MAX_IMAGE_BYTES = 8 * 1024 * 1024;
/** GIF animado (fundo do perfil no estilo das lojas de PC) pode ser maior. */
const MAX_GIF_BYTES = 20 * 1024 * 1024;
const limitFor = (extensionOrMime: string) => (/gif/i.test(extensionOrMime) ? MAX_GIF_BYTES : MAX_IMAGE_BYTES);
const MIME: Record<string, string> = {
  ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".gif": "image/gif", ".webp": "image/webp",
};

async function readExtra(): Promise<ProfileExtra> {
  try {
    return (await db.get<string, ProfileExtra>(EXTRA_KEY, { valueEncoding: "json" })) ?? { featured: [] };
  } catch {
    return { featured: [] };
  }
}
const writeExtra = (extra: ProfileExtra) => db.put<string, ProfileExtra>(EXTRA_KEY, extra, { valueEncoding: "json" });

export async function getProfile(): Promise<LibreProfile> {
  const user = await getLocalUser();
  const extra = await readExtra();
  return {
    nickname: user.displayName,
    avatar: user.profileImageUrl,
    banner: user.backgroundImageUrl,
    background: extra.background ?? null,
    bannerStyle: extra.bannerStyle ?? "original",
    featured: extra.featured ?? [],
    bio: extra.bio ?? "",
    favoriteGame: extra.favoriteGame ?? null,
    updatedAt: extra.updatedAt ?? null,
    syncedAt: extra.syncedAt ?? null,
  };
}

/** Todas as conquistas desbloqueadas da biblioteca (para escolher as da vitrine). */
export async function listUnlockedAchievements(): Promise<FeaturedAchievement[]> {
  const result: FeaturedAchievement[] = [];
  for (const [key, entry] of (await gameAchievementsSublevel.iterator().all()) as [string, GameAchievement][]) {
    if (!entry?.unlockedAchievements?.length) continue;
    const game = (await gamesSublevel.get(key).catch(() => null)) as Game | null;
    if (game?.isDeleted) continue;
    for (const unlocked of entry.unlockedAchievements) {
      const definition = entry.achievements?.find((item) => item.name.toUpperCase() === unlocked.name.toUpperCase());
      result.push({
        id: key + ":" + unlocked.name,
        name: unlocked.name,
        displayName: definition?.displayName ?? unlocked.name,
        description: definition?.description,
        icon: definition?.icon ?? "",
        gameTitle: game?.title ?? key,
        unlockTime: unlocked.unlockTime ?? null,
      });
    }
  }
  return result.sort((a, b) => (b.unlockTime ?? 0) - (a.unlockTime ?? 0)).slice(0, 1000);
}

/** Total de conquistas de cada jogo ("loja:id" → quantidade), para "x / y conquistas" no perfil. */
export async function achievementTotals(): Promise<Record<string, number>> {
  const totals: Record<string, number> = {};
  for (const [key, entry] of (await gameAchievementsSublevel.iterator().all()) as [string, GameAchievement][]) {
    totals[key] = entry?.achievements?.length ?? 0;
  }
  return totals;
}

async function persistImage(source: string): Promise<string> {
  const extension = path.extname(source).toLowerCase();
  if (!MIME[extension]) throw Error("Formato de imagem não suportado (use PNG, JPG, GIF ou WEBP).");
  if ((await fs.stat(source)).size > limitFor(extension)) {
    throw Error(extension === ".gif" ? "GIF grande demais (máximo 20 MB)." : "Imagem grande demais (máximo 8 MB).");
  }
  await fs.mkdir(ASSETS_PATH, { recursive: true });
  const dest = path.join(ASSETS_PATH, randomUUID() + extension);
  await fs.copyFile(source, dest);
  return "local:" + dest;
}

export interface SaveProfileInput {
  nickname?: string;
  avatarPath?: string | null;
  bannerPath?: string | null;
  backgroundPath?: string | null;
  bannerStyle?: BannerStyle;
  featured?: string[];
  bio?: string;
  /** "loja:id" de um jogo da biblioteca, ou null para voltar ao automático. */
  favoriteGame?: string | null;
}

/** Salva no PC e, com o Drive ligado, envia o PERFIL.json (substitui o anterior). */
export async function saveProfile(input: SaveProfileInput) {
  const patch: { displayName?: string; profileImageUrl?: string | null; backgroundImageUrl?: string | null } = {};
  if (typeof input.nickname === "string") {
    const nickname = input.nickname.trim();
    if (!nickname) throw Error("O nickname não pode ficar vazio.");
    patch.displayName = nickname.slice(0, 64);
  }
  if (input.avatarPath !== undefined) patch.profileImageUrl = input.avatarPath === null ? null : await persistImage(input.avatarPath);
  if (input.bannerPath !== undefined) patch.backgroundImageUrl = input.bannerPath === null ? null : await persistImage(input.bannerPath);
  await updateLocalUser(patch);

  const extra = await readExtra();
  if (input.backgroundPath !== undefined) {
    extra.background = input.backgroundPath === null ? null : await persistImage(input.backgroundPath);
  }
  if (isBannerStyle(input.bannerStyle)) extra.bannerStyle = input.bannerStyle;
  if (Array.isArray(input.featured)) {
    const known = new Map((await listUnlockedAchievements()).map((item) => [item.id, item]));
    const previous = new Map((extra.featured ?? []).map((item) => [item.id, item]));
    // Conquistas vindas de outro PC (sem dados locais) continuam valendo pelo que veio no PERFIL.
    extra.featured = input.featured.slice(0, MAX_FEATURED)
      .map((id) => known.get(id) ?? previous.get(id))
      .filter((item): item is FeaturedAchievement => !!item);
  }
  if (typeof input.bio === "string") extra.bio = input.bio.replace(/\s+/g, " ").trim().slice(0, 200);
  if (input.favoriteGame === null) extra.favoriteGame = null;
  else if (typeof input.favoriteGame === "string") {
    const game = (await gamesSublevel.get(input.favoriteGame).catch(() => null)) as Game | null;
    if (!game || game.isDeleted) throw Error("Esse jogo não está na biblioteca.");
    extra.favoriteGame = { key: input.favoriteGame, title: game.title };
  }
  extra.updatedAt = Date.now();
  await writeExtra(extra);

  let drive: { status: "desligado" | "enviado" | "erro" | "pendente"; message?: string } = { status: "desligado" };
  if ((await driveAvailable()) && !(await isOnline())) {
    // Sem internet: fica salvo aqui; o envio acontece sozinho quando a conexão voltar.
    drive = { status: "pendente" };
  } else if (await driveAvailable()) {
    try {
      await pushProfile();
      drive = { status: "enviado" };
    } catch (error) {
      logger.error("Perfil: envio ao Google Drive", error);
      drive = { status: "erro", message: (error instanceof Error ? error.message : String(error)).split("\n")[0] };
    }
  }
  return { profile: await getProfile(), drive };
}

async function driveAvailable() {
  return (await preferences()).drive;
}

async function toPortable(url: string | null): Promise<string | null> {
  if (!url) return null;
  if (/^https?:\/\//i.test(url) || url.startsWith("data:")) return url;
  if (url.startsWith("local:")) {
    const file = decodeURI(url.slice("local:".length));
    const mime = MIME[path.extname(file).toLowerCase()] ?? "image/png";
    try {
      const data = await fs.readFile(file);
      if (data.length > limitFor(mime)) return null;
      return "data:" + mime + ";base64," + data.toString("base64");
    } catch {
      return null;
    }
  }
  return null;
}

async function fromPortable(value: string | null): Promise<string | null> {
  if (!value) return null;
  if (/^https?:\/\//i.test(value)) return value;
  const match = /^data:(image\/(?:png|jpeg|gif|webp));base64,([A-Za-z0-9+/=]+)$/.exec(value);
  if (!match) return null;
  const extension = { "image/png": ".png", "image/jpeg": ".jpg", "image/gif": ".gif", "image/webp": ".webp" }[match[1]]!;
  const data = Buffer.from(match[2], "base64");
  if (!data.length || data.length > limitFor(match[1])) return null;
  await fs.mkdir(ASSETS_PATH, { recursive: true });
  const dest = path.join(ASSETS_PATH, randomUUID() + extension);
  await fs.writeFile(dest, data);
  return "local:" + dest;
}

/** Gera o PERFIL.json com os dados locais e envia ao Drive. */
export async function pushProfile() {
  const profile = await getProfile();
  const updatedAt = profile.updatedAt ?? Date.now();
  const file: ProfileFile = {
    formato: "hydra-livre-perfil",
    versao: 1,
    nickname: profile.nickname,
    avatar: await toPortable(profile.avatar),
    banner: await toPortable(profile.banner),
    fundo: profile.background ? await toPortable(profile.background) : undefined,
    estilo_banner: profile.bannerStyle,
    conquistas_destaque: profile.featured.map((item) => ({
      id: item.id, jogo: item.gameTitle, nome: item.displayName, descricao: item.description, icone: item.icon,
      desbloqueada_em: item.unlockTime ? new Date(item.unlockTime).toISOString() : null,
    })),
    atualizado_em: new Date(updatedAt).toISOString(),
    sobre: profile.bio || undefined,
    jogo_favorito: profile.favoriteGame ? { id: profile.favoriteGame.key, titulo: profile.favoriteGame.title } : undefined,
    progressao: await exportProgression(),
  };
  const content = JSON.stringify(file, null, 2);
  const md5 = createHash("md5").update(content).digest("hex");
  const extra = await readExtra();
  if (extra.remoteMd5 === md5) {
    // O Drive já tem exatamente este conteúdo: nada a enviar.
    await writeExtra({ ...extra, updatedAt, syncedAt: updatedAt });
    return;
  }
  const temp = path.join(app.getPath("temp"), "PERFIL-" + randomUUID() + ".json");
  try {
    await fs.writeFile(temp, content);
    await driveRun(["copyto", temp, REMOTE_FILE]);
  } finally {
    await fs.rm(temp, { force: true });
  }
  await writeExtra({ ...(await readExtra()), updatedAt, syncedAt: updatedAt, remoteMd5: md5 });
  logger.info("Perfil enviado ao Google Drive");
}

/**
 * Procura o PERFIL.json no Drive e aplica no PC quando ele for o mais novo
 * (ou sempre, com force). Sem arquivo no Drive, envia o perfil local.
 */
export async function pullProfile({ force = false } = {}): Promise<"baixado" | "enviado" | "em-dia" | "desligado"> {
  if (!(await driveAvailable())) return "desligado";
  // Consulta barata primeiro: se o MD5 no Drive é o mesmo já conhecido, não baixa nada.
  const known = await readExtra();
  if (!force && known.remoteMd5) {
    try {
      const listing = JSON.parse(await driveRun(["lsjson", DRIVE_ROOT, "--files-only", "--hash"])) as
        { Name: string; Hashes?: { md5?: string; MD5?: string } }[];
      const entry = listing.find((item) => item.Name === "PERFIL.json");
      const remoteMd5 = entry?.Hashes?.md5 ?? entry?.Hashes?.MD5;
      if (entry && remoteMd5?.toLowerCase() === known.remoteMd5) {
        if (known.updatedAt && known.updatedAt !== known.syncedAt) {
          await pushProfile();
          return "enviado";
        }
        return "em-dia";
      }
    } catch (error) {
      logger.warn("Perfil: consulta rápida falhou, baixando o arquivo", error);
    }
  }
  let raw: string;
  try {
    raw = await driveRun(["cat", REMOTE_FILE]);
  } catch (error) {
    const text = String((error as { stderr?: string }).stderr ?? (error as Error).message ?? error);
    if (!/not found|doesn't exist|directory not found|object not found/i.test(text) && (error as { code?: number }).code !== 3) throw error;
    raw = "";
  }
  const local = await getProfile();
  if (!raw.trim()) {
    await pushProfile();
    return "enviado";
  }
  const remote = JSON.parse(raw) as ProfileFile;
  if (remote.formato !== "hydra-livre-perfil") throw Error("O PERFIL.json do Drive não é do Medusa.");
  // XP de outros PCs entra sempre (união, sem duplicar). Se o Drive não tem o XP deste PC,
  // o perfil vai ser enviado de volta logo abaixo.
  const progress = await mergeRemoteProgression(remote.progressao).catch(() => ({ gained: false, remoteMissing: false }));

  const remoteTime = Date.parse(remote.atualizado_em) || 0;
  if (!force && local.updatedAt && local.updatedAt > remoteTime) {
    await pushProfile();
    return "enviado";
  }
  if (!force && local.updatedAt === remoteTime) {
    if (!progress.remoteMissing) return "em-dia";
    await pushProfile();
    return "enviado";
  }

  await updateLocalUser({
    displayName: (remote.nickname || local.nickname).slice(0, 64),
    profileImageUrl: await fromPortable(remote.avatar),
    backgroundImageUrl: await fromPortable(remote.banner),
  });
  await writeExtra({
    remoteMd5: createHash("md5").update(raw).digest("hex"),
    // Arquivo antigo (sem "fundo") não apaga o fundo deste PC.
    background: remote.fundo === undefined ? ((await readExtra()).background ?? null) : await fromPortable(remote.fundo),
    // Arquivo antigo (sem o estilo) não troca a escolha deste PC.
    bannerStyle: isBannerStyle(remote.estilo_banner) ? remote.estilo_banner : (await readExtra()).bannerStyle,
    bio: typeof remote.sobre === "string" ? remote.sobre.slice(0, 200) : "",
    favoriteGame:
      remote.jogo_favorito && typeof remote.jogo_favorito.id === "string"
        ? { key: remote.jogo_favorito.id, title: String(remote.jogo_favorito.titulo ?? "") }
        : null,
    featured: (remote.conquistas_destaque ?? []).slice(0, MAX_FEATURED).map((item) => ({
      id: item.id, name: item.id.split(":").pop() ?? item.nome, displayName: item.nome, description: item.descricao,
      icon: item.icone, gameTitle: item.jogo, unlockTime: item.desbloqueada_em ? Date.parse(item.desbloqueada_em) : null,
    })),
    updatedAt: remoteTime,
    syncedAt: remoteTime,
  });
  logger.info("Perfil baixado do Google Drive");
  // O PERFIL.json do Drive não tinha todo o XP deste PC: devolve a versão unida.
  if (progress.remoteMissing) await pushProfile().catch((error) => logger.warn("Perfil: reenvio do XP", error));
  return "baixado";
}

/**
 * Algo do perfil mudou fora da tela do perfil (ex.: XP novo): marca para envio e, se pedido e
 * com o Drive ligado e internet, envia agora.
 */
export async function markProfileChanged(push = false) {
  await writeExtra({ ...(await readExtra()), updatedAt: Date.now() });
  if (!push) return;
  try {
    if ((await driveAvailable()) && (await isOnline())) await pushProfile();
  } catch (error) {
    logger.warn("Perfil: envio após mudança falhou (fica para a próxima sincronização)", error);
  }
}

/** Ao abrir o launcher: alinha o perfil com o Drive em segundo plano. */
export async function syncProfileOnStart() {
  try {
    if (!(await isOnline())) return;
    const status = await pullProfile();
    if (status !== "desligado") {
      logger.info("Perfil na inicialização:", status);
      // Deixa o e-mail da conta pronto para a aba "Salvar no Drive".
      void lookupDriveAccount(null).catch(() => {});
    }
  } catch (error) {
    logger.error("Perfil: sincronização ao iniciar", error);
  }
}

const maskEmail = (email: string) => {
  const [user, domain] = email.split("@");
  if (!domain) return email;
  return user.slice(0, Math.min(4, Math.max(1, user.length - 2))) + "***@" + domain;
};

/** E-mail (mascarado) da conta Google: devolve o guardado na hora e confere de novo em segundo plano. */
export async function getDriveAccount(): Promise<{ email: string | null; cached: boolean }> {
  if (!(await driveAvailable())) return { email: null, cached: false };
  let cached: { email: string } | null = null;
  try { cached = await db.get<string, { email: string }>(ACCOUNT_KEY, { valueEncoding: "json" }); } catch { /* sem cache */ }
  if (cached?.email) {
    void lookupDriveAccount(cached).catch(() => {});
    return { email: cached.email, cached: true };
  }
  return lookupDriveAccount(cached);
}

async function lookupDriveAccount(cached: { email: string } | null): Promise<{ email: string | null; cached: boolean }> {
  const readToken = async () => {
    const conf = await fs.readFile(driveConfigPath, "utf8");
    const section = /\[pessoal\]([\s\S]*?)(?:\n\[|$)/.exec(conf)?.[1] ?? "";
    const line = /^\s*token\s*=\s*(\{.*\})\s*$/m.exec(section)?.[1];
    return line ? (JSON.parse(line) as { access_token: string; expiry?: string }) : null;
  };
  // 1) Dono do PERFIL.json (metadado "owner" do Rclone): funciona com a permissão drive.file.
  try {
    const listing = JSON.parse(await driveRun(["lsjson", "--metadata", "--files-only", DRIVE_ROOT, "--include", "PERFIL.json"])) as
      { Name: string; Metadata?: { owner?: string } }[];
    const owner = listing.find((item) => item.Name === "PERFIL.json")?.Metadata?.owner;
    if (owner && owner.includes("@")) {
      const email = maskEmail(owner);
      await db.put<string, { email: string }>(ACCOUNT_KEY, { email }, { valueEncoding: "json" });
      return { email, cached: false };
    }
  } catch (error) {
    logger.warn("Conta do Google Drive: metadados do PERFIL.json indisponíveis", error);
  }
  // 2) Plano B: API "about" do Drive com o token do Rclone.
  try {
    let token = await readToken();
    if (!token || (token.expiry && Date.parse(token.expiry) < Date.now() + 60_000)) {
      // Qualquer acesso pelo Rclone renova o token salvo no rclone.conf.
      await driveRun(["lsf", DRIVE_ROOT, "--max-depth", "1", "--dirs-only"]);
      token = await readToken();
    }
    if (!token) throw Error("token ausente");
    const response = await net.fetch("https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)", {
      headers: { Authorization: "Bearer " + token.access_token },
    });
    if (!response.ok) throw Error("HTTP " + response.status);
    const data = (await response.json()) as { user?: { emailAddress?: string } };
    if (!data.user?.emailAddress) throw Error("sem e-mail");
    const email = maskEmail(data.user.emailAddress);
    await db.put<string, { email: string }>(ACCOUNT_KEY, { email }, { valueEncoding: "json" });
    return { email, cached: false };
  } catch (error) {
    logger.warn("Conta do Google Drive: e-mail indisponível", error);
    return { email: cached?.email ?? null, cached: true };
  }
}

export async function forgetDriveAccount() {
  await db.del(ACCOUNT_KEY).catch(() => {});
}
