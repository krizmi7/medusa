import { useEffect, useState } from "react";

export interface DriveSituation {
  enabled: boolean;
  online: boolean;
  /** "desconhecido": a Medusa ainda não falou com o Google desde que abriu. */
  status: "ok" | "erro" | "desconhecido";
  message: string | null;
  /** O último save deste jogo ainda não subiu. */
  isPending: boolean;
}

/** Situação do Google Drive, sempre a de agora. null = ainda não se sabe. */
export function useDriveSituation(shop?: string, objectId?: string | null) {
  const [situation, setSituation] = useState<DriveSituation | null>(null);

  useEffect(() => {
    let isCurrent = true;
    const load = () => {
      window.electron.hydraApi
        .post<DriveSituation>("/local/drive/state", {
          data: shop && objectId ? { shop, objectId } : {},
        })
        .then((state) => isCurrent && setSituation(state))
        .catch(() => isCurrent && setSituation(null));
    };
    load();
    const stops = [
      window.electron.onDriveState(load),
      window.electron.onConnectivityChange(load),
    ];
    return () => {
      isCurrent = false;
      stops.forEach((stop) => stop());
    };
  }, [shop, objectId]);

  return situation;
}
