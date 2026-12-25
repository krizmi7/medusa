/**
 * Medusa — quem recebe as conquistas de um jogo e em que pé está isso, numa resposta só.
 *
 * Conta pura: recebe o que foi visto na pasta, no programa e nas partidas, e escolhe uma situação. Toda resposta diz
 * três coisas: de onde é esta cópia, quem registra as conquistas e o que falta. Calibrada com os jogos reais que estão
 * descritos em scripts/medusa/fixtures/jogos.json (test-identificador.mjs).
 */
import type { AchievementOrigin } from "@types";
import type { AchievementCode } from "./achievement-code";
import type { GalaxyState } from "./galaxy-messages";
import type { InstallInfo } from "./game-identity";

export type Situation =
  | "choose"
  | "working"
  | "ready"
  | "needs-dll"
  | "quiet"
  | "elsewhere"
  | "none"
  | "unknown";

export interface Verdict {
  situation: Situation;
  title: string;
  detail: string;
  origin: AchievementOrigin | null;
  /** De onde é esta cópia do jogo. */
  edition: string | null;
  /** Quem registra as conquistas. */
  receiver: string | null;
}

export interface DllSituation {
  name: string;
  isWrongBits: boolean;
  isStored: boolean;
  /** Já se sabe que o jogo roda sem a Steam. */
  isProven: boolean;
  /** Visto na prática: só abre com a Steam. */
  needsSteam: boolean;
  isOff: boolean;
  problem?: string;
}

export interface Evidence {
  info: Pick<
    InstallInfo,
    "executable" | "gog" | "galaxySdk" | "steamApi" | "emulators" | "steamDlls"
  >;
  isFromSteam: boolean;
  /** Conquistas que a Steam lista para o jogo. */
  total: number;
  /** Sabe-se que jogo ele é na Steam, de onde vem a lista. */
  isOnSteam: boolean;
  /** A Steam respondeu, e o jogo não tem nenhuma. */
  hasNone: boolean;
  code: AchievementCode | null;
  /** Lidas do save, com regras que a Medusa conhece. */
  save: { detectable: number; total: number } | null;
  dll: DllSituation | null;
  galaxy: GalaxyState | null;
  /** Já registradas neste jogo, por qualquer caminho que não seja a cópia da Steam. */
  registered: number;
  /** Há arquivo de conquistas de emulador, e nenhum pôde ser lido. */
  isFileDamaged: boolean;
  /** Minutos jogados com tudo no lugar, sem aviso nenhum do jogo. */
  quietMinutes: number;
  /** A que mais jogadores da Steam têm, sem contar as secretas. */
  easiest: { name: string; percent: number } | null;
  copiesSteam: boolean;
}

/** Minutos sem conquista a partir dos quais vale dizer qual é a mais comum do jogo. */
const LONG_SILENCE = 60;

const GOLDBERG = "Goldberg / GSE";

const editionOf = ({ info, isFromSteam }: Evidence) => {
  if (info.gog) return "GOG";
  return isFromSteam ? "Steam" : "Fora de loja";
};

/** Cópia da GOG sem o Galaxy, só com o que sobrou da versão da Steam: as conquistas costumam ter sido desligadas. */
const isStrippedGog = ({ info }: Evidence) =>
  !!info.gog && !info.galaxySdk && info.steamDlls.length > 0;

type Answer = Omit<Verdict, "edition">;

function withoutList({ hasNone, isOnSteam }: Evidence): Answer {
  const base = { situation: "none", origin: null, receiver: null } as const;
  if (hasNone) {
    return {
      ...base,
      title: "Este jogo não tem conquistas",
      detail: "A Steam não lista nenhuma conquista para ele.",
    };
  }
  if (!isOnSteam) {
    return {
      ...base,
      title: "Jogo fora da Steam",
      detail:
        "A lista de conquistas vem da Steam, e a Medusa não achou este jogo lá.",
    };
  }
  return {
    ...base,
    situation: "unknown",
    title: "Falta a lista de conquistas",
    detail:
      "A Medusa não conseguiu baixar da Steam a lista deste jogo. Ela tenta de novo sozinha, com internet.",
  };
}

function needsDll(dll: DllSituation, evidence: Evidence): Answer {
  const base = { origin: "goldberg", receiver: "Goldberg" } as const;
  if (dll.needsSteam) {
    return {
      situation: "elsewhere",
      title: "Conquistas ficam na sua conta Steam",
      detail: "Este jogo só abre com a Steam, então é ela que registra.",
      origin: null,
      receiver: "Steam",
    };
  }
  if (dll.isOff) {
    return {
      ...base,
      situation: "needs-dll",
      title: "DLL original no lugar",
      detail: `Você pediu a ${dll.name} original de volta. Com ela, as conquistas não são registradas.`,
    };
  }
  if (isStrippedGog(evidence)) {
    return {
      ...base,
      situation: "unknown",
      title: "Talvez não tenha conquistas",
      detail: dll.isStored
        ? "Esta versão da GOG veio sem o Galaxy, que é por onde a GOG entrega conquistas. A Medusa tenta pela DLL do Goldberg que você guardou."
        : `Esta versão da GOG veio sem o Galaxy, que é por onde a GOG entrega conquistas. Se você guardar a ${dll.name} do Goldberg em Configurações → Compatibilidade → Conquistas, a Medusa tenta por ela.`,
    };
  }
  const title = "Falta a DLL do Goldberg";
  if (dll.problem)
    return { ...base, situation: "needs-dll", title, detail: dll.problem };
  if (!dll.isStored) {
    return {
      ...base,
      situation: "needs-dll",
      title,
      detail: `O jogo entrega as conquistas à Steam, e esta cópia não passa por ela. Guarde a ${dll.name} do Goldberg em Configurações → Compatibilidade → Conquistas: a Medusa coloca no jogo sozinha.`,
    };
  }
  return {
    ...base,
    situation: "needs-dll",
    title: dll.isProven ? "A DLL entra ao jogar" : title,
    detail: dll.isProven
      ? `A Medusa coloca a ${dll.name} do Goldberg que você guardou quando você abrir o jogo por ela.`
      : `Você já guardou a ${dll.name}. Jogue uma vez pela Medusa: se o jogo rodar sem a Steam, ela coloca a DLL sozinha.`,
  };
}

/**
 * Muito tempo sem conquista não prova defeito: a primeira de um jogo pode demorar horas. A situação não muda; a
 * conquista mais comum da Steam vira a referência para a própria pessoa conferir.
 */
function stillWaiting({ quietMinutes, easiest }: Evidence) {
  if (quietMinutes < LONG_SILENCE) return {};
  if (!easiest)
    return {
      detail:
        "Está tudo no lugar. Você ainda não ganhou nenhuma, e em alguns jogos a primeira demora.",
    };
  return {
    detail: `Está tudo no lugar, e a primeira pode demorar. A mais comum deste jogo é “${easiest.name}” (${easiest.percent}% dos jogadores têm). Se você já a ganhou e ela não apareceu aqui, esta versão não avisa.`,
  };
}

function withEmulator(evidence: Evidence): Answer {
  const { info, registered, isFileDamaged } = evidence;
  const isGoldberg = info.emulators.includes(GOLDBERG);
  const receiver = isGoldberg ? "Goldberg" : info.emulators[0];
  const base = {
    origin: isGoldberg ? "goldberg" : "emulador",
    receiver,
  } as const;
  if (isFileDamaged) {
    return {
      ...base,
      situation: "unknown",
      title: "Arquivo de conquistas não lido",
      detail:
        "A Medusa achou o arquivo de conquistas deste jogo, mas não conseguiu entender o conteúdo. Ela tenta de novo quando ele mudar.",
    };
  }
  if (registered) {
    return {
      ...base,
      situation: "working",
      title: "Conquistas funcionando",
      detail: "Quando você ganha uma, ela aparece aqui na hora.",
    };
  }
  if (isStrippedGog(evidence)) {
    return {
      ...base,
      situation: "unknown",
      title: "Talvez não tenha conquistas",
      detail:
        "Esta versão da GOG veio sem o Galaxy, que é por onde a GOG entrega conquistas. A DLL está no lugar, caso o jogo ainda avise.",
    };
  }
  return {
    ...base,
    situation: "ready",
    title: "Pronto para receber conquistas",
    detail: "Está tudo no lugar. Falta só ganhar a primeira conquista.",
    ...stillWaiting(evidence),
  };
}

function withGalaxy(evidence: Evidence, state: GalaxyState): Answer {
  const base = { origin: "medusa-local", receiver: "Medusa" } as const;
  const elsewhere = { origin: null, receiver: "GOG Galaxy" } as const;
  if (state === "protected") {
    return {
      ...elsewhere,
      receiver: null,
      situation: "elsewhere",
      title: "Seu progresso veio primeiro",
      detail:
        "Com as conquistas ligadas, este jogo abria outra pasta de saves. A Medusa parou de recebê-las para você continuar de onde estava.",
    };
  }
  if (state === "taken") {
    return {
      ...elsewhere,
      situation: "elsewhere",
      title: "O GOG Galaxy está recebendo",
      detail:
        "Ele está aberto e fica com as conquistas. Para a Medusa receber, feche o GOG Galaxy antes de jogar.",
    };
  }
  if (evidence.registered) {
    return {
      ...base,
      situation: "working",
      title: "Conquistas funcionando",
      detail: "O jogo avisa a Medusa direto, sem o GOG Galaxy.",
    };
  }
  if (state === "silent") {
    return {
      ...elsewhere,
      situation: "quiet",
      title: "O jogo não se ligou à Medusa",
      detail:
        "Você jogou e ele não procurou a Medusa. Versões antigas da DLL da GOG só falam com o GOG Galaxy instalado. Ela tenta de novo cada vez que você joga.",
    };
  }
  return {
    ...base,
    situation: "ready",
    title: "Pronto para receber conquistas",
    detail:
      state === "linked"
        ? "O jogo já se ligou à Medusa. Falta só ganhar a primeira conquista."
        : "O jogo entrega as conquistas ao GOG Galaxy, e a Medusa recebe no lugar dele. Abra o jogo pela Medusa, com o GOG Galaxy fechado.",
    ...(state === "linked" ? stillWaiting(evidence) : {}),
  };
}

function choose(evidence: Evidence): Answer {
  const { info, code, dll, galaxy, save, total } = evidence;
  if (!info.executable) {
    return {
      situation: "choose",
      title: "Escolha o executável do jogo",
      detail: "Com ele, a Medusa vê sozinha como registrar as conquistas.",
      origin: null,
      receiver: null,
    };
  }
  if (save) {
    return {
      situation: "working",
      title: "Conquistas pelo save",
      detail: save.total
        ? `A Medusa libera as que o save comprova: ${save.detectable} de ${save.total}.`
        : "A Medusa libera as que o save comprova.",
      origin: "medusa-local",
      receiver: "Medusa",
    };
  }
  if (!total) return withoutList(evidence);
  if (dll?.isWrongBits) return needsDll(dll, evidence);
  // Visto na prática vale mais que qualquer arquivo na pasta.
  if (galaxy === "linked") return withGalaxy(evidence, galaxy);
  if (info.emulators.length) return withEmulator(evidence);
  if (galaxy) return withGalaxy(evidence, galaxy);
  if (evidence.isFromSteam) {
    return {
      situation: "elsewhere",
      title: "Conquistas ficam na sua conta Steam",
      detail: evidence.copiesSteam
        ? "A Steam registra, e a Medusa copia para cá."
        : "A Steam registra. Para vê-las aqui, ative “Conquistas da Steam” nos Ajustes.",
      origin: "steam-importado",
      receiver: "Steam",
    };
  }
  if (dll) return needsDll(dll, evidence);
  // Nem a Steam nem a GOG na pasta, ou o programa não as chama: não há a quem o jogo avisar.
  const isDeaf = !info.steamApi && !info.galaxySdk;
  if (code?.isComplete && !code.callsSteam && !code.callsGalaxy) {
    return {
      situation: "none",
      title: "Esta versão não avisa conquistas",
      detail:
        "A Medusa leu o programa inteiro, e ele não pede conquistas a nenhuma loja. Ela ainda confere os saves cada vez que você joga.",
      origin: null,
      receiver: null,
    };
  }
  if (isDeaf) {
    return {
      situation: "none",
      title: "Esta versão não avisa conquistas",
      detail:
        "Falta nesta cópia a parte da Steam ou da GOG que entrega as conquistas. A Medusa ainda confere os saves cada vez que você joga.",
      origin: null,
      receiver: null,
    };
  }
  return {
    situation: "unknown",
    title: "Ainda não dá para saber",
    detail:
      "Abra o jogo uma vez pela Medusa para ela ver como ele entrega as conquistas.",
    origin: null,
    receiver: null,
  };
}

export function identify(evidence: Evidence): Verdict {
  return {
    ...choose(evidence),
    edition: evidence.info.executable ? editionOf(evidence) : null,
  };
}
