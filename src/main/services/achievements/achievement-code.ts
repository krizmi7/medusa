/**
 * Medusa — para onde o jogo instalado manda as conquistas, visto no próprio programa.
 *
 * Só lê. Procura os nomes internos das conquistas (os da Steam) e a chamada que as entrega. Serve para explicar com
 * base no que há no jogo, em vez de supor pela loja: uma versão da GOG pode ainda chamar a Steam, ter o Galaxy ou não
 * ter conquista nenhuma. Nada é marcado a partir daqui. Testado em scripts/medusa/test-conquistas.mjs.
 */
import fs from "node:fs/promises";
import path from "node:path";
import { msg } from "@shared/l";
import type { InstallInfo } from "./game-identity";
import { ALONE_MINUTES, isInSteamLibrary } from "./runs-alone";

export interface AchievementCode {
  /** Quantas conquistas o programa cita, das que existem na Steam. */
  cited: number;
  total: number;
  /** O programa chama a parte de conquistas da Steam / do GOG Galaxy. */
  callsSteam: boolean;
  callsGalaxy: boolean;
  /** Tudo o que interessa foi lido (o jogo não passa do limite). */
  isComplete: boolean;
}

const PIECE = 2 * 1024 * 1024;
const MAX_READ = 256 * 1024 * 1024;
const MAX_FILES = 400;

/** Onde fica o código: o programa, as bibliotecas dele e o que o Unity gera. */
const CODE = /\.(?:exe|dll)$|^global-metadata\.dat$/i;
/** Da Steam, do Galaxy, do Windows e de instaladores: citam as chamadas, mas não são o jogo. */
const NOT_GAME =
  /^(?:steam_api|steamclient|galaxy|gog|unins|uninstall|vc_?redist|dxsetup|dotnet|crash|unitycrash|d3d|xinput|msvc|vcruntime|ucrtbase|api-ms|mscorlib|system\.|mono)/i;

const STEAM_CALLS = ["SteamUserStats", "STEAMUSERSTATS_INTERFACE", "SteamAPI_ISteamUserStats"];
const GALAXY_CALLS = ["galaxy::api", "GalaxyPeer", "Galaxy.Api", "IStats@api@galaxy"];

const inBoth = (text: string) => [Buffer.from(text, "latin1"), Buffer.from(text, "utf16le")];

async function codeFiles(root: string) {
  const found: { file: string; size: number }[] = [];
  const pending = [{ folder: root, depth: 0 }];
  while (pending.length && found.length < MAX_FILES) {
    const { folder, depth } = pending.shift()!;
    const entries = await fs.readdir(folder, { withFileTypes: true }).catch(() => []);
    for (const entry of entries) {
      const file = path.join(folder, entry.name);
      if (entry.isDirectory()) {
        if (depth < 4 && !/redist|directx|^\./i.test(entry.name)) pending.push({ folder: file, depth: depth + 1 });
      } else if (CODE.test(entry.name) && !NOT_GAME.test(entry.name)) {
        const stat = await fs.stat(file).catch(() => null);
        if (stat) found.push({ file, size: stat.size });
      }
    }
  }
  return found.slice(0, MAX_FILES);
}

/** O nome inteiro, e não o começo de outro: ACH_KILL_1 dentro de ACH_KILL_10 não conta. */
function citesWhole(data: Buffer, needle: Buffer, width: number) {
  const isNamePart = (at: number) =>
    at >= 0 && at < data.length && /\w/.test(String.fromCharCode(data[at])) && (width === 1 || data[at + 1] === 0);
  for (let at = data.indexOf(needle); at >= 0; at = data.indexOf(needle, at + 1))
    if (!isNamePart(at + needle.length) && !isNamePart(at - width)) return true;
  return false;
}

export async function readAchievementCode(executable: string, names: string[]): Promise<AchievementCode> {
  const files = (await codeFiles(path.dirname(executable))).sort(
    // O programa escolhido vem primeiro; depois, do menor para o maior.
    (a, b) => +(b.file === executable) - +(a.file === executable) || a.size - b.size
  );
  const left = new Map(names.map((name) => [name, inBoth(name)]));
  // Os nomes costumam começar igual (ACH_...): sem o começo num pedaço, não é preciso procurar cada um.
  const startOf = (name: string) => name.slice(0, 4);
  const starts = [...new Set(names.map(startOf))].map((start) => [start, inBoth(start)] as const);
  const result: AchievementCode = { cited: 0, total: names.length, callsSteam: false, callsGalaxy: false, isComplete: true };
  const overlap = 256;
  const piece = Buffer.alloc(PIECE + overlap);
  const steam = STEAM_CALLS.flatMap(inBoth);
  const galaxy = GALAXY_CALLS.flatMap(inBoth);
  let budget = MAX_READ;

  for (const { file } of files) {
    const handle = await fs.open(file, "r").catch(() => null);
    if (!handle) {
      result.isComplete = false;
      continue;
    }
    try {
      let kept = 0;
      for (let read = PIECE; read === PIECE; ) {
        if (budget <= 0) {
          result.isComplete = false;
          break;
        }
        // Um pedaço por vez, para não travar a Medusa; o fim de um se repete no começo do outro.
        read = (await handle.read(piece, kept, PIECE)).bytesRead;
        budget -= read;
        const data = piece.subarray(0, kept + read);
        result.callsSteam ||= steam.some((call) => data.includes(call));
        result.callsGalaxy ||= galaxy.some((call) => data.includes(call));
        const present = new Set(starts.filter(([, forms]) => forms.some((form) => data.includes(form))).map(([start]) => start));
        for (const [name, [narrow, wide]] of left)
          if (!present.has(startOf(name))) continue;
          else if (citesWhole(data, narrow, 1) || citesWhole(data, wide, 2)) left.delete(name);
        kept = Math.min(overlap, data.length);
        data.copy(piece, 0, data.length - kept);
      }
    } catch {
      result.isComplete = false;
    } finally {
      await handle.close();
    }
  }
  result.cited = names.length - left.size;
  return result;
}

const known = new Map<string, { stamp: string; code: Promise<AchievementCode> }>();

/** Só lê de novo quando o programa ou a lista de conquistas mudam. */
export async function achievementCodeOf(executable: string, names: string[]): Promise<AchievementCode | null> {
  const stat = await fs.stat(executable).catch(() => null);
  if (!stat || !names.length) return null;
  const stamp = `${stat.size}|${stat.mtimeMs}|${names.length}`;
  const last = known.get(executable);
  if (last?.stamp === stamp) return last.code;
  const code = readAchievementCode(executable, names);
  known.set(executable, { stamp, code });
  code.catch(() => known.delete(executable));
  return code;
}

/** Poucos nomes podem ser coincidência (nomes curtos, como "Win"). */
export const citesAchievements = ({ cited, total }: AchievementCode) => cited >= Math.min(3, total) && cited >= total * 0.3;

/**
 * O programa chama a parte de conquistas da Steam, e o jogo tem conquistas lá. Os nomes podem não estar no programa (a
 * Unreal guarda nos dados do jogo): para usar o Goldberg isso basta, porque quem libera cada uma é o próprio jogo.
 */
export const deliversToSteam = ({ total, callsSteam, callsGalaxy }: AchievementCode) => total > 0 && callsSteam && !callsGalaxy;

/**
 * Por que nada é registrado agora, só com o que foi visto no jogo: a loja de onde ele veio não prova nada. Sem uma
 * causa vista, a Medusa diz que ainda não sabe e continua conferindo.
 */
export function explainUntracked({ info, code, saves, copiesSteam }: {
  info: Pick<InstallInfo, "executable" | "gog" | "galaxySdk" | "steamApi" | "steamDlls" | "emulators">;
  code: AchievementCode | null;
  /** Arquivos de save já conferidos; undefined = ainda não procurou. */
  saves: number | undefined;
  copiesSteam: boolean;
}): { status: "unsupported" | "waiting"; title: string; detail: string } {
  const again = msg("Ela confere os saves de novo cada vez que você fecha o jogo.");
  const checked = saves === 1
    ? msg("No arquivo de save que ela achou, não há registro de conquistas.")
    : `Nos ${saves} arquivos de save que ela achou, não há registro de conquistas.`;
  const next = saves ? `${checked} ${again}` : again;
  const cites = !!code && citesAchievements(code);

  const isSteamCopy = !!info.executable && isInSteamLibrary(info.executable);

  if (!isSteamCopy && !info.gog && !info.galaxySdk && code && deliversToSteam(code) && info.steamDlls.some(({ isValve }) => isValve)) {
    return {
      status: "waiting",
      title: "Conferindo se o jogo roda sem a Steam",
      detail: `Este jogo entrega as conquistas à Steam. Jogue ${ALONE_MINUTES} minutos com a Steam fechada: se ele rodar, a Medusa usa o Goldberg na próxima vez que você abrir.`,
    };
  }
  if (info.steamApi && !info.gog && !info.emulators.length && (isSteamCopy || !code?.isComplete)) {
    return {
      status: "unsupported",
      title: "Conquistas ficam na Steam",
      detail: copiesSteam
        ? "Este jogo usa a Steam original: as conquistas vão para a sua conta Steam e o Medusa copia o que a Steam guarda no PC."
        : "Este jogo usa a Steam original. Ative \"Conquistas da Steam\" nos Ajustes para o Medusa copiar as que a Steam guarda no PC.",
    };
  }
  if (cites && code.callsSteam) {
    return {
      status: "unsupported",
      title: "Este jogo só entrega as conquistas à Steam",
      detail: `A Medusa conferiu o programa: ele tem ${code.cited} das ${code.total} conquistas, mas pede à Steam para guardar, e esta versão roda sem ela. ${next}`,
    };
  }
  if (info.galaxySdk || code?.callsGalaxy) {
    return {
      status: "unsupported",
      title: "Conquistas ficam na conta GOG",
      detail: `O jogo entrega as conquistas ao GOG Galaxy, quando ele está aberto. ${next}`,
    };
  }
  if (code?.isComplete && !code.cited) {
    return {
      status: "unsupported",
      title: "Esta versão parece não ter conquistas",
      detail: `A Medusa procurou os nomes das ${code.total} conquistas no programa e não achou nenhum. ${next}`,
    };
  }
  return {
    status: "waiting",
    title: "Ainda sem prova das conquistas",
    detail: `A Medusa ainda não sabe onde este jogo guarda as conquistas. ${next}`,
  };
}
