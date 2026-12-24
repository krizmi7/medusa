import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { GameRepack, TranslatableDownloads } from "@types";
import { isPortuguese } from "@shared/l-core";
import { gameDetailsContext } from "@renderer/context";

/** Em quais opções de download a tradução para português funciona. */
export function useTranslatableDownloads(
  visible: boolean,
  repacks: GameRepack[]
) {
  const { shop, objectId, shopDetails, gameTitle } =
    useContext(gameDetailsContext);
  const enabled = isPortuguese(useTranslation().i18n.language);
  const [result, setResult] = useState<TranslatableDownloads | null>(null);
  const languages = shopDetails?.supported_languages ?? null;

  useEffect(() => {
    setResult(null);
    if (!visible || !enabled || !objectId || !repacks.length) return;
    let alive = true;
    window.electron.hydraApi
      .post<TranslatableDownloads | null>("/local/translations/downloads", {
        data: {
          shop,
          objectId,
          title: gameTitle,
          languages,
          downloads: repacks.map(({ id, title, downloadSourceName }) => ({
            id,
            title,
            source: downloadSourceName,
          })),
        },
      })
      .then((next) => alive && setResult(next))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [visible, enabled, shop, objectId, gameTitle, languages, repacks]);

  return result;
}
