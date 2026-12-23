import { useEffect, useRef } from "react";
import { type ButtonHint, useShellStore } from "../stores";

let nextId = 0;

/** Mostra, na barra de baixo, o que cada botão faz nesta tela. */
export function useButtonHints(hints: ButtonHint[]) {
  const idRef = useRef<number | null>(null);
  const setHints = useShellStore((state) => state.setHints);
  const removeHints = useShellStore((state) => state.removeHints);
  const signature = JSON.stringify(hints);

  useEffect(() => {
    idRef.current ??= nextId++;
    setHints(idRef.current, JSON.parse(signature) as ButtonHint[]);
  }, [setHints, signature]);

  useEffect(
    () => () => {
      if (idRef.current !== null) removeHints(idRef.current);
    },
    [removeHints]
  );
}
