import v8 from "node:v8";
import vm from "node:vm";
import { logger } from "./logger";

/**
 * A Medusa — devolve ao Windows a memória que o processo principal já não usa.
 *
 * Abrir o catálogo lê dezenas de MB de fontes; o V8 só recolhe essa sobra quando precisa de espaço, e
 * com o launcher parado isso pode não acontecer nunca. Aqui a coleta é pedida uma vez, alguns segundos
 * depois de uma tarefa grande, quando o processo está ocioso.
 */
let collect: (() => void) | null | undefined;

function collector() {
  if (collect !== undefined) return collect;
  try {
    v8.setFlagsFromString("--expose-gc");
    collect = vm.runInNewContext("gc") as () => void;
    v8.setFlagsFromString("--no-expose-gc");
  } catch {
    collect = null;
  }
  return collect;
}

let timer: NodeJS.Timeout | null = null;

/** Agenda uma coleta (pedidos seguidos viram uma só, depois do último). */
export function releaseMemorySoon(reason: string, delayMs = 5_000) {
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => {
    timer = null;
    const run = collector();
    if (!run) return;
    const before = process.memoryUsage().rss;
    const started = performance.now();
    run();
    const mb = (bytes: number) => Math.round(bytes / 1048576);
    const took = Math.round(performance.now() - started);
    const now = process.memoryUsage();
    logger.info(
      `Memória liberada (${reason}): ${mb(before)} → ${mb(now.rss)} MB em ${took} ms ` +
        `(objetos ${mb(now.heapUsed)} de ${mb(now.heapTotal)}, fora do V8 ${mb(now.external)})`
    );
  }, delayMs);
  timer.unref?.();
}
