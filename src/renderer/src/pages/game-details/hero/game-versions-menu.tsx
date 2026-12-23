import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useNavigate } from "react-router-dom";
import {
  CheckIcon,
  DownloadIcon,
  PencilIcon,
  PlusIcon,
  ShieldCheckIcon,
  AlertIcon,
  TrashIcon,
  XIcon,
} from "@renderer/components/icons";
import type { GameShop } from "@types";

import "./game-versions-menu.scss";
import { l, lmsg } from "@shared/l";
import { versionName } from "@renderer/version-name";

interface GameVersion {
  id: string;
  name: string;
  executablePath: string;
  primary?: boolean;
}

interface VersionDownloadInfo {
  id: string;
  name: string;
  sourceName: string | null;
  fileSize: string | null;
  status: "baixando" | "extraindo" | "instalar" | "erro" | "interrompido";
  progress: number;
  paused?: boolean;
  folder: string | null;
}

interface VersionsInfo {
  versions: GameVersion[];
  downloads?: VersionDownloadInfo[];
  activeId: string;
  liveId: string | null;
  savesIsolated: boolean;
  savesNote: string | null;
}

type Pending = { kind: "exe"; path: string; name: string; copySaves: boolean };

const folderName = (file: string) => {
  const parts = file.split(/[\\/]/).filter(Boolean);
  return parts.length >= 2 ? parts[parts.length - 2] : parts[0] ?? "";
};

/**
 * Menu de versões do jogo (seta ao lado do Jogar): escolher a versão que o Jogar inicia, adicionar
 * versões (executável ou instalação existente), renomear e remover. Tudo numa entrada só da
 * biblioteca; os saves de cada versão ficam separados (processo principal, game-versions).
 */
export function GameVersionsMenu({
  shop,
  objectId,
  anchor,
  onClose,
  onChanged,
  onDownloadVersion,
}: Readonly<{
  shop: GameShop;
  objectId: string;
  /** Botão Jogar + seta: o menu abre logo abaixo dele (fora da barra, que corta o que transborda). */
  anchor: HTMLElement | null;
  onClose: () => void;
  onChanged: () => void;
  /** Abre as opções de download (fontes JSON) no modo "nova versão". */
  onDownloadVersion: () => void;
}>) {
  const navigate = useNavigate();
  const ref = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const place = () => {
      if (!anchor) return;
      const rect = anchor.getBoundingClientRect();
      const width = 380;
      setPosition({
        left: Math.max(8, Math.min(rect.left, window.innerWidth - width - 8)),
        top: rect.bottom + 8,
      });
    };
    place();
    window.addEventListener("resize", place);
    // A página rola dentro do conteúdo: acompanha o botão.
    document.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      document.removeEventListener("scroll", place, true);
    };
  }, [anchor]);
  const [info, setInfo] = useState<VersionsInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);

  const call = useCallback(
    async (url: string, body: Record<string, unknown> = {}, changed = false) => {
      setBusy(true);
      setError(null);
      try {
        const result = await window.electron.hydraApi.post<VersionsInfo>(url, { data: { shop, objectId, ...body } });
        setInfo(result);
        if (changed) onChanged();
        return true;
      } catch (e) {
        setError((e instanceof Error ? e.message : String(e)).replace(/^Error invoking remote method[^:]*: (Error: )?/, ""));
        return false;
      } finally {
        setBusy(false);
      }
    },
    [shop, objectId, onChanged]
  );

  useEffect(() => {
    void call("/local/versions");
  }, [call]);

  // Fecha ao clicar fora e com Esc (Esc primeiro cancela a edição em andamento).
  useEffect(() => {
    const onPointer = (event: MouseEvent) => {
      const target = event.target as Node;
      // Clique na própria seta: quem alterna é o botão (evita fechar e reabrir).
      if (anchor?.contains(target)) return;
      if (!ref.current?.contains(target)) onClose();
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (renaming || pending || confirmRemove) {
        setRenaming(null);
        setPending(null);
        setConfirmRemove(null);
      } else onClose();
    };
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [onClose, renaming, pending, confirmRemove, anchor]);

  const pickExecutable = async () => {
    const { canceled, filePaths } = await window.electron.showOpenDialog({
      properties: ["openFile"],
      title: l("Executável da versão"),
      filters: [{ name: l("Jogo"), extensions: ["exe", "lnk", "bat"] }],
    });
    if (canceled || !filePaths?.[0]) return;
    setPending({ kind: "exe", path: filePaths[0], name: folderName(filePaths[0]), copySaves: true });
  };

  const confirmAdd = async () => {
    if (!pending) return;
    const ok = await call(
      "/local/versions/add",
      {
        name: pending.name,
        copySaves: pending.copySaves,
        executablePath: pending.path,
      },
      true
    );
    if (ok) setPending(null);
  };

  const versions = info?.versions ?? [];
  const downloads = info?.downloads ?? [];

  // Enquanto uma versão baixa, o menu aberto acompanha o progresso (e vê quando ela fica pronta).
  const watching = downloads.some((item) => item.status === "baixando" || item.status === "extraindo");
  const changedRef = useRef(onChanged);
  changedRef.current = onChanged;
  const countRef = useRef(versions.length);
  countRef.current = versions.length;
  useEffect(() => {
    if (!watching) return;
    const timer = window.setInterval(() => {
      void window.electron.hydraApi
        .post<VersionsInfo>("/local/versions", { data: { shop, objectId } })
        .then((result) => {
          setInfo(result);
          if (result.versions.length !== countRef.current) changedRef.current();
        })
        .catch(() => undefined);
    }, 2500);
    return () => window.clearInterval(timer);
  }, [watching, shop, objectId]);

  const pickInstalledExecutable = async (download: VersionDownloadInfo) => {
    const { canceled, filePaths } = await window.electron.showOpenDialog({
      properties: ["openFile"],
      title: l("Executável da versão instalada"),
      defaultPath: download.folder ?? undefined,
      filters: [{ name: l("Jogo"), extensions: ["exe", "lnk", "bat"] }],
    });
    if (canceled || !filePaths?.[0]) return;
    await call("/local/versions/download/finish", { id: download.id, executablePath: filePaths[0] }, true);
  };

  const openInstaller = async (item: VersionDownloadInfo) => {
    setError(null);
    try {
      await window.electron.hydraApi.post("/local/versions/download/install", {
        data: { shop, objectId, id: item.id },
      });
    } catch (e) {
      setError((e instanceof Error ? e.message : String(e)).replace(/^Error invoking remote method[^:]*: (Error: )?/, ""));
    }
  };

  const describe = (item: VersionDownloadInfo) => {
    const percent = Math.floor(Math.max(0, Math.min(1, item.progress)) * 100);
    switch (item.status) {
      case "baixando":
        return item.paused ? l("Pausado em {{percent}}%", { percent }) : l("Baixando · {{percent}}%", { percent });
      case "extraindo":
        return l("Extraindo arquivos…");
      case "instalar":
        return l("Baixada — falta instalar");
      case "erro":
        return l("O download falhou — veja em Downloads");
      default:
        return l("Download interrompido");
    }
  };

  return createPortal(
    <div
      className="game-versions"
      ref={ref}
      role="dialog"
      aria-label={l("Versões do jogo")}
      style={position ? { left: position.left, top: position.top } : { visibility: "hidden" }}
    >
      <header className="game-versions__head">
        <strong>{l("Versões do jogo")}</strong>
        <span>{l("O botão Jogar inicia a versão marcada")}</span>
      </header>

      {!info && !error && <p className="game-versions__empty">{l("Carregando…")}</p>}

      {versions.length > 0 && (
        <ul className="game-versions__list">
          {versions.map((version) => {
            const active = version.id === info?.activeId;
            const editing = renaming?.id === version.id;
            return (
              <li key={version.id} className={`game-versions__item${active ? " game-versions__item--active" : ""}`}>
                {editing ? (
                  <form
                    className="game-versions__rename"
                    onSubmit={(event) => {
                      event.preventDefault();
                      void call("/local/versions/rename", { id: version.id, name: renaming!.name }).then(
                        (ok) => ok && setRenaming(null)
                      );
                    }}
                  >
                    <input
                      autoFocus
                      value={renaming!.name}
                      maxLength={60}
                      onChange={(event) => setRenaming({ id: version.id, name: event.target.value })}
                      aria-label={l("Nome da versão")}
                    />
                    <button type="submit" className="game-versions__icon" title={l("Salvar nome")} disabled={busy}>
                      <CheckIcon size={14} />
                    </button>
                    <button type="button" className="game-versions__icon" title={l("Cancelar")} onClick={() => setRenaming(null)}>
                      <XIcon size={14} />
                    </button>
                  </form>
                ) : (
                  <>
                    <button
                      type="button"
                      className="game-versions__select"
                      disabled={busy || active}
                      onClick={() => void call("/local/versions/select", { id: version.id }, true)}
                      title={active ? l("Versão que o Jogar inicia") : l("Usar esta versão no Jogar")}
                    >
                      <span className="game-versions__radio" aria-hidden="true">
                        {active && <span />}
                      </span>
                      <span className="game-versions__text">
                        <span className="game-versions__name">
                          {versionName(version.name)}
                          {version.primary && <em>{l("principal")}</em>}
                        </span>
                        <span className="game-versions__path" title={version.executablePath}>
                          {version.executablePath}
                        </span>
                      </span>
                    </button>

                    {confirmRemove === version.id ? (
                      <span className="game-versions__confirm">
                        {l("Remover?")}
                        <button
                          type="button"
                          className="game-versions__danger"
                          disabled={busy}
                          onClick={() =>
                            void call("/local/versions/remove", { id: version.id }, true).then(() => setConfirmRemove(null))
                          }
                        >
                          {l("Sim")}
                        </button>
                        <button type="button" onClick={() => setConfirmRemove(null)}>
                          {l("Não")}
                        </button>
                      </span>
                    ) : (
                      <span className="game-versions__actions">
                        <button
                          type="button"
                          className="game-versions__icon"
                          title={l("Renomear")}
                          onClick={() => setRenaming({ id: version.id, name: versionName(version.name) })}
                        >
                          <PencilIcon size={14} />
                        </button>
                        {versions.length > 1 && (
                          <button
                            type="button"
                            className="game-versions__icon"
                            title={l("Remover da lista (os arquivos do jogo e os saves ficam guardados)")}
                            onClick={() => setConfirmRemove(version.id)}
                          >
                            <TrashIcon size={14} />
                          </button>
                        )}
                      </span>
                    )}
                  </>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {downloads.length > 0 && (
        <ul className="game-versions__downloads" aria-label={l("Versões baixando")}>
          {downloads.map((item) => (
            <li key={item.id} className={`game-versions__download game-versions__download--${item.status}`}>
              <span className="game-versions__download-icon" aria-hidden="true">
                <DownloadIcon size={14} />
              </span>
              <span className="game-versions__text">
                <span className="game-versions__name">{versionName(item.name)}</span>
                <span className="game-versions__download-status">{describe(item)}</span>
                {(item.status === "baixando" || item.status === "extraindo") && (
                  <span className="game-versions__bar" aria-hidden="true">
                    <span style={{ width: `${Math.max(3, Math.round(item.progress * 100))}%` }} />
                  </span>
                )}
                {item.status === "instalar" && (
                  <span className="game-versions__download-actions">
                    <button
                      type="button"
                      className="game-versions__mini game-versions__mini--accent"
                      disabled={busy}
                      onClick={() => void openInstaller(item)}
                    >
                      {l("Instalar")}
                    </button>
                    <button
                      type="button"
                      className="game-versions__mini"
                      disabled={busy}
                      onClick={() => void pickInstalledExecutable(item)}
                    >
                      {l("Já instalei — escolher executável")}
                    </button>
                  </span>
                )}
                {(item.status === "baixando" || item.status === "erro") && (
                  <span className="game-versions__download-actions">
                    <button
                      type="button"
                      className="game-versions__mini"
                      onClick={() => {
                        onClose();
                        navigate("/downloads");
                      }}
                    >
                      {l("Ver em Downloads")}
                    </button>
                  </span>
                )}
              </span>
              <button
                type="button"
                className="game-versions__icon"
                title={l("Tirar da lista (o download e os arquivos continuam onde estão)")}
                disabled={busy}
                onClick={() => void call("/local/versions/download/discard", { id: item.id })}
              >
                <XIcon size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}

      {pending ? (
        <div className="game-versions__add">
          <span className="game-versions__label">
            {l("Nova versão")}
          </span>
          <span className="game-versions__path" title={pending.path}>
            {pending.path}
          </span>
          <input
            autoFocus
            value={pending.name}
            maxLength={60}
            placeholder={l("Nome da versão (ex.: 1.1.5 — antiga)")}
            onChange={(event) => setPending({ ...pending, name: event.target.value })}
            aria-label={l("Nome da versão")}
          />
          {info?.savesIsolated && (
            <label className="game-versions__check">
              <input
                type="checkbox"
                checked={pending.copySaves}
                onChange={(event) => setPending({ ...pending, copySaves: event.target.checked })}
              />
              {l("Começar com uma cópia dos saves atuais")}
            </label>
          )}
          <div className="game-versions__row">
            <button type="button" className="game-versions__primary" disabled={busy} onClick={() => void confirmAdd()}>
              {busy ? l("Adicionando…") : l("Adicionar")}
            </button>
            <button type="button" className="game-versions__ghost" onClick={() => setPending(null)}>
              {l("Cancelar")}
            </button>
          </div>
        </div>
      ) : (
        <div className="game-versions__footer">
          <button type="button" className="game-versions__ghost" disabled={busy || !info} onClick={() => void pickExecutable()}>
            <PlusIcon size={14} />
            {l("Adicionar versão")}
          </button>
          <button
            type="button"
            className="game-versions__ghost game-versions__ghost--accent"
            disabled={!info}
            onClick={() => {
              onClose();
              onDownloadVersion();
            }}
          >
            <DownloadIcon size={14} />
            {l("Baixar nova versão")}
          </button>
        </div>
      )}

      {info && (
        <p className={`game-versions__note${info.savesIsolated ? "" : " game-versions__note--warn"}`}>
          {info.savesIsolated ? <ShieldCheckIcon size={12} /> : <AlertIcon size={12} />}
          {info.savesIsolated
            ? l("Cada versão guarda os próprios saves. A troca é feita ao abrir o jogo.")
            : lmsg(info.savesNote ?? "")}
        </p>
      )}

      {error && <p className="game-versions__error">{error}</p>}
    </div>,
    document.body
  );
}
