/**
 * Medusa — tempo de jogo sem perder nem duplicar horas entre PCs (sem banco nem Electron: testado em
 * scripts/medusa/test-tempo.mjs).
 *
 * Antes a sincronização ficava com o MAIOR tempo entre o PC e o Drive: quem jogou em dois PCs perdia as
 * horas de um deles. Agora cada PC tem a própria conta:
 *   total = máximo(base + soma das horas de cada PC, horas gravadas no save do jogo)
 *  - base: o tempo de antes desta conta existir (ou de outra versão da Medusa). Junta-se pelo maior.
 *  - devices: horas jogadas em cada PC desde então. Cada PC só aumenta a própria; junta-se pelo maior
 *    de cada PC, então reenviar a mesma biblioteca nunca soma duas vezes.
 *  - floor: horas que o próprio jogo gravou no save (quando dá para ler). Nunca é somado: é um piso.
 *  - shown: o total na última conferência; o que o launcher contou depois disso é deste PC.
 */
export interface Ledger {
  base: number;
  devices: Record<string, number>;
  floor: number;
  shown: number;
}
interface Timed {
  playTimeInMilliseconds?: number;
  libreTempo?: Ledger;
}

const n = (value: unknown) => (typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.round(value) : 0);
const clean = (ledger: Partial<Ledger> | undefined, fallback: number): Ledger => ({
  base: typeof ledger?.base === "number" && Number.isFinite(ledger.base) ? Math.round(ledger.base) : fallback,
  devices: Object.fromEntries(Object.entries(ledger?.devices ?? {}).map(([id, ms]) => [id, n(ms)]).filter(([, ms]) => (ms as number) > 0)),
  floor: n(ledger?.floor),
  shown: n(ledger?.shown ?? fallback),
});
const sum = (devices: Record<string, number>) => Object.values(devices).reduce((a, b) => a + b, 0);
export const totalOf = (ledger: Ledger) => Math.max(0, ledger.base + sum(ledger.devices), ledger.floor);

/** Conta deste PC com o que o launcher registrou desde a última conferência. */
export function settle(game: Timed, me: string): Ledger {
  const shown = n(game.playTimeInMilliseconds);
  const ledger = clean(game.libreTempo, shown);
  if (!game.libreTempo) ledger.shown = shown;
  const delta = shown - ledger.shown;
  if (delta > 0) ledger.devices[me] = (ledger.devices[me] ?? 0) + delta;
  else if (delta < 0) {
    // Só acontece quando a pessoa diminui o tempo à mão: o valor dela passa a valer.
    ledger.base += shown - totalOf(ledger);
    ledger.floor = Math.min(ledger.floor, shown);
  }
  ledger.shown = totalOf(ledger);
  return ledger;
}

/** Conta vinda do Drive. Biblioteca de uma versão antiga (sem conta): o tempo dela vira a base. */
export function fromRemote(tempo: Partial<Ledger> | undefined, playTimeInMilliseconds: number | undefined): Ledger {
  const ledger = clean(tempo, n(playTimeInMilliseconds));
  ledger.shown = totalOf(ledger);
  return ledger;
}

/** Mesma conta vista em dois lugares (PC e Drive): o maior de cada parte. */
export function mergeLedgers(a: Ledger, b: Ledger): Ledger {
  const devices: Record<string, number> = { ...a.devices };
  for (const [id, ms] of Object.entries(b.devices)) devices[id] = Math.max(devices[id] ?? 0, ms);
  const merged = { base: Math.max(a.base, b.base), devices, floor: Math.max(a.floor, b.floor), shown: 0 };
  merged.shown = totalOf(merged);
  return merged;
}

/** Duas entradas do mesmo jogo neste PC (repetidas): as sessões de cada uma são somadas. */
export function uniteLedgers(a: Ledger, b: Ledger, me: string): Ledger {
  const merged = mergeLedgers(a, b);
  merged.devices[me] = (a.devices[me] ?? 0) + (b.devices[me] ?? 0);
  if (!merged.devices[me]) delete merged.devices[me];
  merged.shown = totalOf(merged);
  return merged;
}

/** Horas lidas do save viram piso. Devolve a conta nova (ou a mesma, se nada mudou). */
export function withFloor(ledger: Ledger, floorMs: number): Ledger {
  if (n(floorMs) <= ledger.floor) return ledger;
  const next = { ...ledger, floor: n(floorMs) };
  next.shown = totalOf(next);
  return next;
}

export const sameLedger = (a: Ledger | undefined, b: Ledger) => JSON.stringify(a ?? null) === JSON.stringify(b);
