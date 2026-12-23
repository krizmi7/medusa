import { AnimatePresence, motion } from "framer-motion";
import { useState, type CSSProperties } from "react";
import "./styles.scss";

/** Proporção das artes largas da Steam (1920×620), usada até a imagem carregar. */
const HERO_RATIO = 1920 / 620;

/**
 * Fundo da tela Jogos: a arte inteira, no tamanho que a proporção dela permite, sobre uma cópia
 * desfocada que preenche o resto da tela.
 */
function Backdrop({ sources }: Readonly<{ sources: string[] }>) {
  const [index, setIndex] = useState(0);
  const [ratio, setRatio] = useState(0);
  const source = sources[index];

  if (!source) return null;

  return (
    <>
      <img className="game-backdrop__fill" src={source} alt="" />
      <div className="game-backdrop__stage">
        <img
          className="game-backdrop__art"
          src={source}
          alt=""
          draggable={false}
          data-ready={ratio > 0 || undefined}
          style={{ "--art-ratio": ratio || HERO_RATIO } as CSSProperties}
          onLoad={({ currentTarget }) => {
            setRatio(currentTarget.naturalWidth / currentTarget.naturalHeight);
          }}
          onError={() => setIndex((current) => current + 1)}
        />
      </div>
    </>
  );
}

export function GameBackdrop({ sources }: Readonly<{ sources: string[] }>) {
  const key = sources.join("|");

  return (
    <div className="game-backdrop" aria-hidden="true">
      <AnimatePresence initial={false}>
        {key && (
          <motion.div
            key={key}
            className="game-backdrop__layer"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.35 }}
          >
            <Backdrop sources={sources} />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
