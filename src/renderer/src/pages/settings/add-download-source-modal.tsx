import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, Modal } from "@renderer/components";
import { logger } from "@renderer/logger";

import { FileIcon, SyncIcon } from "@renderer/components/icons";
import "./add-download-source-modal.scss";
import { l, ln } from "@shared/l";

interface AddDownloadSourceModalProps {
  visible: boolean;
  onClose: () => void;
  onAddDownloadSource: () => void;
}

/*
 * Medusa: fontes entram só por arquivo .json (formato da Hydra Library). O arquivo é lido,
 * validado e casado com os jogos aqui no PC; "Sincronizar" relê o arquivo quando ele muda.
 * Fontes antigas adicionadas por URL continuam funcionando.
 */
export function AddDownloadSourceModal({
  visible,
  onClose,
  onAddDownloadSource,
}: Readonly<AddDownloadSourceModalProps>) {
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const depth = useRef(0);

  const { t } = useTranslation("settings");

  useEffect(() => {
    setError(null);
    setNotice(null);
    setIsLoading(false);
    setDragging(false);
    depth.current = 0;
  }, [visible]);

  const describeError = (cause: unknown) => {
    const message = cause instanceof Error ? cause.message : String(cause);
    if (message.includes("already exists")) return l("essa fonte já foi importada.");
    return /Error: (.+)$/.exec(message)?.[1] ?? message;
  };

  const addFiles = async (files: string[]) => {
    const json = files.filter((file) => file.toLowerCase().endsWith(".json"));
    if (!json.length) {
      setError(l("Escolha arquivos .json de fonte."));
      return;
    }
    setIsLoading(true);
    setError(null);
    setNotice(null);
    const failures: string[] = [];
    let added = 0;
    for (const file of json) {
      try {
        await window.electron.addDownloadSource(file);
        added++;
      } catch (cause) {
        logger.error("Failed to add download source:", file, cause);
        failures.push(`${file.split(/[\\/]/).pop()}: ${describeError(cause)}`);
      }
    }
    setIsLoading(false);
    if (added) onAddDownloadSource();
    if (!failures.length) {
      onClose();
      return;
    }
    if (added) setNotice(ln(added, "{{count}} fonte importada.", "{{count}} fontes importadas."));
    setError(failures.join("\n"));
  };

  const chooseFiles = async () => {
    const { filePaths, canceled } = await window.electron.showOpenDialog({
      properties: ["openFile", "multiSelections"],
      filters: [{ name: l("Fonte (.json)"), extensions: ["json"] }],
    });
    if (canceled || !filePaths.length) return;
    await addFiles(filePaths);
  };

  const onDrop = (event: React.DragEvent) => {
    event.preventDefault();
    depth.current = 0;
    setDragging(false);
    if (isLoading) return;
    const paths = Array.from(event.dataTransfer.files)
      .map((file) => window.electron.getPathForFile(file))
      .filter(Boolean);
    void addFiles(paths);
  };

  const handleClose = () => {
    if (isLoading) return;
    onClose();
  };

  return (
    <Modal
      visible={visible}
      title={t("add_download_source")}
      description={l("Importe o arquivo .json da fonte (formato da Hydra Library).")}
      onClose={handleClose}
      clickOutsideToClose={!isLoading}
    >
      <div className="add-download-source-modal__container">
        <button
          type="button"
          className={`add-download-source-modal__dropzone ${dragging ? "add-download-source-modal__dropzone--active" : ""}`}
          onClick={() => void chooseFiles()}
          onDragEnter={(event) => {
            event.preventDefault();
            depth.current++;
            setDragging(true);
          }}
          onDragOver={(event) => event.preventDefault()}
          onDragLeave={() => {
            depth.current = Math.max(0, depth.current - 1);
            if (!depth.current) setDragging(false);
          }}
          onDrop={onDrop}
          disabled={isLoading}
        >
          {isLoading ? (
            <SyncIcon size={28} className="add-download-source-modal__spinner" />
          ) : (
            <FileIcon size={28} />
          )}
          <strong>{isLoading ? t("adding") : l("Arraste arquivos .json para cá")}</strong>
          <span>{l("ou clique para escolher — dá para importar várias fontes de uma vez")}</span>
        </button>

        {notice && <p className="add-download-source-modal__notice">{notice}</p>}
        {error && (
          <p className="add-download-source-modal__error" role="alert">
            {error}
          </p>
        )}

        <div className="add-download-source-modal__actions">
          <Button type="button" theme="outline" onClick={handleClose} disabled={isLoading}>
            {t("cancel")}
          </Button>
          <Button type="button" onClick={() => void chooseFiles()} disabled={isLoading}>
            {l("Escolher arquivos .json")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
