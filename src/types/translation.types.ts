export type TranslationKind = "texto" | "dublagem" | "texto-dublagem";
export type TranslationVerdict = "boa" | "talvez" | "improvavel";
export type TranslationReason =
  | "nome-igual"
  | "outra-edicao"
  | "mais-antiga"
  | "mesmo-nome"
  | "loja-certa"
  | "loja-diferente"
  | "versao-certa"
  | "versao-diferente"
  | "versao-desconhecida"
  /** O jogo instalado foi gerado depois da última atualização da tradução. */
  | "jogo-mais-novo";

export interface TranslationFile {
  url: string;
  /** Nome do arquivo sem a extensão e sem o endereço do site. */
  name: string;
  /** Equipe que fez a tradução, pela pasta do repositório. */
  team: string | null;
}

export interface TranslationOption {
  id: string;
  title: string;
  game: string;
  kind: TranslationKind;
  language: "pt-BR" | "pt-PT";
  version: string;
  supported: string;
  size: string;
  credits: string;
  notes: string[];
  link: string;
  verdict: TranslationVerdict;
  reasons: TranslationReason[];
  files: TranslationFile[];
}

export interface TranslationJob {
  stage:
    | "baixando"
    | "conferindo"
    | "guardando"
    | "aplicando"
    | "instalador"
    | "pronto"
    | "erro"
    | "cancelado"
    /** O instalador fechou sem mudar nada no jogo. */
    | "nada-mudou"
    /** Não cabe a cópia de segurança do jogo. */
    | "sem-espaco"
    /** Os arquivos da tradução são de outra versão do jogo: nada foi mudado. */
    | "incompativel"
    /** Só o instalador original sabe aplicar esta: a pessoa decide se quer abri-lo. */
    | "so-instalador"
    /** O pacote traz um instalador para cada loja. */
    | "escolher"
    /** Pacote sem instalador, para seguir as instruções da postagem. */
    | "pasta";
  /** Postagem da tradução. */
  id: string;
  /** De 0 a 1. */
  progress: number;
  message: string | null;
  folder: string;
  installers: string[];
}

/** Por que a Medusa acha que o jogo já está em português, sem ter sido ela que traduziu. */
export interface TranslationSign {
  /** Rastro de um instalador de tradução, nome da pasta ou frases em português nos arquivos. */
  kind: "instalador" | "nome" | "textos";
  /** Como a tradução instalada se chama, quando o instalador deixou registrado. */
  name: string | null;
}

export interface GameTranslations {
  /** O que a loja diz do português: do Brasil, só de Portugal, nenhum ou sem informação. */
  official: "br" | "pt" | "nao" | "desconhecido";
  /** false = a lista do site ainda não pôde ser lida (sem internet na primeira vez). */
  available: boolean;
  installed: boolean;
  folder: string | null;
  store: string | null;
  options: TranslationOption[];
  applied: {
    id: string;
    title: string;
    version: string;
    link: string;
    appliedAt: string;
    /** Há cópia de segurança para voltar o jogo ao original. */
    undo: boolean;
    /** false = uma atualização do jogo tirou a tradução. */
    intact: boolean;
    /** A tradução aplicada é de outra versão do jogo, que pode dar erro. */
    mismatch: boolean;
    /** Os textos foram adaptados para a versão instalada: frases em português e frases ao todo. */
    adapted: { done: number; total: number } | null;
    /** Versão nova da tradução no site. */
    update: string | null;
  } | null;
  /** O jogo já estava em português antes da Medusa. */
  already: TranslationSign | null;
  donationUrl: string;
  job: TranslationJob | null;
}

export interface TranslatableDownloads {
  /** Versões do jogo que a tradução aceita, como o site escreve. */
  supported: string;
  /** Opções de download em que a tradução funciona. */
  compatible: string[];
}
