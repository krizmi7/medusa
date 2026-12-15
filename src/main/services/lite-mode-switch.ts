import { app } from "electron";
import { isLiteMode, setLiteMode } from "./lite-mode";
import { gamesPlaytime, pendingExitSaves } from "./process-watcher";
import { logger } from "./logger";

export type LiteSwitchResult =
  | { ok: true }
  | { ok: false; reason: "game-running" | "busy" };

let switching = false;

/**
 * Liga/desliga o Modo Lite reiniciando o Medusa. A nova execução já abre no modo escolhido:
 * no Lite sem aceleração de vídeo e sem os caches da interface completa; fora dele com a GPU,
 * os efeitos e as tarefas de fundo. Nada do usuário se perde na troca:
 *  - configurações, biblioteca, conquistas e saves ficam no disco (mesma pasta de dados);
 *  - um download ativo é pausado pelo encerramento normal e retomado sozinho na abertura
 *    (DownloadOrchestrator.bootstrapDownloadsOnStartup);
 *  - com um jogo aberto a troca é recusada, para não perder o tempo de jogo nem o envio do
 *    save ao fechar; envios de save pendentes terminam antes de reiniciar.
 */
export async function switchLiteMode(on: boolean): Promise<LiteSwitchResult> {
  if (switching) return { ok: false, reason: "busy" };
  if (gamesPlaytime.size > 0) return { ok: false, reason: "game-running" };

  switching = true;
  try {
    if (pendingExitSaves.size > 0) {
      const timeout = new Promise((resolve) => setTimeout(resolve, 60_000));
      await Promise.race([Promise.allSettled([...pendingExitSaves.values()]), timeout]);
    }

    if (on !== isLiteMode()) setLiteMode(on);
    logger.info(`Modo Lite ${on ? "ativado" : "desativado"}: reiniciando o Medusa`);

    // Responde à interface antes de encerrar.
    setTimeout(() => {
      app.relaunch();
      app.quit();
    }, 250);
    return { ok: true };
  } catch (error) {
    switching = false;
    logger.error("Falha ao trocar o Modo Lite", error);
    throw error;
  }
}
