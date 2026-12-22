import { l } from "@shared/l";
import { type CSSProperties, useState } from "react";
import type { FallbackArt } from "@types";
import "./game-cover-placeholder.scss";

/** Cores derivadas do nome: a mesma capa para o mesmo jogo, em qualquer PC. */
export function palette(title: string) {
  let hash = 0;
  for (const char of title) hash = (hash * 31 + char.codePointAt(0)!) >>> 0;
  const hue = hash % 360;
  return {
    from: `hsl(${hue} 45% 22%)`,
    to: `hsl(${(hue + 40) % 360} 55% 9%)`,
    accent: `hsl(${hue} 70% 62%)`,
  };
}

export function initialsOf(title: string) {
  return (
    (title || "?")
      .replace(/[^\p{L}\p{N}\s]/gu, " ")
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((word) => word[0]!.toUpperCase())
      .join("") || "?"
  );
}

export interface GameCoverPlaceholderProps {
  title: string;
  className?: string;
  /** Arte de um jogo parecido do catálogo (ex.: GTA V para "Grand Theft Auto VI"). */
  fallbackArt?: FallbackArt | null;
  /** Gêneros do próprio jogo, quando conhecidos (senão, os do jogo parecido). */
  genres?: string[] | null;
  /** "wide" para capas horizontais (cards), "tall" para capas verticais (biblioteca). */
  shape?: "wide" | "tall";
}

/** Separa título e subtítulo ("Grand Theft Auto VI: Vice City" → ["Grand Theft Auto VI", "Vice City"]). */
function splitTitle(title: string) {
  const match = /^(.{3,}?)\s*(?::|\s[-–—]\s)\s*(.+)$/.exec(title.trim());
  return match ? [match[1], match[2]] : [title.trim(), null];
}

/**
 * Capa gerada da Medusa, usada quando o jogo não tem nenhuma imagem (nem da loja, nem escolhida
 * pelo usuário). Com um jogo parecido no catálogo, usa a arte dele ao fundo — esmaecida e tingida
 * com as cores do título — e escreve o nome por cima; sem isso, só as cores e as iniciais.
 * Leve: uma imagem já em cache (as mesmas URLs da loja) e CSS simples, sem filtros caros.
 */
export function GameCoverPlaceholder({ title, className, fallbackArt, genres, shape = "wide" }: Readonly<GameCoverPlaceholderProps>) {
  const colors = palette(title || "?");
  const initials = initialsOf(title);
  const [failed, setFailed] = useState(false);
  const image = shape === "tall" ? fallbackArt?.cover || fallbackArt?.image : fallbackArt?.image || fallbackArt?.cover;
  const tags = (genres?.length ? genres : fallbackArt?.genres ?? []).slice(0, 2);

  if (image && !failed) {
    const [name, subtitle] = splitTitle(title || "?");
    return (
      <div
        className={`game-cover-placeholder game-cover-placeholder--art game-cover-placeholder--${shape}${className ? " " + className : ""}`}
        style={{ "--placeholder-tint": colors.from, "--placeholder-accent": colors.accent } as CSSProperties}
        aria-label={title}
        title={fallbackArt?.similarTitle ? l("{{title}} — arte provisória (inspirada em {{similar}})", { title, similar: fallbackArt.similarTitle }) : title}
      >
        <img className="game-cover-placeholder__art" src={image} alt="" loading="lazy" decoding="async" draggable={false} onError={() => setFailed(true)} />
        <span className="game-cover-placeholder__shade" aria-hidden="true" />
        <span className="game-cover-placeholder__text">
          <span className="game-cover-placeholder__name">{name}</span>
          {subtitle && <span className="game-cover-placeholder__subtitle">{subtitle}</span>}
          {tags.length > 0 && <span className="game-cover-placeholder__tags">{tags.join(" · ")}</span>}
        </span>
      </div>
    );
  }

  return (
    <div
      className={`game-cover-placeholder${className ? " " + className : ""}`}
      style={{ background: `linear-gradient(160deg, ${colors.from}, ${colors.to})` }}
      aria-label={title}
    >
      <span className="game-cover-placeholder__initials" style={{ color: colors.accent }}>
        {initials || "?"}
      </span>
      <span className="game-cover-placeholder__title">{title}</span>
      {tags.length > 0 && <span className="game-cover-placeholder__tags">{tags.join(" · ")}</span>}
    </div>
  );
}
