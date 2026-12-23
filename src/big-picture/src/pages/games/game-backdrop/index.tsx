import { AnimatePresence, motion } from "framer-motion";
import { useState } from "react";
import "./styles.scss";

function Art({ sources }: Readonly<{ sources: string[] }>) {
  const [index, setIndex] = useState(0);
  const source = sources[index];

  if (!source) return null;

  return (
    <motion.img
      src={source}
      alt=""
      draggable={false}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.35 }}
      onError={() => setIndex((current) => current + 1)}
    />
  );
}

/** Fundo da tela Jogos: a arte de perto, ocupando toda a altura ao lado da lista. */
export function GameBackdrop({ sources }: Readonly<{ sources: string[] }>) {
  const key = sources.join("|");

  return (
    <div className="game-backdrop" aria-hidden="true">
      <AnimatePresence initial={false}>
        {key && <Art key={key} sources={sources} />}
      </AnimatePresence>
    </div>
  );
}
