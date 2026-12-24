import { Button, CheckboxField } from "@renderer/components";
import { useCallback, useContext, useEffect, useState } from "react";
import type { ChangeEvent, ReactNode } from "react";
import { cloudSyncContext, gameDetailsContext } from "@renderer/context";
import { useToast } from "@renderer/hooks";
import "./cloud-sync-panel.scss";
import {
  CheckCircleIcon,
  DownloadIcon,
  FileDirectoryIcon,
  FileIcon,
  HistoryIcon,
  LinkExternalIcon,
  SearchIcon,
  SyncIcon,
  UploadIcon,
  XCircleFillIcon,
} from "@renderer/components/icons";
import { useTranslation } from "react-i18next";
import { l, lmsg, ln, locale, msg } from "@shared/l";

interface CloudSyncPanelProps {
  automaticCloudSync: boolean;
  onToggleAutomaticCloudSync: (event: ChangeEvent<HTMLInputElement>) => void;
}

type SaveSource = "user" | "manifest" | "engine" | "session" | "emulator" | "search" | "none";

interface SaveInfo {
  driveEnabled: boolean;
  title: string | null;
  canonical: string | null;
  customFolder: string | null;
  source: SaveSource;
  reason: string;
  engine: string | null;
  note: string | null;
  folders: string[];
  patterns: string[];
  steamOriginal: boolean;
  hasExecutable: boolean;
  files: { path: string; bytes: number }[];
  totalBytes: number;
  storage: string | null;
  lastSyncId: string | null;
  recoveries: number;
  error: string | null;
}

interface SaveVersions {
  enabled: boolean;
  total: number;
  conflicts: number;
  versions: { id: string; date: string; latest: boolean; thisPc: boolean }[];
}

/** Sem o "Error invoking remote method…" que a ponte com os serviços põe na frente. */
const errorText = (error: unknown) =>
  lmsg(
    (error instanceof Error ? error.message : String(error)).replace(
      /^Error invoking remote method '[^']*':\s*(?:\w*Error:\s*)*/,
      ""
    )
  );

const formatBytes = (bytes: number) => {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
};

const formatDate = (iso: string) =>
  new Date(iso).toLocaleString(locale(), { dateStyle: "short", timeStyle: "short" });

/** Rótulo curto e distinto para uma pasta: as duas últimas partes do caminho (ex.: Roaming\Cuphead). */
const folderLabel = (folder: string) => folder.split(/[\\/]/).filter(Boolean).slice(-2).join("\\");

const splitPath = (full: string) => {
  const index = Math.max(full.lastIndexOf("\\"), full.lastIndexOf("/"));
  return { name: full.slice(index + 1), folder: full.slice(0, index) };
};

/** De onde a Medusa tirou o local dos saves (como na Steam: raiz + pasta + padrão de arquivo). */
const sourceLabel: Record<SaveSource, string> = {
  user: msg("Pasta escolhida por você"),
  manifest: msg("Reconhecido pelo manifesto do Ludusavi"),
  engine: msg("Encontrado pela Medusa"),
  session: msg("Aprendido na última partida"),
  emulator: msg("Pasta do Goldberg/GSE"),
  search: msg("Pasta com o nome do jogo"),
  none: msg("Saves ainda não encontrados"),
};

const driveMessages: Record<string, string> = {
  "sem-backup": msg("O Google Drive ainda não tem backup deste jogo."),
  "sem-save": msg("Nenhum save encontrado neste PC nem no Google Drive."),
  "sem-manifesto": msg("A Medusa ainda não achou os saves deste jogo. Jogue e salve uma vez: ao fechar, ela procura os arquivos."),
  desligado: msg("O Google Drive está desligado (Configurações › Geral)."),
  enviado: msg("Save enviado e conferido no Google Drive."),
  restaurado: msg("Save do Google Drive aplicado neste PC."),
  "restaurado-arquivos": msg("Arquivos do Google Drive aplicados (dados do Registro ficam no backup do Ludusavi)."),
  "em-dia": msg("Tudo certo: este PC e o Google Drive têm o mesmo save."),
  local: msg("Ainda não há cópia no Drive: ela será enviada quando o jogo fechar."),
  "local-novo": msg("O save deste PC é o mais novo: será enviado quando o jogo fechar."),
  mesclado: msg("Save do Drive combinado com as mudanças deste PC (arquivos diferentes, sem conflito)."),
  "remoto-novo": msg("O Drive tem uma versão mais nova: ela será combinada ao abrir o jogo."),
  conflito: msg("Há versões diferentes: escolha qual vale ao abrir o jogo."),
  adiado: msg("Escolha adiada. Nenhum save foi alterado."),
};

export function CloudSyncPanel({
  automaticCloudSync,
  onToggleAutomaticCloudSync,
}: Readonly<CloudSyncPanelProps>) {
  const { t } = useTranslation("game_details");

  const {
    backupPreview,
    uploadingBackup,
    uploadSaveGame,
    setShowCloudSyncFilesModal,
    getGameBackupPreview,
    showCloudSyncFilesModal,
  } = useContext(cloudSyncContext);

  const { lastDownloadedOption, game, objectId, shop } =
    useContext(gameDetailsContext);
  const { showSuccessToast, showErrorToast } = useToast();

  const [info, setInfo] = useState<SaveInfo | null>(null);
  const [loadingInfo, setLoadingInfo] = useState(false);
  const [versions, setVersions] = useState<SaveVersions | null>(null);
  const [versionsError, setVersionsError] = useState("");
  const [loadingVersions, setLoadingVersions] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [syncResult, setSyncResult] = useState("");
  // Importar uma versão do Drive: o primeiro clique pede confirmação no próprio botão.
  const [confirmVersion, setConfirmVersion] = useState<string | null>(null);

  const loadInfo = useCallback(async () => {
    if (!shop || !objectId) return;
    setLoadingInfo(true);
    try {
      setInfo(await window.electron.hydraApi.post<SaveInfo>("/local/saves/info", { data: { shop, objectId } }));
    } catch (error) {
      setInfo(null);
      setSyncResult(errorText(error));
    } finally {
      setLoadingInfo(false);
    }
  }, [shop, objectId]);

  const loadVersions = useCallback(async () => {
    if (!shop || !objectId) return;
    setLoadingVersions(true);
    setVersionsError("");
    try {
      setVersions(await window.electron.hydraApi.post<SaveVersions>("/local/saves/versions", { data: { shop, objectId } }));
    } catch (error) {
      setVersionsError(errorText(error));
    } finally {
      setLoadingVersions(false);
    }
  }, [shop, objectId]);

  useEffect(() => {
    void loadVersions();
    /* A pré-visualização do Ludusavi continua sendo usada pela cópia local/exportação. */
    getGameBackupPreview();
  }, [loadVersions, getGameBackupPreview]);

  // Lê os arquivos ao abrir e de novo ao fechar "Escolher pasta dos saves".
  useEffect(() => {
    if (!showCloudSyncFilesModal) void loadInfo();
  }, [showCloudSyncFilesModal, loadInfo]);

  const handleDriveSync = async (restore = false, revision?: string) => {
    setSyncing(true);
    setConfirmVersion(null);
    setSyncResult(restore ? l("Importando do Google Drive…") : l("Sincronizando com o Google Drive…"));
    try {
      const status = await window.electron.hydraApi.post<string>(
        restore ? "/local/drive/restore" : "/local/drive/sync",
        { data: { shop, objectId, revision } }
      );
      setSyncResult(l(driveMessages[status] ?? "Sincronização interrompida."));
    } catch (error) {
      setSyncResult(errorText(error));
    } finally {
      setSyncing(false);
      void loadInfo();
      void loadVersions();
      getGameBackupPreview();
    }
  };

  const handleExportSave = async () => {
    if (!objectId || !shop) return;
    try {
      const result = await window.electron.exportGameSave(shop, objectId);
      if (!result.canceled && result.path) {
        showSuccessToast(t("save_exported"));
        window.electron.showItemInFolder(result.path);
      }
    } catch {
      showErrorToast(t("save_export_failed"));
    }
  };

  const handleImportSave = async () => {
    if (!objectId || !shop) return;
    try {
      const result = await window.electron.importGameSave(shop, objectId);
      if (!result.canceled && result.restored) {
        showSuccessToast(t("save_imported"));
        getGameBackupPreview();
        void loadInfo();
      }
    } catch {
      showErrorToast(t("save_import_failed"));
    }
  };

  // "Procurar de novo" (esquece o que foi deduzido) ou "Usar detecção automática" (desfaz a escolha).
  const [relocating, setRelocating] = useState(false);
  const relocate = async (mode: "search" | "auto") => {
    if (!shop || !objectId) return;
    setRelocating(true);
    try {
      setInfo(await window.electron.hydraApi.post<SaveInfo>("/local/saves/relocate", { data: { shop, objectId, mode } }));
      getGameBackupPreview();
    } catch (error) {
      setSyncResult(errorText(error));
    } finally {
      setRelocating(false);
    }
  };

  const openFolder = (folder: string | null) => {
    if (!folder || !shop || !objectId) return;
    void window.electron.openGameSaveFolder(shop, objectId, folder).then((opened) => {
      if (!opened) showErrorToast(l("A pasta não existe mais."));
    });
  };

  const files = info?.files ?? [];
  // Pastas com mais arquivos primeiro (onde fica o save de verdade).
  const folderCounts = new Map<string, number>();
  for (const file of files) {
    const folder = splitPath(file.path).folder;
    folderCounts.set(folder, (folderCounts.get(folder) ?? 0) + 1);
  }
  const folders = [...folderCounts.keys()].sort((a, b) => (folderCounts.get(b) ?? 0) - (folderCounts.get(a) ?? 0));
  const hasLocalSave = files.length > 0;
  const hasBackup = Boolean(backupPreview?.overall.totalGames);
  const latest = versions?.versions.find((version) => version.latest);
  const thisPcIsLatest = !!latest?.thisPc && versions?.conflicts === 1;

  let localBody: ReactNode;
  if ((loadingInfo || relocating) && !info) {
    localBody = <p className="cloud-sync-panel__muted">{l("Procurando os saves…")}</p>;
  } else if (!info || info.source === "none") {
    localBody = (
      <>
        {info?.reason && info.reason !== "Ainda não encontrado" && <p className="cloud-sync-panel__muted">{lmsg(info.reason)}</p>}
        <p className="cloud-sync-panel__warning">
          {info && !info.hasExecutable
            ? l("Escolha o executável do jogo (aba Geral): é por ele que a Medusa descobre onde o jogo salva.")
            : l("A Medusa ainda não achou os saves deste jogo. Jogue e salve uma vez pela Medusa: quando o jogo fechar, ela procura os arquivos que ele gravou. Se preferir, escolha a pasta.")}
        </p>
      </>
    );
  } else {
    localBody = (
      <>
        <p className="cloud-sync-panel__muted">
          <strong>{info.engine && info.source !== "user" ? `${l(sourceLabel[info.source])} · ${lmsg(info.engine)}` : l(sourceLabel[info.source])}</strong>
          {hasLocalSave && ` · ${ln(files.length, "{{count}} arquivo", "{{count}} arquivos")} · ${formatBytes(info.totalBytes)}`}
        </p>
        {info.note && <p className="cloud-sync-panel__warning">{lmsg(info.note)}</p>}
        {info.patterns.length > 0 && (
          <ul className="cloud-sync-panel__patterns" title={l("Onde a Medusa procura os saves deste jogo")}>
            {info.patterns.map((pattern) => (
              <li key={pattern}>
                <SearchIcon />
                <span>{pattern}</span>
              </li>
            ))}
          </ul>
        )}
        {info.error && <p className="cloud-sync-panel__warning">{l("Erro ao procurar: {{erro}}", { erro: lmsg(info.error) })}</p>}
        {hasLocalSave && (
          <ul className="cloud-sync-panel__files">
            {files.slice(0, 50).map((file) => {
              const { name, folder } = splitPath(file.path);
              return (
                <li key={file.path} className="cloud-sync-panel__file">
                  <FileIcon />
                  <div className="cloud-sync-panel__file-info">
                    <span className="cloud-sync-panel__file-name">{name}</span>
                    <span className="cloud-sync-panel__file-folder" title={folder}>{folder}</span>
                  </div>
                  <span className="cloud-sync-panel__file-size">{formatBytes(file.bytes)}</span>
                  <button
                    type="button"
                    className="cloud-sync-panel__icon-button"
                    title={l("Mostrar no Explorer")}
                    onClick={() => window.electron.showItemInFolder(file.path)}
                  >
                    <LinkExternalIcon />
                  </button>
                </li>
              );
            })}
            {files.length > 50 && (
              <li className="cloud-sync-panel__muted">{ln(files.length - 50, "…e mais {{count}} arquivo.", "…e mais {{count}} arquivos.")}</li>
            )}
          </ul>
        )}
        {!hasLocalSave && !info.error && (
          <p className="cloud-sync-panel__muted">{l("O jogo ainda não gravou nenhum save neste lugar.")}</p>
        )}
      </>
    );
  }

  let driveBody: ReactNode = null;
  if (info && !info.driveEnabled) {
    driveBody = (
      <p className="cloud-sync-panel__warning">
        {l("Desligado. Ative “Salvar no meu Google Drive” em Configurações › Geral para guardar e restaurar os saves automaticamente.")}
      </p>
    );
  } else if (loadingVersions && !versions) {
    driveBody = (
      <p className="cloud-sync-panel__backup-state-label cloud-sync-panel__muted">
        <SyncIcon className="cloud-sync-panel__sync-icon" />
        {l("Consultando o Google Drive (pode levar alguns segundos)…")}
      </p>
    );
  } else if (versionsError) {
    driveBody = <p className="cloud-sync-panel__warning">{versionsError}</p>;
  } else if (versions && versions.total === 0) {
    driveBody = <p className="cloud-sync-panel__muted">{l("Ainda não há nenhuma cópia deste jogo no Drive.")}</p>;
  } else if (versions && latest) {
    let summary = l("O Drive tem uma versão que este PC ainda não usou: ela será aplicada ao abrir o jogo.");
    if (thisPcIsLatest) summary = l("Este PC está em dia com o Google Drive.");
    else if (versions.conflicts > 1) summary = l("Há versões vindas de PCs diferentes: escolha qual vale ao abrir o jogo.");
    driveBody = (
      <>
        <p className={thisPcIsLatest ? "cloud-sync-panel__ok" : "cloud-sync-panel__muted"}>
          {thisPcIsLatest && <CheckCircleIcon />}
          {summary}
        </p>
        <ul className="cloud-sync-panel__versions">
          {versions.versions.map((version) => (
            <li key={version.id} className="cloud-sync-panel__version">
              <HistoryIcon />
              <span>{formatDate(version.date)}</span>
              {version.latest && <span className="cloud-sync-panel__badge">{l("mais recente")}</span>}
              {version.thisPc && (
                <span className="cloud-sync-panel__badge cloud-sync-panel__badge--pc">{l("usada neste PC")}</span>
              )}
              {!version.thisPc && (
                <button
                  type="button"
                  className="cloud-sync-panel__version-use"
                  disabled={syncing}
                  onClick={() =>
                    confirmVersion === version.id ? void handleDriveSync(true, version.id) : setConfirmVersion(version.id)
                  }
                >
                  {confirmVersion === version.id ? l("Confirmar: trocar o save deste PC") : l("Usar esta versão")}
                </button>
              )}
            </li>
          ))}
        </ul>
        <p className="cloud-sync-panel__muted">
          {ln(versions.total, "{{count}} versão guardada.", "{{count}} versões guardadas.")}{" "}
          {l("Versões antigas nunca são apagadas. Ao usar uma versão do Drive, o save atual deste PC vira uma cópia de recuperação.")}
        </p>
      </>
    );
  }

  return (
    <div className="cloud-sync-panel">
      <div className="cloud-sync-panel__section-header">
        <h2>Saves</h2>
        <p>{l("Onde ficam os saves deste jogo e a cópia deles no Google Drive.")}</p>
      </div>

      {info?.steamOriginal && (
        <section className="cloud-sync-panel__steam-original" role="note">
          <XCircleFillIcon size={20} />
          <div>
            <strong>{l("Jogo original da Steam (não desbloqueado)")}</strong>
            <p>
              {l("Este jogo usa a steam_api legítima, por isso o Goldberg não funciona nele: conquistas e Steam Cloud ficam com a sua conta Steam. O backup dos saves no Google Drive pela Medusa continua funcionando.")}
            </p>
          </div>
        </section>
      )}

      <section className="cloud-sync-panel__card">
        <div className="cloud-sync-panel__card-header">
          <h3>
            <FileDirectoryIcon /> {l("Arquivos de save neste PC")}
          </h3>
          <Button type="button" theme="outline" onClick={() => void loadInfo()} disabled={loadingInfo}>
            <SyncIcon className={loadingInfo ? "cloud-sync-panel__sync-icon" : undefined} />
            {l("Atualizar")}
          </Button>
        </div>
        {localBody}
        <div className="cloud-sync-panel__actions">
          {(folders.length ? folders : info?.folders ?? []).slice(0, 3).map((folder) => (
            <Button key={folder} type="button" theme="outline" onClick={() => openFolder(folder)} title={folder}>
              <FileDirectoryIcon />
              {l("Abrir {{nome}}", { nome: folderLabel(folder) || folder })}
            </Button>
          ))}
          <Button type="button" theme="outline" onClick={() => void relocate("search")} disabled={relocating || loadingInfo}>
            <SearchIcon className={relocating ? "cloud-sync-panel__sync-icon" : undefined} />
            {l("Procurar de novo")}
          </Button>
          <Button type="button" theme="outline" onClick={() => setShowCloudSyncFilesModal(true)} disabled={uploadingBackup}>
            <FileDirectoryIcon />
            {l("Escolher pasta dos saves")}
          </Button>
          {info?.customFolder && (
            <Button type="button" theme="outline" onClick={() => void relocate("auto")} disabled={relocating}>
              <SyncIcon />
              {l("Usar detecção automática")}
            </Button>
          )}
        </div>
      </section>

      <section className="cloud-sync-panel__card">
        <div className="cloud-sync-panel__card-header">
          <h3>
            <UploadIcon /> Google Drive
          </h3>
          {info?.driveEnabled && (
            <Button type="button" theme="outline" onClick={() => void loadVersions()} disabled={loadingVersions}>
              <SyncIcon className={loadingVersions ? "cloud-sync-panel__sync-icon" : undefined} />
              {l("Atualizar")}
            </Button>
          )}
        </div>
        {info?.driveEnabled !== false && (
          <p className="cloud-sync-panel__muted">
            {l("Automático: confere e baixa o save do Drive antes do jogo abrir, e envia quando o jogo fecha.")}
          </p>
        )}
        {driveBody}
        <div className="cloud-sync-panel__actions">
          <Button type="button" disabled={syncing || !game || !info?.driveEnabled} onClick={() => handleDriveSync()}>
            <SyncIcon className={syncing ? "cloud-sync-panel__sync-icon" : undefined} />
            {l("Sincronizar agora")}
          </Button>
          <Button
            type="button"
            theme="outline"
            disabled={syncing || uploadingBackup || !game || !info?.driveEnabled}
            onClick={() => handleDriveSync(true)}
          >
            <DownloadIcon />
            {l("Importar do Google Drive")}
          </Button>
          {!!info?.recoveries && (
            <Button type="button" theme="outline" onClick={() => openFolder(info.storage)}>
              <HistoryIcon />
              {l("Cópias de recuperação ({{count}})", { count: info.recoveries })}
            </Button>
          )}
        </div>
        {syncResult && <p role="status" className="cloud-sync-panel__status">{syncResult}</p>}
      </section>

      <section className="cloud-sync-panel__card">
        <div className="cloud-sync-panel__card-header">
          <h3>
            <HistoryIcon /> {l("Cópias manuais")}
          </h3>
        </div>
        <p className="cloud-sync-panel__muted">
          {l("Cópias guardadas só neste PC, ou num arquivo para levar para outro lugar.")}
        </p>
        <CheckboxField
          label={l("Fazer uma cópia local automática depois de jogar")}
          checked={automaticCloudSync}
          disabled={!game?.executablePath}
          onChange={onToggleAutomaticCloudSync}
        />
        <div className="cloud-sync-panel__actions">
          <Button
            type="button"
            theme="outline"
            onClick={() => uploadSaveGame(lastDownloadedOption?.title ?? null)}
            disabled={uploadingBackup || !hasBackup}
          >
            {uploadingBackup ? <SyncIcon className="cloud-sync-panel__sync-icon" /> : <UploadIcon />}
            {l("Criar cópia local agora")}
          </Button>
          <Button type="button" theme="outline" onClick={handleExportSave} disabled={uploadingBackup || !hasBackup}>
            <UploadIcon />
            {l("Exportar save (arquivo)")}
          </Button>
          <Button type="button" theme="outline" onClick={handleImportSave}>
            <DownloadIcon />
            {l("Importar save")}
          </Button>
        </div>
      </section>
    </div>
  );
}
