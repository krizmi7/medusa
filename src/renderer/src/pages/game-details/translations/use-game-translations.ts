import { useCallback, useContext, useEffect, useState } from "react";
import type { GameTranslations, TranslationJob } from "@types";
import { useTranslation } from "react-i18next";
import { isPortuguese } from "@shared/l-core";
import { gameDetailsContext } from "@renderer/context";
import { isWorking } from "./translation-texts";

const POLL_EVERY = 500;

/** Traduções do jogo aberto e o andamento do que estiver sendo aplicado. */
export function useGameTranslations() {
  const { game, shop, objectId, shopDetails, gameTitle, isLoading } =
    useContext(gameDetailsContext);
  // Com a Medusa em inglês, traduções para português ficam desligadas.
  const enabled = isPortuguese(useTranslation().i18n.language);
  const [data, setData] = useState<GameTranslations | null>(null);
  const [job, setJob] = useState<TranslationJob | null>(null);

  const title = game?.title || shopDetails?.name || gameTitle;
  const languages = shopDetails?.supported_languages ?? null;
  const executable = game?.executablePath ?? null;
  const lastPlayed = game?.lastTimePlayed ? String(game.lastTimePlayed) : "";

  const send = useCallback(
    <T>(action: string, extra: Record<string, unknown> = {}) =>
      window.electron.hydraApi.post<T>(`/local/translations${action}`, {
        data: { shop, objectId, ...extra },
      }),
    [shop, objectId]
  );

  const load = useCallback(async () => {
    const result = await send<GameTranslations | null>("", {
      title,
      languages,
    });
    return result;
  }, [send, title, languages]);

  const reload = useCallback(async () => {
    if (!enabled) return;
    const result = await load().catch(() => null);
    setData(result);
    setJob(result?.job ?? null);
  }, [load, enabled]);

  useEffect(() => {
    setData(null);
    setJob(null);
  }, [shop, objectId, enabled]);

  useEffect(() => {
    if (!enabled || isLoading || !title || !objectId) return;
    let alive = true;
    load()
      .then((result) => {
        if (!alive) return;
        setData(result);
        setJob(result?.job ?? null);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [enabled, isLoading, title, objectId, load, executable, lastPlayed]);

  const working = isWorking(job);
  useEffect(() => {
    if (!working) return;
    const timer = setInterval(() => {
      send<TranslationJob | null>("/job")
        .then((next) => {
          setJob(next);
          if (!isWorking(next)) void reload();
        })
        .catch(() => undefined);
    }, POLL_EVERY);
    return () => clearInterval(timer);
  }, [working, send, reload]);

  return { data, job, setJob, send, reload };
}

export type TranslationActions = ReturnType<typeof useGameTranslations>;
