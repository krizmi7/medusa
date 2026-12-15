/**
 * A Medusa — operações que mexem nos saves do jogo (sincronizar com o Drive, trocar de versão).
 * Fechar a Medusa no meio de uma delas deixaria parte dos arquivos trocada; o encerramento espera por
 * elas (src/main/index.ts).
 */
const running = new Set<Promise<unknown>>();

export function trackSaveWork<T>(work: Promise<T>): Promise<T> {
  running.add(work);
  const done = () => running.delete(work);
  work.then(done, done);
  return work;
}

export async function waitForSaveWork() {
  // Uma operação pode começar outra (trocar de versão → sincronizar).
  while (running.size) await Promise.allSettled([...running]);
}
