import type { LibraryGame } from "@types";
import { l } from "@shared/l";
import { useEffect, useState } from "react";
import { IS_DESKTOP } from "../../constants";

interface SaveInfo {
  driveEnabled: boolean;
  driveFailed: boolean;
  isPending: boolean;
  lastSyncId: string | null;
}

/** Espera o foco parar no jogo: passar rápido pela lista não consulta nada. */
const REST_MS = 900;
const cache = new Map<string, { info: SaveInfo; at: number }>();
const CACHE_MS = 60_000;

const toText = (info: SaveInfo) => {
  if (!info.driveEnabled) return null;
  if (info.driveFailed)
    return l("Erro no Google Drive: o save está só neste PC");
  if (info.isPending) return l("O último save não foi enviado ao Google Drive");
  return info.lastSyncId
    ? l("Save guardado no Google Drive")
    : l("Save ainda sem cópia no Google Drive");
};

/** Situação do save no Google Drive, só com o que este PC já sabe (não acessa a rede). */
export function useSaveStatus(game: LibraryGame | null) {
  const [status, setStatus] = useState<{ id: string; info: SaveInfo } | null>(
    null
  );
  const id = game?.id;
  const shop = game?.shop;
  const objectId = game?.objectId;

  useEffect(() => {
    if (!IS_DESKTOP || !id || !shop || !objectId) return;

    const cached = cache.get(id);
    if (cached && Date.now() - cached.at < CACHE_MS) {
      setStatus({ id, info: cached.info });
      return;
    }

    let isCurrent = true;
    const timer = globalThis.window.setTimeout(() => {
      globalThis.window.electron.hydraApi
        .post<SaveInfo | null>("/local/saves/info", {
          data: { shop, objectId },
        })
        .then((info) => {
          if (!info) return;
          cache.set(id, { info, at: Date.now() });
          if (isCurrent) setStatus({ id, info });
        })
        .catch(() => {});
    }, REST_MS);

    return () => {
      isCurrent = false;
      globalThis.window.clearTimeout(timer);
    };
  }, [id, objectId, shop]);

  return status && status.id === id ? toText(status.info) : null;
}
