import cn from "classnames";
import { useRef, useState, type ReactNode } from "react";
import "./styles.scss";

/** Sobra máxima que pode sair das bordas: até aqui o corte não tira nada da arte. */
const MAX_CROP = 0.06;

/** Quanto da imagem se perderia para preencher o espaço (0 = nada, 0.5 = metade). */
export function getCropLoss(imageRatio: number, boxRatio: number) {
  if (!imageRatio || !boxRatio) return 0;

  return 1 - Math.min(imageRatio / boxRatio, boxRatio / imageRatio);
}

export interface GameArtProps {
  /** Endereços em ordem de preferência: se um falhar, entra o próximo. */
  sources: string[];
  alt?: string;
  className?: string;
  /** O que aparece quando nenhuma imagem carrega. */
  fallback?: ReactNode;
  onError?: () => void;
}

/**
 * Arte de um jogo sem corte. A proporção vem do tamanho real da imagem: se for a mesma do espaço,
 * preenche; se for outra, aparece inteira, com ela mesma desfocada atrás no lugar de faixas vazias.
 */
export function GameArt(props: Readonly<GameArtProps>) {
  // Outra lista de imagens = outra arte: a medida e as falhas recomeçam do zero.
  return <Art key={props.sources.join("|")} {...props} />;
}

function Art({
  sources,
  alt = "",
  className,
  fallback = null,
  onError,
}: Readonly<GameArtProps>) {
  const boxRef = useRef<HTMLSpanElement | null>(null);
  const [failedCount, setFailedCount] = useState(0);
  const [isWhole, setIsWhole] = useState(false);
  const source = sources[failedCount];
  if (!source) return <>{fallback}</>;

  return (
    <span
      ref={boxRef}
      className={cn("game-art", className)}
      data-whole={isWhole || undefined}
    >
      {isWhole && (
        <img className="game-art__fill" src={source} alt="" aria-hidden />
      )}
      <img
        key={source}
        className="game-art__image"
        src={source}
        alt={alt}
        loading="lazy"
        draggable={false}
        onLoad={({ currentTarget: image }) => {
          const box = boxRef.current;
          if (!box?.clientHeight) return;

          const loss = getCropLoss(
            image.naturalWidth / image.naturalHeight,
            box.clientWidth / box.clientHeight
          );
          setIsWhole(loss > MAX_CROP);
        }}
        onError={() => {
          setFailedCount((count) => count + 1);
          onError?.();
        }}
      />
    </span>
  );
}
