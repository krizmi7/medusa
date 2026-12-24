import type {
  GameTranslations,
  TranslationJob,
  TranslationOption,
  TranslationSign,
} from "@types";
import { l } from "@shared/l";

export const kindText = (kind: TranslationOption["kind"]) => {
  if (kind === "dublagem") return l("Dublagem");
  return kind === "texto"
    ? l("Textos e legendas")
    : l("Textos, legendas e dublagem");
};

/** De onde a Medusa tirou que o jogo já está em português. */
export const signText = ({ kind, name }: TranslationSign) => {
  if (name) return name;
  if (kind === "instalador") return l("Há uma tradução instalada nele");
  return kind === "nome"
    ? l("O nome do jogo ou da pasta diz que ele está em português")
    : l("Há frases em português nos arquivos do jogo");
};

/** "1.2" → "Versão 1.2"; sem número, nada. */
export const versionText = (version: string) =>
  /\d/.test(version) ? l("Versão {{versao}}", { versao: version }) : "";

export const verdictText = (
  { verdict, reasons }: TranslationOption,
  installed: boolean
) => {
  if (verdict === "improvavel")
    return l("Deve ser de outro jogo com o mesmo nome");
  if (reasons.includes("jogo-mais-novo"))
    return l("Feita para uma versão anterior do jogo");
  if (reasons.includes("versao-diferente"))
    return l("Feita para outra versão do jogo");
  if (reasons.includes("loja-diferente"))
    return l("Feita para o jogo de outra loja");
  if (verdict === "talvez") return l("Feita para outra edição do jogo");
  if (!installed) return l("Feita para este jogo");
  if (reasons.includes("versao-certa"))
    return l("Serve para a sua versão do jogo");
  return reasons.includes("versao-desconhecida")
    ? l("Versão do jogo não confirmada")
    : l("Feita para este jogo");
};

export const reasonText = (
  option: TranslationOption,
  data: GameTranslations
): string => {
  const { reasons, supported } = option;
  if (reasons.includes("mais-antiga")) {
    return l(
      "Ela é mais antiga que este jogo, então foi feita para o original e não para este."
    );
  }
  if (reasons.includes("mesmo-nome")) {
    return l("O site tem outra tradução que diz ser deste jogo.");
  }
  if (!data.installed) return "";
  if (reasons.includes("jogo-mais-novo")) {
    return l(
      "O seu jogo é mais novo que ela, que foi feita para: {{versoes}}. A Medusa tenta adaptar os textos; se não der, não mexe no jogo.",
      { versoes: supported }
    );
  }
  if (
    reasons.includes("versao-diferente") ||
    reasons.includes("loja-diferente")
  ) {
    return l(
      "Ela foi feita para: {{versoes}}. A Medusa tenta adaptar os textos; se não der, não mexe no jogo.",
      {
        versoes: supported,
      }
    );
  }
  if (option.verdict === "talvez") {
    return l(
      "O site publicou para {{jogo}}. A Medusa confere os arquivos antes de aplicar.",
      {
        jogo: option.game,
      }
    );
  }
  if (reasons.includes("versao-certa")) {
    return l(
      "A Medusa conferiu a versão instalada com as que a tradução aceita."
    );
  }
  if (reasons.includes("versao-desconhecida")) {
    return l(
      "Ela foi feita para: {{versoes}}. A Medusa confere os arquivos antes de aplicar.",
      { versoes: supported }
    );
  }
  return l(
    "A Medusa compara os arquivos do jogo com os da tradução antes de mexer em qualquer coisa."
  );
};

export const officialText = (official: GameTranslations["official"]) =>
  official === "pt"
    ? l("Só em português de Portugal")
    : l("Sem português do Brasil");

export const isWorking = (job: TranslationJob | null | undefined) =>
  !!job &&
  ["baixando", "conferindo", "guardando", "aplicando", "instalador"].includes(
    job.stage
  );

export const stageText = ({ stage, progress }: TranslationJob) => {
  const percent = progress ? ` ${Math.floor(progress * 100)}%` : "";
  switch (stage) {
    case "baixando":
      return l("Baixando a tradução") + percent;
    case "conferindo":
      return l("Conferindo os arquivos");
    case "guardando":
      return l("Guardando uma cópia do jogo") + percent;
    case "aplicando":
      return l("Traduzindo o jogo") + percent;
    case "instalador":
      return l("Siga o instalador da tradução");
    default:
      return "";
  }
};
