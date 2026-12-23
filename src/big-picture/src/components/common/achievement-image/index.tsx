import { TrophyIcon } from "@phosphor-icons/react";
import cn from "classnames";
import { useEffect, useState } from "react";
import "./styles.scss";

interface AchievementImageProps {
  src?: string | null;
  locked?: boolean;
  className?: string;
}

/** Ícone da conquista; sem imagem (ou se ela falhar), um troféu. */
export function AchievementImage({
  src,
  locked = false,
  className,
}: Readonly<AchievementImageProps>) {
  const [hasFailed, setHasFailed] = useState(false);

  useEffect(() => setHasFailed(false), [src]);

  return (
    <span
      className={cn("achievement-image", className, {
        "achievement-image--locked": locked,
      })}
    >
      {src && !hasFailed ? (
        <img
          src={src}
          alt=""
          loading="lazy"
          onError={() => setHasFailed(true)}
        />
      ) : (
        <TrophyIcon weight="fill" />
      )}
    </span>
  );
}
