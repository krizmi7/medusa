import { useEffect, useMemo, useState } from "react";
import { Button, Modal, TextField } from "@renderer/components";
import { useLibrary } from "@renderer/hooks";
import {
  CheckCircleFillIcon,
  CheckCircleIcon,
  ImageIcon,
  PersonIcon,
  SearchIcon,
  TrashIcon,
  TrophyIcon,
} from "@renderer/components/icons";
import "./settings-profile.scss";
import { decimal, l, locale, msg } from "@shared/l";

export interface FeaturedAchievement {
  id: string;
  name: string;
  displayName: string;
  description?: string;
  icon: string;
  gameTitle: string;
  unlockTime: number | null;
}

export type BannerStyle = "original" | "escuro";

const BANNER_STYLES: { id: BannerStyle; label: string; hint: string }[] = [
  { id: "original", label: msg("Imagem original"), hint: msg("Mostra as cores e o brilho da imagem.") },
  { id: "escuro", label: msg("Imagem escurecida"), hint: msg("Deixa a imagem discreta, atrás do texto.") },
];

export interface LibreProfile {
  nickname: string;
  avatar: string | null;
  banner: string | null;
  /** Fundo da página do perfil (imagem ou GIF), separado do banner. */
  background: string | null;
  bannerStyle: BannerStyle;
  featured: FeaturedAchievement[];
  bio: string;
  favoriteGame: { key: string; title: string } | null;
  updatedAt: number | null;
  syncedAt: number | null;
}

export interface SaveResult {
  profile: LibreProfile;
  drive: { status: "desligado" | "enviado" | "erro" | "pendente"; message?: string };
}

export const MAX_FEATURED = 6;
const imageFilters = () => [{ name: l("Imagem"), extensions: ["png", "jpg", "jpeg", "gif", "webp"] }];

export const formatDate = (value: number | null) =>
  value ? new Date(value).toLocaleString(locale(), { dateStyle: "short", timeStyle: "short" }) : "";

/** URL para mostrar um arquivo escolhido antes de salvar (protocolo local: do app). */
const previewOf = (picked: string | null | undefined, current: string | null) => {
  if (picked === null) return null;
  if (typeof picked === "string") return "local:" + picked;
  return current;
};

export function AchievementCard({ item, selected, onClick }: { item: FeaturedAchievement; selected?: boolean; onClick?: () => void }) {
  const content = (
    <>
      {item.icon ? (
        <img className="libre-profile__achievement-icon" src={item.icon} alt="" />
      ) : (
        <span className="libre-profile__achievement-icon libre-profile__achievement-icon--empty">
          <TrophyIcon />
        </span>
      )}
      <span className="libre-profile__achievement-text">
        <strong>{item.displayName}</strong>
        <small>{item.gameTitle}</small>
        {item.unlockTime && <small>{formatDate(item.unlockTime)}</small>}
      </span>
      {onClick && (
        <span className="libre-profile__achievement-check">{selected ? <CheckCircleFillIcon /> : <CheckCircleIcon />}</span>
      )}
    </>
  );
  if (!onClick) return <div className="libre-profile__achievement" title={item.description}>{content}</div>;
  return (
    <button
      type="button"
      className={`libre-profile__achievement libre-profile__achievement--selectable ${selected ? "libre-profile__achievement--selected" : ""}`}
      title={item.description}
      onClick={onClick}
    >
      {content}
    </button>
  );
}

export function EditProfileModal({
  visible,
  profile,
  onClose,
  onSaved,
}: {
  visible: boolean;
  profile: LibreProfile;
  onClose: () => void;
  onSaved: (result: SaveResult) => void;
}) {
  const { library } = useLibrary();
  const [nickname, setNickname] = useState(profile.nickname);
  const [bio, setBio] = useState(profile.bio ?? "");
  const [favorite, setFavorite] = useState(profile.favoriteGame?.key ?? "");
  const [avatarPath, setAvatarPath] = useState<string | null | undefined>(undefined);
  const [bannerPath, setBannerPath] = useState<string | null | undefined>(undefined);
  const [bannerStyle, setBannerStyle] = useState<BannerStyle>(profile.bannerStyle);
  const [backgroundPath, setBackgroundPath] = useState<string | null | undefined>(undefined);
  const [selected, setSelected] = useState<string[]>(profile.featured.map((item) => item.id));
  const [unlocked, setUnlocked] = useState<FeaturedAchievement[] | null>(null);
  const [query, setQuery] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!visible) return;
    setNickname(profile.nickname);
    setBio(profile.bio ?? "");
    setFavorite(profile.favoriteGame?.key ?? "");
    setAvatarPath(undefined);
    setBannerPath(undefined);
    setBannerStyle(profile.bannerStyle);
    setBackgroundPath(undefined);
    setSelected(profile.featured.map((item) => item.id));
    setError("");
    setQuery("");
    window.electron.hydraApi
      .get<FeaturedAchievement[]>("/local/profile/achievements")
      .then(setUnlocked)
      .catch(() => setUnlocked([]));
  }, [visible, profile]);

  // Conquistas da vitrine que vieram de outro PC continuam listadas.
  const options = useMemo(() => {
    const list = [...(unlocked ?? [])];
    for (const item of profile.featured) if (!list.some((option) => option.id === item.id)) list.unshift(item);
    const term = query.trim().toLowerCase();
    return term
      ? list.filter((item) => (item.displayName + " " + item.gameTitle).toLowerCase().includes(term))
      : list;
  }, [unlocked, profile.featured, query]);

  const pickImage = async (setter: (value: string) => void) => {
    const { filePaths, canceled } = await window.electron.showOpenDialog({ properties: ["openFile"], filters: imageFilters() });
    if (!canceled && filePaths[0]) setter(filePaths[0]);
  };

  const toggle = (id: string) => {
    setSelected((current) => {
      if (current.includes(id)) return current.filter((item) => item !== id);
      if (current.length >= MAX_FEATURED) return current;
      return [...current, id];
    });
  };

  const save = async () => {
    setSaving(true);
    setError("");
    try {
      const result = await window.electron.hydraApi.post<SaveResult>("/local/profile", {
        data: {
          nickname,
          bio,
          favoriteGame: favorite || null,
          featured: selected,
          bannerStyle,
          ...(avatarPath !== undefined ? { avatarPath } : {}),
          ...(bannerPath !== undefined ? { bannerPath } : {}),
          ...(backgroundPath !== undefined ? { backgroundPath } : {}),
        },
      });
      onSaved(result);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  const avatarPreview = previewOf(avatarPath, profile.avatar);
  const bannerPreview = previewOf(bannerPath, profile.banner);
  const backgroundPreview = previewOf(backgroundPath, profile.background ?? null);

  return (
    <Modal visible={visible} title={l("Editar perfil")} onClose={onClose} large>
      <div className="libre-profile-edit">
        <div className="libre-profile-edit__images">
          <div className="libre-profile-edit__banner">
            {bannerPreview ? <img src={bannerPreview} alt="" /> : <span><ImageIcon /> {l("Sem banner")}</span>}
            <div className="libre-profile-edit__avatar">
              {avatarPreview ? <img src={avatarPreview} alt="" /> : <PersonIcon size={32} />}
            </div>
          </div>
          <div className="libre-profile-edit__image-buttons">
            <Button theme="outline" onClick={() => void pickImage(setAvatarPath)}>
              <PersonIcon /> {l("Trocar avatar")}
            </Button>
            {avatarPreview && (
              <Button theme="outline" onClick={() => setAvatarPath(null)}>
                <TrashIcon /> {l("Remover avatar")}
              </Button>
            )}
            <Button theme="outline" onClick={() => void pickImage(setBannerPath)}>
              <ImageIcon /> {l("Trocar banner")}
            </Button>
            {bannerPreview && (
              <Button theme="outline" onClick={() => setBannerPath(null)}>
                <TrashIcon /> {l("Remover banner")}
              </Button>
            )}
          </div>
        </div>

        {bannerPreview && (
          <fieldset className="libre-profile-edit__banner-styles">
            <legend>{l("Aparência do banner")}</legend>
            {BANNER_STYLES.map(({ id, label, hint }) => (
              <label key={id} className={`libre-profile-edit__banner-style libre-profile-edit__banner-style--${id}`}>
                <input
                  type="radio"
                  name="banner-style"
                  value={id}
                  checked={bannerStyle === id}
                  onChange={() => setBannerStyle(id)}
                />
                <span className="libre-profile-edit__banner-sample" aria-hidden="true">
                  <img src={bannerPreview} alt="" />
                  <strong>{nickname}</strong>
                </span>
                <span className="libre-profile-edit__banner-label">
                  <strong>{l(label)}</strong>
                  <small>{l(hint)}</small>
                </span>
              </label>
            ))}
          </fieldset>
        )}

        <div className="libre-profile-edit__background">
          <div className="libre-profile-edit__background-preview">
            {backgroundPreview ? <img src={backgroundPreview} alt="" /> : <ImageIcon />}
          </div>
          <div className="libre-profile-edit__background-text">
            <strong>{l("Fundo do perfil")}</strong>
            <small>{l("Imagem ou GIF animado (até 20 MB) que cobre a página toda, atrás do perfil.")}</small>
          </div>
          <div className="libre-profile-edit__background-buttons">
            <Button theme="outline" onClick={() => void pickImage(setBackgroundPath)}>
              <ImageIcon /> {backgroundPreview ? l("Trocar fundo") : l("Escolher fundo")}
            </Button>
            {backgroundPreview && (
              <Button theme="outline" onClick={() => setBackgroundPath(null)}>
                <TrashIcon /> {l("Remover")}
              </Button>
            )}
          </div>
        </div>

        <TextField label="Nickname" value={nickname} maxLength={64} onChange={(e) => setNickname(e.target.value)} />

        <label className="libre-profile-edit__field">
          <span>
            {l("Sobre mim")} <small>{bio.length}/200</small>
          </span>
          <textarea
            value={bio}
            maxLength={200}
            rows={2}
            placeholder={l("Uma frase sobre você (aparece embaixo do nickname)")}
            onChange={(e) => setBio(e.target.value)}
          />
        </label>

        <label className="libre-profile-edit__field">
          <span>{l("Jogo em destaque")}</span>
          <select value={favorite} onChange={(e) => setFavorite(e.target.value)}>
            <option value="">{l("Automático — o mais jogado")}</option>
            {profile.favoriteGame && !library.some((game) => `${game.shop}:${game.objectId}` === profile.favoriteGame!.key) && (
              <option value={profile.favoriteGame.key}>{profile.favoriteGame.title}</option>
            )}
            {library
              .filter((game) => !game.isDeleted)
              .sort((a, b) => a.title.localeCompare(b.title))
              .map((game) => (
                <option key={game.id} value={`${game.shop}:${game.objectId}`}>
                  {game.title}
                </option>
              ))}
          </select>
        </label>

        <div className="libre-profile-edit__showcase">
          <div className="libre-profile-edit__showcase-header">
            <h4>
              <TrophyIcon /> {l("Vitrine de conquistas")}
            </h4>
            <span>
              {selected.length}/{MAX_FEATURED}
            </span>
          </div>
          <TextField
            placeholder={l("Procurar conquista ou jogo")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            rightContent={<SearchIcon />}
          />
          {unlocked === null ? (
            <p className="libre-profile__muted">{l("Carregando conquistas…")}</p>
          ) : options.length === 0 ? (
            <p className="libre-profile__muted">
              {query ? l("Nada encontrado.") : l("Nenhuma conquista desbloqueada ainda. Jogue e volte aqui!")}
            </p>
          ) : (
            <div className="libre-profile-edit__options">
              {options.slice(0, 200).map((item) => (
                <AchievementCard key={item.id} item={item} selected={selected.includes(item.id)} onClick={() => toggle(item.id)} />
              ))}
            </div>
          )}
        </div>

        {error && <p className="libre-profile__error">{error}</p>}
        <div className="libre-profile-edit__footer">
          <Button theme="outline" onClick={onClose} disabled={saving}>
            {l("Cancelar")}
          </Button>
          <Button onClick={() => void save()} disabled={saving || !nickname.trim()}>
            {saving ? l("Salvando…") : l("Salvar perfil")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

export interface ProgressionSummary {
  level: number;
  xpInLevel: number;
  xpForNext: number;
  total: number;
  levelStart?: number;
  nextLevelAt?: number;
  achievementXp?: number;
  platinumXp?: number;
  achievements: number;
  platinums: number;
  platinumGames: { key: string; title: string; xp: number; count: number; at: number }[];
  tiers: Record<string, number>;
}

export const TIER_LABELS: [string, string][] = [
  ["comum", msg("Comum")],
  ["incomum", msg("Incomum")],
  ["rara", msg("Rara")],
  ["epica", msg("Épica")],
  ["lendaria", msg("Lendária")],
  ["mitica", msg("Mítica")],
];

export const formatXp = (value: number) => value.toLocaleString(locale());

/**
 * Progresso do nível sempre em XP TOTAL (o mesmo número do "XP total" do perfil):
 * "948 / 1.022 XP" — faltam 74 para o próximo nível. A barra cobre só o nível atual.
 */
export function levelProgress(progress: Pick<ProgressionSummary, "level" | "xpInLevel" | "xpForNext" | "total" | "levelStart" | "nextLevelAt">) {
  const start = progress.levelStart ?? progress.total - progress.xpInLevel;
  const next = progress.nextLevelAt ?? start + progress.xpForNext;
  const span = Math.max(1, next - start);
  return {
    total: progress.total,
    next,
    missing: Math.max(0, next - progress.total),
    percent: Math.min(100, Math.max(0, ((progress.total - start) / span) * 100)),
    nextLevel: progress.level + 1,
  };
}

export function formatPlaytime(ms: number) {
  const hours = ms / 3_600_000;
  if (hours < 1) return `${Math.round(ms / 60_000)} min`;
  return `${hours < 10 ? decimal(hours) : Math.round(hours)} h`;
}
