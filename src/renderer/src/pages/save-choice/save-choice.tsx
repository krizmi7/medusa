import { useEffect, useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { CloudIcon, DeviceDesktopIcon, FileIcon, ClockIcon, TrophyIcon } from "@renderer/components/icons";
import "./save-choice.scss";

interface SaveOption {
  id: string;
  files: number;
  bytes: number;
  date: string | null;
  progress: { score: number; label: string } | null;
}

interface SaveChoiceRequest {
  title: string;
  coverUrl: string | null;
  heroUrl: string | null;
  options: SaveOption[];
  newest: string | null;
  mostProgress: string | null;
}

const formatBytes = (bytes: number) => {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1).replace(".", ",")} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1).replace(".", ",")} MB`;
};

const formatDate = (iso: string | null) => {
  if (!iso) return "Data desconhecida";
  const date = new Date(iso);
  const today = new Date();
  const time = date.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
  if (date.toDateString() === today.toDateString()) return `Hoje, ${time}`;
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (date.toDateString() === yesterday.toDateString()) return `Ontem, ${time}`;
  return `${date.toLocaleDateString("pt-BR", { day: "2-digit", month: "short", year: "numeric" }).replace(/ de /g, " ")}, ${time}`;
};

/**
 * Medusa — "Qual save vale?": aparece quando o save deste PC e o do Google Drive mudaram de formas
 * diferentes. Um cartão por versão, com data, arquivos, tamanho e progresso (quando o Medusa sabe ler
 * o save), destacando a mais recente e a com mais progresso. A versão não escolhida não é apagada.
 */
export default function SaveChoice() {
  const [params] = useSearchParams();
  const token = params.get("token") ?? "";
  const [request, setRequest] = useState<SaveChoiceRequest | null>(null);
  const [missing, setMissing] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    window.electron.hydraApi
      .post<SaveChoiceRequest | null>("/local/saves/choice", { data: { token } })
      .then((result) => (result ? setRequest(result) : setMissing(true)))
      .catch(() => setMissing(true));
  }, [token]);

  const answer = (choice?: string) => {
    setBusy(true);
    void window.electron.hydraApi
      .post("/local/saves/choice/answer", { data: { token, choice } })
      .finally(() => window.close());
  };

  const recommended = useMemo(() => request?.mostProgress ?? request?.newest ?? null, [request]);

  if (missing) {
    return (
      <div className="save-choice save-choice--empty">
        <p>Esta escolha já foi respondida.</p>
        <button type="button" className="save-choice__later" onClick={() => window.close()}>
          Fechar
        </button>
      </div>
    );
  }
  if (!request) return <div className="save-choice save-choice--empty" />;

  const remoteCount = request.options.filter((option) => option.id !== "local").length;

  return (
    <div className="save-choice">
      {request.heroUrl && <img className="save-choice__hero" src={request.heroUrl} alt="" aria-hidden="true" />}
      <div className="save-choice__shade" />

      <header className="save-choice__header">
        {request.coverUrl && <img className="save-choice__cover" src={request.coverUrl} alt="" />}
        <div>
          <span className="save-choice__eyebrow">Conflito de saves</span>
          <h1>{request.title}</h1>
          <p>
            O save deste PC e o do Google Drive mudaram de formas diferentes. Escolha qual deve valer — o outro
            continua guardado e pode ser recuperado depois.
          </p>
        </div>
      </header>

      <div className="save-choice__options" style={{ gridTemplateColumns: `repeat(${Math.min(3, request.options.length)}, 1fr)` }}>
        {request.options.map((option, index) => {
          const isLocal = option.id === "local";
          const name = isLocal ? "Este PC" : remoteCount > 1 ? `Google Drive (${index})` : "Google Drive";
          const isNewest = request.newest === option.id;
          const hasMostProgress = request.mostProgress === option.id;
          return (
            <section
              key={option.id}
              className={`save-choice__card${recommended === option.id ? " save-choice__card--recommended" : ""}`}
            >
              <div className="save-choice__card-head">
                <span className="save-choice__card-icon">{isLocal ? <DeviceDesktopIcon size={20} /> : <CloudIcon size={20} />}</span>
                <strong>{name}</strong>
              </div>

              <div className="save-choice__badges">
                {hasMostProgress && <span className="save-choice__badge save-choice__badge--progress">Mais progresso</span>}
                {isNewest && <span className="save-choice__badge">Mais recente</span>}
              </div>

              <ul className="save-choice__facts">
                <li>
                  <ClockIcon size={14} />
                  {formatDate(option.date)}
                </li>
                <li>
                  <FileIcon size={14} />
                  {option.files} arquivo{option.files === 1 ? "" : "s"} · {formatBytes(option.bytes)}
                </li>
                <li className={option.progress ? "" : "save-choice__fact--muted"}>
                  <TrophyIcon size={14} />
                  {option.progress ? option.progress.label : "Progresso não informado pelo jogo"}
                </li>
              </ul>

              <button
                type="button"
                className="save-choice__use"
                disabled={busy}
                onClick={() => answer(option.id)}
              >
                {isLocal ? "Manter o save deste PC" : "Usar o save do Drive"}
              </button>
            </section>
          );
        })}
      </div>

      <footer className="save-choice__footer">
        <span>
          {request.mostProgress
            ? "“Mais progresso” vem do que o próprio save registra (tempo de jogo, conquistas)."
            : "Este jogo não informa o progresso no save: compare pela data."}
        </span>
        <button type="button" className="save-choice__later" disabled={busy} onClick={() => answer(undefined)}>
          Decidir depois
        </button>
      </footer>
    </div>
  );
}
