import { app } from "electron";
import fs from "node:fs";
import path from "node:path";

/**
 * Modo Lite do Medusa.
 *
 * Estado guardado em um arquivo-sinal (lido de forma síncrona antes do app ficar pronto), porque
 * desligar a aceleração de vídeo só é possível nesse momento. A preferência "liteMode" do banco
 * acompanha o arquivo para a tela de Configurações.
 *
 * Com o Modo Lite ativo:
 *   • a janela principal vira uma página própria, compacta e sem React (lite.html);
 *   • sem janela de notificação/abertura em React: conquistas viram notificação do sistema;
 *   • sem tarefas de fundo dispensáveis (metadados/capas da loja, casamento de títulos,
 *     recomendações, estatísticas de conquistas, verificação periódica das fontes, redistribuíveis);
 *   • caches grandes liberados (catálogo, índice de nomes, metadados da loja);
 *   • na próxima abertura, sem aceleração de GPU (processo de GPU não é criado).
 * Saves na nuvem, downloads, acompanhamento de jogos e conquistas continuam iguais.
 */
const flagFile = () => path.join(app.getPath("userData"), "libre", "modo-leve");

let enabled = false;
let gpuDisabled = false;
const listeners = new Set<(on: boolean) => void>();

/** Chamar antes de app.whenReady(): aplica o modo salvo e desliga a GPU se for o caso. */
export function initLiteModeAtStartup() {
  try {
    if (fs.existsSync(flagFile())) {
      enabled = true;
      gpuDisabled = true;
      app.disableHardwareAcceleration();
    }
  } catch {
    /* sem acesso ao arquivo: segue no modo normal */
  }
}

export const isLiteMode = () => enabled;

/** A aceleração de vídeo foi desligada nesta execução (o app abriu no Modo Lite). */
export const isHardwareAccelerationDisabled = () => gpuDisabled;

export function setLiteMode(on: boolean) {
  if (on === enabled) return;
  enabled = on;
  try {
    if (on) {
      fs.mkdirSync(path.dirname(flagFile()), { recursive: true });
      fs.writeFileSync(flagFile(), new Date().toISOString());
    } else {
      fs.rmSync(flagFile(), { force: true });
    }
  } catch {
    /* o modo vale para esta execução mesmo sem gravar o arquivo */
  }
  for (const listener of listeners) listener(on);
}

export function onLiteModeChange(listener: (on: boolean) => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
