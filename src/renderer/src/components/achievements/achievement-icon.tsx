import { TrophyIcon } from "@renderer/components/icons";
import { useEffect, useState } from "react";
import "./achievement-icon.scss";

interface AchievementIconProps {
  src?: string | null;
  alt: string;
  locked?: boolean;
  size?: number;
  className?: string;
}

/**
 * Ícone de conquista que nunca aparece quebrado: sem imagem (ou se a imagem falhar)
 * mostra um troféu no lugar. Bloqueadas ficam em tons de cinza.
 */
export function AchievementIcon({ src, alt, locked = false, size = 56, className = "" }: Readonly<AchievementIconProps>) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [src]);
  const classes = `achievement-icon ${locked ? "achievement-icon--locked" : ""} ${className}`;
  if (!src || failed) {
    return (
      <span
        className={`${classes} achievement-icon--placeholder`}
        style={{ width: size, height: size, minWidth: size }}
        title={alt}
        role="img"
        aria-label={alt}
      >
        <TrophyIcon size={Math.max(12, Math.round(size * 0.45))} />
      </span>
    );
  }
  return (
    <img
      className={classes}
      src={src}
      alt={alt}
      width={size}
      height={size}
      style={{ width: size, height: size, minWidth: size }}
      loading="lazy"
      onError={() => setFailed(true)}
    />
  );
}
