/**
 * Medusa — escolha de save em conflito (parecida com a da Steam).
 *
 * Quando o save deste PC e o do Google Drive mudaram de formas diferentes, o motor (libre/cloud.cjs)
 * pergunta qual vale. Antes era uma caixa de mensagem com botões "Drive · data (abc123)". Agora abre
 * uma janela com um cartão por versão: data, arquivos, tamanho e — quando o Medusa sabe ler o save —
 * o progresso no jogo, destacando "Mais recente" e "Mais progresso".
 *
 * A janela pede os dados e devolve a resposta pelo hydraApi (/local/saves/choice e /answer).
 * Fechar a janela = "Decidir depois" (nada é alterado).
 */
import crypto from "node:crypto";
import { playtimeInSave } from "./save-playtime";
import fs from "node:fs";
import path from "node:path";
import type { Game } from "@types";
import { logger } from "./logger";
import { l, ln, locale } from "@shared/l";

export interface SaveProgress {
  /** Número para comparar versões (maior = mais avançado). */
  score: number;
  /** Texto curto para a tela (ex.: "9,4 h de jogo"). */
  label: string;
}

export interface SaveOption {
  id: string;
  files: number;
  bytes: number;
  date: string | null;
  progress: SaveProgress | null;
}

export interface SaveChoiceRequest {
  title: string;
  coverUrl: string | null;
  heroUrl: string | null;
  options: SaveOption[];
  /** Id da opção mais recente e da com mais progresso (quando dá para saber). */
  newest: string | null;
  mostProgress: string | null;
}

const pending = new Map<string, { request: SaveChoiceRequest; resolve: (choice: string | undefined) => void }>();

/** Para a janela: os dados da escolha pendente. */
export function saveChoiceRequest(token: string) {
  return pending.get(token)?.request ?? null;
}

/** Resposta da janela (undefined = decidir depois). */
export function answerSaveChoice(token: string, choice: string | undefined) {
  const entry = pending.get(token);
  if (!entry) return false;
  pending.delete(token);
  const valid = choice === undefined || entry.request.options.some((option) => option.id === choice);
  entry.resolve(valid ? choice : undefined);
  return true;
}

/** A Medusa está fechando: escolhas abertas valem "decidir depois" (nada é alterado). */
export function cancelSaveChoices() {
  for (const token of [...pending.keys()]) answerSaveChoice(token, undefined);
}

function pick(options: SaveOption[]) {
  const dated = options.filter((option) => option.date);
  const newest = dated.length
    ? dated.reduce((a, b) => (new Date(b.date!).getTime() > new Date(a.date!).getTime() ? b : a)).id
    : null;
  // "Mais progresso" só quando todas as versões têm progresso e uma é maior que as outras.
  const scored = options.every((option) => option.progress);
  let mostProgress: string | null = null;
  if (scored && options.length > 1) {
    const best = options.reduce((a, b) => (b.progress!.score > a.progress!.score ? b : a));
    if (options.filter((option) => option.progress!.score === best.progress!.score).length === 1) mostProgress = best.id;
  }
  return { newest, mostProgress };
}

/** Abre a janela de escolha e espera a resposta. */
export async function askSaveChoice(
  game: Pick<Game, "title" | "shop" | "objectId">,
  options: SaveOption[]
): Promise<string | undefined> {
  const token = crypto.randomUUID();
  const { gamesShopAssetsSublevel, gamesSublevel, levelKeys } = await import("@main/level");
  const { localizeArt } = await import("./art/game-art");
  const key = levelKeys.game(game.shop, game.objectId);
  const stored = await gamesSublevel.get(key).catch(() => null);
  const assets = localizeArt(await gamesShopAssetsSublevel.get(key).catch(() => null));
  const request: SaveChoiceRequest = {
    title: game.title,
    coverUrl: stored?.customCoverImageUrl || assets?.coverImageUrl || null,
    heroUrl: stored?.customHeroImageUrl || assets?.libraryHeroImageUrl || stored?.libraryHeroImageUrl || null,
    options,
    ...pick(options),
  };
  const { WindowManager } = await import("./window-manager");
  return new Promise<string | undefined>((resolve) => {
    pending.set(token, { request, resolve });
    try {
      const window = WindowManager.createSaveChoiceWindow(token);
      window.on("closed", () => answerSaveChoice(token, undefined));
    } catch (error) {
      logger.error("Escolha de save: não foi possível abrir a janela", error);
      answerSaveChoice(token, undefined);
    }
  });
}

// ---------------------------------------------------------------------------------------------
// Progresso dentro do save (para comparar versões). Só o que dá para ler com segurança.
// ---------------------------------------------------------------------------------------------

/**
 * Progresso de uma versão do save: `files` são as cópias (path) e o caminho original no PC de origem.
 * Conhece o tempo de jogo gravado nos saves do RPG Maker (XP, VX, VX Ace, MV e MZ: save-playtime.ts) e os jogos com regras de progresso
 * do Medusa (Cuphead, BLACK SOULS configurado). Para os outros jogos devolve null: a tela compara só
 * data e tamanho, sem inventar progresso.
 */
export async function saveProgressOf(
  game: Pick<Game, "shop" | "objectId" | "executablePath" | "winePrefixPath">,
  files: { path: string; original: string }[]
): Promise<SaveProgress | null> {
  const { findSaveProvider } = await import("./achievements/save-progress");
  const { inspectInstall } = await import("./achievements/game-identity");

  // Tempo de jogo gravado pelo próprio jogo (RPG Maker XP/VX/VX Ace/MV/MZ): o maior entre os slots.
  let playedMs = 0;
  for (const file of files) {
    try {
      playedMs = Math.max(playedMs, playtimeInSave(file.original, fs.readFileSync(file.path)) ?? 0);
    } catch {
      /* slot ilegível */
    }
  }

  // Conquistas que o save comprova (mesmas regras usadas para liberá-las).
  let proven: number | null = null;
  const provider = findSaveProvider(game, inspectInstall(game));
  if (provider) {
    const names = new Set(provider.saveFiles(game).map((file) => path.basename(file).toLowerCase()));
    const matching = files.filter((file) => names.has(path.basename(file.original).toLowerCase()));
    if (matching.length) {
      const saveFiles = matching.flatMap((file) => {
        try {
          const data = fs.readFileSync(file.path);
          return [{ path: file.path, mtimeMs: fs.statSync(file.path).mtimeMs, data, text: data.toString("utf8").replace(/^﻿/, "") }];
        } catch {
          return [];
        }
      });
      proven = provider.evaluate(saveFiles, game).length;
    }
  }

  if (!playedMs && proven === null) return null;
  const parts: string[] = [];
  if (playedMs) parts.push(l("{{horas}} h de jogo", { horas: (playedMs / 3600000).toLocaleString(locale(), { maximumFractionDigits: 1 }) }));
  if (proven !== null) parts.push(ln(proven, "{{count}} conquista no save", "{{count}} conquistas no save"));
  // Tempo de jogo pesa mais; conquistas desempatam.
  return { score: Math.round(playedMs / 1000 * 60) * 1000 + (proven ?? 0), label: parts.join(" · ") };
}
