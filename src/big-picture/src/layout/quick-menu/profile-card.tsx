import { UserIcon } from "@phosphor-icons/react";
import { l } from "@shared/l";
import cn from "classnames";
import { useEffect, useState } from "react";
import { IS_DESKTOP } from "../../constants";
import { resolveImageSource } from "../../helpers";

interface Profile {
  nickname: string;
  avatar: string | null;
  banner: string | null;
  bannerStyle: "original" | "escuro";
}

/** Imagem que some sozinha se o arquivo não abrir. */
function ProfileImage({
  src,
  className,
  fallback = null,
}: Readonly<{
  src: string | null | undefined;
  className?: string;
  fallback?: React.ReactNode;
}>) {
  const [hasFailed, setHasFailed] = useState(false);
  const source = resolveImageSource(src);

  useEffect(() => setHasFailed(false), [source]);

  if (!source || hasFailed) return fallback;

  return (
    <img
      className={className}
      src={source}
      alt=""
      draggable={false}
      onError={() => setHasFailed(true)}
    />
  );
}

/** Topo do menu rápido: o perfil personalizado (banner, foto, nome e nível). */
export function ProfileCard() {
  const [profile, setProfile] = useState<Profile | null>(null);
  const [level, setLevel] = useState<number | null>(null);

  useEffect(() => {
    if (!IS_DESKTOP) return;

    const { hydraApi } = globalThis.window.electron;

    hydraApi
      .get<Profile | null>("/local/profile")
      .then(setProfile)
      .catch(() => setProfile(null));
    hydraApi
      .get<{ level?: number } | null>("/local/progression")
      .then((summary) => setLevel(summary?.level ?? null))
      .catch(() => setLevel(null));
  }, []);

  return (
    <div
      className={cn("profile-card", {
        "profile-card--dark": profile?.bannerStyle === "escuro",
      })}
    >
      <div className="profile-card__banner">
        <ProfileImage src={profile?.banner} />
      </div>

      <div className="profile-card__identity">
        <span className="profile-card__avatar">
          <ProfileImage
            src={profile?.avatar}
            fallback={<UserIcon weight="fill" />}
          />
        </span>
        <strong className="profile-card__name">{profile?.nickname}</strong>
        {level !== null && (
          <span
            className="profile-card__level"
            aria-label={l("Nível {{level}}", { level })}
          >
            {level}
          </span>
        )}
      </div>
    </div>
  );
}
