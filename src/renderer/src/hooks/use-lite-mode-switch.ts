import { useCallback, useState } from "react";
import { useToast } from "./use-toast";
import { l } from "@shared/l";

/**
 * Liga/desliga o Modo Lite. O Medusa reinicia sozinho no modo escolhido; downloads ativos são
 * retomados na abertura e com um jogo aberto a troca é recusada (protege tempo de jogo e saves).
 */
export function useLiteModeSwitch() {
  const { showErrorToast, showSuccessToast } = useToast();
  const [switching, setSwitching] = useState(false);

  const switchLiteMode = useCallback(
    async (on: boolean) => {
      if (switching) return;
      setSwitching(true);
      try {
        const result = await window.electron.switchLiteMode(on);
        if (result.ok) {
          showSuccessToast(
            on ? l("Abrindo o Modo Lite") : l("Abrindo a interface completa"),
            l("O Medusa vai reiniciar agora. Downloads em andamento continuam depois.")
          );
          return;
        }
        setSwitching(false);
        if (result.reason === "game-running") {
          showErrorToast(
            l("Feche o jogo primeiro"),
            l("Com um jogo aberto o Medusa não reinicia, para não perder o tempo de jogo nem o save.")
          );
        }
      } catch {
        setSwitching(false);
        showErrorToast(l("Não foi possível trocar de modo"), l("Tente novamente."));
      }
    },
    [switching, showErrorToast, showSuccessToast]
  );

  return { switchLiteMode, switching };
}
