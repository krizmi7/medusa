import { useCallback, useEffect, useRef, useState } from "react";
import { Button, CheckboxField, TextField } from "@renderer/components";
import { useDriveSituation } from "@renderer/hooks";
import { AlertIcon, CheckCircleIcon, FileIcon, KeyIcon, PersonIcon } from "@renderer/components/icons";
import "./settings-profile.scss";
import { l, lmsg, msg } from "@shared/l";
import { lx } from "@renderer/lx";

type DriveKey = { clientId: string; clientSecret: string };
type KeyInfo = { configured: boolean; sharedClient: boolean; clientId: string | null };

const MAX_KEY_FILE = 256 * 1024;

/** Lê a chave do arquivo .json do Google (client_secret_….json) ou do salvo pelo Assistente do Google Drive. */
function keyFromJson(text: string): DriveKey {
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    throw Error(l("O arquivo não é um JSON válido. Escolha o client_secret_….json baixado do Google Cloud."));
  }
  const root = (data && typeof data === "object" ? data : {}) as Record<string, unknown>;
  if (root.web) {
    throw Error(l("Esta chave é do tipo “Aplicativo da Web”. No Google Cloud, crie uma do tipo “App para computador”."));
  }
  const fields = (root.installed ?? (root.client_id ? root : null)) as Record<string, unknown> | null;
  if (fields && typeof fields.client_id === "string" && typeof fields.client_secret === "string") {
    return { clientId: fields.client_id.trim(), clientSecret: fields.client_secret.trim() };
  }
  throw Error(l("Este arquivo não tem uma chave do Google (client_id e client_secret)."));
}

/** Campos digitados: aceita o JSON inteiro colado e ignora sobras como aspas, vírgulas e "redirect_uris". */
function keyFromFields(clientId: string, clientSecret: string): DriveKey {
  const pasted = [clientId, clientSecret].find((text) => text.trim().startsWith("{"));
  if (pasted) return keyFromJson(pasted);
  const id = /\d{6,}-[a-z0-9]+\.apps\.googleusercontent\.com/.exec(clientId)?.[0] ?? clientId.trim();
  const secret = /GOCSPX-[A-Za-z0-9_-]+/.exec(clientSecret)?.[0] ?? clientSecret.trim();
  return { clientId: id, clientSecret: secret };
}

/** "Error invoking remote method 'hydraApiCall': Error: X" → "X". */
const errorText = (error: unknown) =>
  (error instanceof Error ? error.message : String(error))
    .replace(/^Error invoking remote method '[^']*':\s*/, "")
    .replace(/^(\w*Error:\s*)+/, "");

/** Aba "Salvar no Drive": chave do Google e conexão com o Google Drive. */
export function SettingsDrive() {
  const [prefs, setPrefs] = useState({ drive: false, catalogue: false });
  const [key, setKey] = useState<KeyInfo>({ configured: false, sharedClient: false, clientId: null });
  // Com a chave compartilhada do Rclone, criar a própria é o próximo passo, e não "conferir".
  const ownKey = key.configured && !key.sharedClient;
  const drive = useDriveSituation();
  const [email, setEmail] = useState<string | null>(null);
  const [loadingEmail, setLoadingEmail] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const [dragging, setDragging] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);

  const loadAccount = useCallback(async () => {
    setLoadingEmail(true);
    try {
      setEmail((await window.electron.hydraApi.get<{ email: string | null }>("/local/drive/account")).email);
    } catch {
      setEmail(null);
    } finally {
      setLoadingEmail(false);
    }
  }, []);

  const refresh = useCallback(async () => {
    const [current, status] = await Promise.all([
      window.electron.hydraApi.get<typeof prefs>("/local/preferences"),
      window.electron.hydraApi.get<KeyInfo>("/local/drive/status").catch(() => null),
    ]);
    setPrefs(current);
    if (status) setKey(status);
    if (current.drive) void loadAccount();
    else setEmail(null);
  }, [loadAccount]);

  useEffect(() => {
    void refresh().catch((error) => setMessage({ text: errorText(error), error: true }));
  }, [refresh]);

  const perform = async (action: () => Promise<unknown>, done: string, waiting = l("Aguarde…")) => {
    setBusy(true);
    setMessage({ text: waiting });
    try {
      await action();
      await refresh();
      setMessage({ text: done });
      return true;
    } catch (error) {
      setMessage({ text: lmsg(errorText(error)), error: true });
      return false;
    } finally {
      setBusy(false);
    }
  };

  const connect = async (driveKey: DriveKey) => {
    const ok = await perform(
      () => window.electron.hydraApi.post("/local/drive/credentials", { data: driveKey }),
      l("Pronto! O Google Drive está conectado com a sua chave. O arquivo .json pode ser apagado deste PC (guarde uma cópia se for usar o Medusa em outro PC)."),
      l("Conectando… entre na sua conta Google no navegador que abriu e clique em “Permitir”.")
    );
    if (ok) {
      setClientId("");
      setClientSecret("");
    }
  };

  const connectWithFile = async (file: File | undefined) => {
    if (!file || busy) return;
    try {
      if (file.size > MAX_KEY_FILE) throw Error(l("Este arquivo é grande demais para ser uma chave do Google."));
      await connect(keyFromJson(await file.text()));
    } catch (error) {
      setMessage({ text: errorText(error), error: true });
    }
  };

  return (
    <div className="settings-context-panel">
      <section className="settings-context-panel__group libre-profile__card">
        <h3>Google Drive</h3>
        <p className="libre-profile__muted">
          {l("Guarda no seu Google Drive os saves dos jogos, o perfil e a biblioteca. Tudo fica primeiro neste PC: sem internet, o Medusa continua funcionando e envia depois.")}
        </p>
        <CheckboxField
          label={l("Salvar no meu Google Drive")}
          checked={prefs.drive}
          disabled={busy || (!key.configured && !prefs.drive)}
          onChange={(e) => {
            const enabled = e.target.checked;
            void perform(
              () => window.electron.hydraApi.post("/local/drive", { data: { enabled } }),
              enabled ? l("Google Drive ligado.") : l("Google Drive desligado. Nada foi apagado do Drive."),
              enabled ? l("Ligando… se o navegador abrir, autorize o acesso.") : l("Aguarde…")
            );
          }}
        />
        {prefs.drive && drive?.online && drive.status === "erro" ? (
          <p className="libre-profile__error" role="alert">
            <AlertIcon /> {lmsg(drive.message ?? "")}
          </p>
        ) : prefs.drive && drive?.status !== "ok" ? (
          <p className="libre-profile__muted">
            {drive?.online === false
              ? l("Sem internet: a Medusa envia tudo quando a conexão voltar.")
              : l("Conferindo a conexão…")}
          </p>
        ) : prefs.drive ? (
          <p className="libre-profile__ok">
            <CheckCircleIcon /> {l("Conectado")}
            {loadingEmail ? (
              l(" · buscando a conta…")
            ) : email ? (
              <>
                {" "}
                · <PersonIcon /> <strong>{email}</strong>
              </>
            ) : null}
          </p>
        ) : (
          !key.configured && <p className="libre-profile__muted">{l("Para ligar, primeiro conecte com a sua chave do Google abaixo.")}</p>
        )}
        {key.sharedClient && (
          <p className="libre-profile__error">
            <AlertIcon /> {l("Esta conexão usa a credencial compartilhada do Rclone, que é lenta e está sendo desativada pelo Google. Conecte com a sua própria chave abaixo.")}
          </p>
        )}
        {prefs.drive && (
          <div className="libre-profile__actions">
            <Button
              theme="outline"
              disabled={busy}
              onClick={() => {
                setBusy(true);
                setMessage({ text: l("Testando…") });
                void window.electron.hydraApi
                  .post<{ ok: boolean; message: string }>("/local/drive/test", { data: {} })
                  .then((result) => setMessage({ text: lmsg(result.message), error: !result.ok }))
                  .catch((error) => setMessage({ text: errorText(error), error: true }))
                  .finally(() => setBusy(false));
              }}
            >
              {l("Testar conexão")}
            </Button>
          </div>
        )}
      </section>

      <section className="settings-context-panel__group libre-profile__card">
        <h3>
          <KeyIcon /> {l("Chave do Google")}
        </h3>
        {key.clientId && (
          <p className="libre-profile__muted">
            {l("Chave em uso:")} <strong>{key.clientId}</strong>
          </p>
        )}
        <div className="libre-profile__actions">
          <Button
            theme={ownKey ? "outline" : "primary"}
            disabled={busy}
            onClick={() =>
              void window.electron.hydraApi
                .post("/local/drive/assistente", { data: {} })
                .catch((error) => setMessage({ text: errorText(error), error: true }))
            }
          >
            {ownKey ? l("Conferir no Assistente do Google Drive") : l("Criar a minha chave com o assistente")}
          </Button>
        </div>
        {!ownKey && (
          <p className="libre-profile__muted">
            {l("O assistente mostra cada passo no Google, conecta a conta e liga esta opção sozinho. Ele fecha a Medusa na hora de conectar e a abre de novo no final.")}
          </p>
        )}
        <p className="libre-profile__muted">
          {lx(
            ownKey
              ? msg("Para trocar a chave, escolha o arquivo .json da sua chave: o {{arquivo}} baixado do Google Cloud ou o salvo pelo Assistente do Google Drive. O navegador abre para você autorizar o acesso.")
              : msg("Já tem a chave? Escolha o arquivo .json da sua chave: o {{arquivo}} baixado do Google Cloud ou o salvo pelo Assistente do Google Drive. O navegador abre para você autorizar o acesso."),
            { arquivo: <strong>client_secret_….json</strong> }
          )}
        </p>
        <div
          className={"libre-drive__drop" + (dragging ? " libre-drive__drop--active" : "")}
          onDragOver={(e) => {
            e.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragging(false);
            void connectWithFile(e.dataTransfer.files[0]);
          }}
        >
          <Button theme="outline" disabled={busy} onClick={() => fileInput.current?.click()}>
            <FileIcon /> {ownKey ? l("Trocar a chave (arquivo .json)") : l("Escolher o arquivo da chave (.json)")}
          </Button>
          <span>{l("ou arraste o arquivo para cá")}</span>
          <input
            ref={fileInput}
            type="file"
            accept=".json,application/json"
            hidden
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              void connectWithFile(file);
            }}
          />
        </div>
        <details>
          <summary>{l("Prefiro digitar o Client ID e o Client secret")}</summary>
          <TextField label="Client ID" value={clientId} onChange={(e) => setClientId(e.target.value)} />
          <TextField
            label="Client secret"
            type="password"
            value={clientSecret}
            onChange={(e) => setClientSecret(e.target.value)}
          />
          <Button
            theme="outline"
            disabled={busy || !clientId.trim() || !clientSecret.trim()}
            onClick={() => {
              try {
                void connect(keyFromFields(clientId, clientSecret));
              } catch (error) {
                setMessage({ text: errorText(error), error: true });
              }
            }}
          >
            {l("Conectar com esta chave")}
          </Button>
        </details>
        {message && (
          <p role="status" className={message.error ? "libre-profile__error" : "libre-profile__muted"}>
            {message.text}
          </p>
        )}
      </section>
    </div>
  );
}
