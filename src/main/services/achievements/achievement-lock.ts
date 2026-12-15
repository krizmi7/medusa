/**
 * Fila por jogo para todas as gravações de conquistas (desbloqueios, esquema, ícones).
 * Evita que duas gravações simultâneas percam desbloqueios uma da outra.
 * Regra: nada de rede dentro da fila; só leitura/escrita no banco local.
 */
const chains = new Map<string, Promise<unknown>>();

export function withAchievementLock<T>(key: string, task: () => Promise<T>): Promise<T> {
  const previous = chains.get(key) ?? Promise.resolve();
  const next = previous.catch(() => undefined).then(task);
  chains.set(key, next);
  void next
    .finally(() => {
      if (chains.get(key) === next) chains.delete(key);
    })
    .catch(() => undefined);
  return next;
}
