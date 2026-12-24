/**
 * A Medusa — o que deu errado com o Google Drive, em palavras que a pessoa entende, e o que ela pode fazer.
 *
 * Só contas sobre textos, sem rede nem banco: testado em scripts/medusa/test-drive.mjs.
 */
import { msg } from "@shared/l";

export type DriveProblem =
  /** O Google encerrou a autorização: só a pessoa pode conectar de novo. */
  | "reconectar"
  /** O acesso em uso não vale mais, mas a Medusa pode pedir outro. */
  | "acesso"
  | "cheio"
  | "limite"
  | "rede"
  | "outro";

export const DRIVE_MESSAGES: Record<DriveProblem, string> = {
  reconectar: msg(
    "O Google encerrou o acesso da Medusa. Conecte a conta de novo em Ajustes → Salvar no Drive. Seus saves continuam neste PC."
  ),
  acesso: msg(
    "O Google recusou o acesso da Medusa. Confira se a data e a hora do Windows estão certas. Se estiverem, conecte a conta de novo em Ajustes → Salvar no Drive. Seus saves continuam neste PC."
  ),
  cheio: msg(
    "Seu Google Drive está cheio. Libere espaço nele para os saves voltarem a ser enviados. Por enquanto, eles ficam neste PC."
  ),
  limite: msg(
    "O Google pediu para esperar um pouco. A Medusa tenta de novo sozinha, e seus saves continuam neste PC."
  ),
  rede: msg(
    "O Google Drive não respondeu. A Medusa tenta de novo sozinha, e seus saves continuam neste PC."
  ),
  outro: msg(
    "O Google Drive falhou. A Medusa tenta de novo sozinha, e seus saves continuam neste PC."
  ),
};

const SIGNS: [DriveProblem, RegExp][] = [
  // Antes do 401: a renovação recusada também costuma citar o código.
  [
    "reconectar",
    /invalid_grant|unauthorized_client|invalid_client|deleted_client|empty token found|expired or revoked|couldn't fetch token|maybe token expired/i,
  ],
  ["cheio", /storageQuotaExceeded|storage quota has been exceeded/i],
  [
    "limite",
    /rateLimitExceeded|userRateLimitExceeded|quotaExceeded|Error 429|too many requests/i,
  ],
  [
    "acesso",
    /Error 401|authError|invalid authentication credentials|invalid credentials/i,
  ],
  [
    "rede",
    /no such host|dial tcp|i\/o timeout|context deadline exceeded|connection (?:refused|reset|was forcibly)|connectex|wsarecv|TLS handshake|Error 5\d\d|unexpected EOF|ETIMEDOUT|network is unreachable/i,
  ],
];

export const driveProblemOf = (text: string): DriveProblem =>
  SIGNS.find(([, sign]) => sign.test(text))?.[0] ?? "outro";

/** Erro do Drive já explicado; o texto técnico fica em `detail`, para o registro. */
export class DriveError extends Error {
  constructor(
    readonly problem: DriveProblem,
    readonly detail: string
  ) {
    super(DRIVE_MESSAGES[problem]);
    this.name = "DriveError";
  }
}

const SECTION = /((?:^|\n)\[pessoal\][ \t]*\r?\n)([\s\S]*?)(?=\r?\n\[|$)/;

/**
 * Marca o acesso guardado como vencido, para o Rclone pedir outro ao Google. Ele confia na validade anotada, que
 * fica errada quando o relógio do Windows muda. Nada mais é alterado. null = não há o que marcar.
 */
export function withExpiredToken(conf: string): string | null {
  const section = SECTION.exec(conf);
  const line =
    section && /^([ \t]*token[ \t]*=[ \t]*)(\{.*\})[ \t]*$/m.exec(section[2]);
  if (!section || !line) return null;
  let token: { refresh_token?: unknown; expiry?: unknown };
  try {
    token = JSON.parse(line[2]);
  } catch {
    return null;
  }
  // Sem a parte que renova, vencer o acesso só pioraria.
  if (typeof token.refresh_token !== "string" || !token.refresh_token)
    return null;
  const fresh = JSON.stringify({ ...token, expiry: "2001-01-01T00:00:00Z" });
  const start = section.index + section[1].length + line.index + line[1].length;
  return conf.slice(0, start) + fresh + conf.slice(start + line[2].length);
}

export interface DriveState {
  /** "desconhecido" = ainda não falou com o Google desde que a Medusa abriu. */
  status: "ok" | "erro" | "desconhecido";
  problem: DriveProblem | null;
  message: string | null;
  at: number;
}

/** Situação do Drive depois de cada operação. */
export class DriveHealth {
  private current: DriveState = {
    status: "desconhecido",
    problem: null,
    message: null,
    at: 0,
  };

  constructor(
    private readonly onChange: (state: DriveState, before: DriveState) => void
  ) {}

  get state() {
    return this.current;
  }

  succeeded(isWrite: boolean) {
    // Com o Drive cheio, ler funciona; só um envio prova que há espaço.
    if (this.current.problem === "cheio" && !isWrite) return;
    this.set({ status: "ok", problem: null, message: null, at: Date.now() });
  }

  failed(problem: DriveProblem) {
    this.set({
      status: "erro",
      problem,
      message: DRIVE_MESSAGES[problem],
      at: Date.now(),
    });
  }

  /** Conta trocada ou Drive desligado. */
  forget() {
    this.set({
      status: "desconhecido",
      problem: null,
      message: null,
      at: Date.now(),
    });
  }

  private set(next: DriveState) {
    const before = this.current;
    this.current = next;
    if (before.status !== next.status || before.problem !== next.problem)
      this.onChange(next, before);
  }
}

/** Um envio: copia para o Drive (o destino é o segundo endereço). */
const isUpload = ([command, , target]: string[]) =>
  /^copy(?:to)?$/.test(command) && !!target?.startsWith("pessoal:");

interface GuardOptions {
  run: (args: string[]) => Promise<string>;
  /** Pede outro acesso ao Google; false = não deu, ou já tentou há pouco. */
  renew: () => Promise<boolean>;
  health: DriveHealth;
  log: (text: string, error: unknown) => void;
}

/** Executa um comando no Drive: renova o acesso recusado, anota o resultado e explica o erro. */
export function guardDrive({ run, renew, health, log }: GuardOptions) {
  const attempt = async (
    args: string[],
    mayRenew: boolean
  ): Promise<string> => {
    try {
      const output = await run(args);
      health.succeeded(isUpload(args));
      return output;
    } catch (error) {
      const { code, stderr, message } = error as {
        code?: unknown;
        stderr?: string;
        message?: string;
      };
      // Pasta ou arquivo que não existe: o Google respondeu, e quem pediu sabe o que fazer.
      if (code === 3 || code === 4) {
        health.succeeded(false);
        throw error;
      }
      const detail = String(stderr || message || error);
      const problem = driveProblemOf(detail);
      if (problem === "acesso" && mayRenew && (await renew()))
        return attempt(args, false);
      log(`Google Drive (${problem})`, error);
      health.failed(problem);
      throw new DriveError(problem, detail.split("\n")[0]);
    }
  };
  return (args: string[]) => attempt(args, true);
}
