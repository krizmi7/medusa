import { useEffect, useState } from "react";
import { l, lmsg } from "@shared/l";
import { Button } from "@renderer/components";
import { CheckCircleIcon, FileIcon } from "@renderer/components/icons";
import "./settings-mod-dll.scss";

interface StoredDll {
  bits: 32 | 64;
  name: string;
  isStored: boolean;
}

const ask = (data: { add?: string; remove?: number } = {}) =>
  window.electron.hydraApi.post<StoredDll[]>("/local/mod-dll", { data });

/** Onde a pessoa guarda a DLL do Goldberg; a Medusa coloca no jogo quando ele precisa. */
export function SettingsModDll() {
  const [dlls, setDlls] = useState<StoredDll[]>([]);
  const [error, setError] = useState<string | null>(null);

  const run = (data?: Parameters<typeof ask>[0]) =>
    ask(data)
      .then((result) => {
        setDlls(result);
        setError(null);
      })
      .catch((reason) =>
        setError(
          lmsg(reason instanceof Error ? reason.message : String(reason))
        )
      );

  useEffect(() => {
    run();
  }, []);

  const choose = async () => {
    const { filePaths } = await window.electron.showOpenDialog({
      properties: ["openFile"],
      filters: [{ name: "steam_api", extensions: ["dll"] }],
    });
    if (filePaths?.[0]) await run({ add: filePaths[0] });
  };

  return (
    <div className="settings-context-panel__group settings-mod-dll">
      <h3>{l("Conquistas")}</h3>
      <div>
        <h4 className="settings-mod-dll__title">DLL mod</h4>
        <p className="settings-mod-dll__text">
          {l(
            "Guarde aqui a steam_api do Goldberg. A Medusa usa sozinha nos jogos que precisam dela para gravar conquistas, e deixa a original guardada na pasta do jogo."
          )}
        </p>
      </div>

      <ul className="settings-mod-dll__list">
        {dlls.map(({ bits, name, isStored }) => (
          <li
            key={bits}
            className={`settings-mod-dll__item${isStored ? " settings-mod-dll__item--stored" : ""}`}
          >
            {isStored ? <CheckCircleIcon size={18} /> : <FileIcon size={18} />}
            <span className="settings-mod-dll__name">
              <strong>{name}</strong>
              <small>
                {l("Jogos de {{bits}} bits", { bits })} ·{" "}
                {isStored ? l("Guardada") : l("Vazio")}
              </small>
            </span>
            {isStored && (
              <Button theme="outline" onClick={() => run({ remove: bits })}>
                {l("Remover")}
              </Button>
            )}
            <Button theme={isStored ? "outline" : "primary"} onClick={choose}>
              {isStored ? l("Trocar") : l("Colocar DLL")}
            </Button>
          </li>
        ))}
      </ul>

      {error && (
        <p role="alert" className="settings-mod-dll__error">
          {error}
        </p>
      )}
    </div>
  );
}
