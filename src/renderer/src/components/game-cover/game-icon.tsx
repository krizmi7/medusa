import { useEffect, useState } from "react";
import { initialsOf, palette } from "./game-cover-placeholder";
import "./game-icon.scss";

export interface GameIconProps {
  src?: string | null;
  title: string;
  size?: number;
  className?: string;
}

/**
 * Miniatura quadrada de um jogo (barra lateral, listas). Usa o ícone quadrado da Steam (em cache
 * local para jogos da biblioteca) recortado sem distorcer; sem ícone, um quadrado com as iniciais
 * nas cores do jogo (as mesmas da capa gerada).
 */
export function GameIcon({ src, title, size = 20, className }: Readonly<GameIconProps>) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [src]);

  const style = { width: size, height: size, minWidth: size, minHeight: size };
  if (src && !failed) {
    return (
      <img
        src={src}
        alt={title}
        loading="lazy"
        draggable={false}
        className={`game-icon${className ? " " + className : ""}`}
        style={style}
        onError={() => setFailed(true)}
      />
    );
  }

  const colors = palette(title);
  return (
    <span
      className={`game-icon game-icon--generated${className ? " " + className : ""}`}
      style={{ ...style, background: `linear-gradient(150deg, ${colors.from}, ${colors.to})`, color: colors.accent, fontSize: Math.max(8, size * 0.42) }}
      aria-label={title}
    >
      {initialsOf(title)}
    </span>
  );
}
