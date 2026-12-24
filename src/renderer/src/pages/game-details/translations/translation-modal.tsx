import { useContext, useEffect, useState } from "react";
import type {
  GameTranslations,
  TranslationJob,
  TranslationOption,
} from "@types";
import { Button, Modal } from "@renderer/components";
import {
  CheckCircleIcon,
  InfoIcon,
  LinkExternalIcon,
} from "@renderer/components/icons";
import { gameDetailsContext } from "@renderer/context";
import { useToast } from "@renderer/hooks";
import { l, lmsg, ln, locale } from "@shared/l";
import {
  isWorking,
  kindText,
  reasonText,
  signText,
  stageText,
  verdictText,
  versionText,
} from "./translation-texts";
import type { TranslationActions } from "./use-game-translations";
import { useTranslatableDownloads } from "./use-translatable-downloads";

interface ApplyChoice {
  id: string;
  file?: string;
  installer?: string;
  withoutBackup?: boolean;
  useInstaller?: boolean;
  force?: boolean;
}

const openPage = (url: string) => void window.electron.openExternal(url);

export function TranslationModal({
  visible,
  onClose,
  translations,
}: Readonly<{
  visible: boolean;
  onClose: () => void;
  translations: TranslationActions;
}>) {
  const { data, job, setJob, send, reload } = translations;
  const { showSuccessToast, showErrorToast } = useToast();
  const [busy, setBusy] = useState(false);

  const attempt = async (work: () => Promise<void>) => {
    setBusy(true);
    try {
      await work();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      showErrorToast(lmsg(message.replace(/^.*?Error: /, "")));
    } finally {
      setBusy(false);
    }
  };
  const [lastChoice, setLastChoice] = useState<ApplyChoice | null>(null);
  const apply = (choice: ApplyChoice) =>
    attempt(async () => {
      setLastChoice(choice);
      setJob(await send<TranslationJob>("/apply", { ...choice }));
    });
  const closeJob = () =>
    attempt(async () => {
      setJob(await send<TranslationJob | null>("/close"));
      await reload();
    });
  const verify = () =>
    attempt(async () => {
      setJob(await send<TranslationJob | null>("/verify"));
      await reload();
    });
  const undo = () =>
    attempt(async () => {
      const { kept } = await send<{ restored: number; kept: number }>(
        "/remove"
      );
      await reload();
      showSuccessToast(
        l("O jogo voltou ao original"),
        kept
          ? ln(
              kept,
              "{{count}} arquivo já tinha sido trocado por uma atualização do jogo e ficou como está",
              "{{count}} arquivos já tinham sido trocados por uma atualização do jogo e ficaram como estão"
            )
          : undefined
      );
    });

  if (!data) return null;
  const pending =
    job && job.stage !== "pronto" && job.stage !== "cancelado" ? job : null;

  return (
    <Modal
      visible={visible}
      title={l("Tradução para português")}
      onClose={onClose}
      clickOutsideToClose={!isWorking(job)}
    >
      <div className="translation-modal">
        {pending ? (
          <JobView
            job={pending}
            option={data.options.find((item) => item.id === pending.id)}
            busy={busy}
            retry={(extra) =>
              apply({
                ...(lastChoice ?? { id: pending.id }),
                id: pending.id,
                ...extra,
              })
            }
            verify={verify}
            close={closeJob}
            leave={onClose}
          />
        ) : (
          <>
            {data.applied && (
              <AppliedView
                applied={data.applied}
                busy={busy}
                apply={apply}
                undo={undo}
              />
            )}
            {data.already && <AlreadyView data={data} />}
            <OptionsView data={data} busy={busy} apply={apply} />
          </>
        )}
        <Credits donationUrl={data.donationUrl} />
      </div>
    </Modal>
  );
}

function Credits({ donationUrl }: Readonly<{ donationUrl: string }>) {
  return (
    <footer className="translation-modal__credits">
      {l(
        "Traduções gratuitas, feitas por fãs e publicadas no Central de Traduções. A Medusa baixa do endereço do próprio site."
      )}{" "}
      <button
        type="button"
        className="translation-link"
        onClick={() => openPage(donationUrl)}
      >
        {l("Apoiar o site")}
      </button>
    </footer>
  );
}

const appliedTitle = ({
  intact,
  mismatch,
}: NonNullable<GameTranslations["applied"]>) => {
  if (!intact) return l("A tradução saiu do jogo");
  return mismatch
    ? l("Esta tradução é de outra versão do jogo")
    : l("Este jogo está traduzido");
};

function AppliedView({
  applied,
  busy,
  apply,
  undo,
}: Readonly<{
  applied: NonNullable<GameTranslations["applied"]>;
  busy: boolean;
  apply: (choice: ApplyChoice) => void;
  undo: () => void;
}>) {
  const date = new Date(applied.appliedAt).toLocaleDateString(locale());
  return (
    <section
      className={`translation-box translation-box--${applied.mismatch ? "danger" : "good"}`}
    >
      {applied.mismatch ? (
        <InfoIcon size={18} />
      ) : (
        <CheckCircleIcon size={18} />
      )}
      <div>
        <strong>{appliedTitle(applied)}</strong>
        <p>
          {applied.intact
            ? [
                versionText(applied.version),
                l("aplicada em {{data}}", { data: date }),
              ]
                .filter(Boolean)
                .join(" · ")
            : l(
                "Uma atualização do jogo trouxe os arquivos originais de volta."
              )}
        </p>
        {applied.adapted && applied.intact && (
          <p>
            {l(
              "Adaptada para a sua versão do jogo: {{feitas}} de {{todas}} frases em português. As outras ficaram como estavam.",
              {
                feitas: applied.adapted.done.toLocaleString(locale()),
                todas: applied.adapted.total.toLocaleString(locale()),
              }
            )}
          </p>
        )}
        {applied.mismatch && (
          <p>
            {l(
              "Os arquivos dela são de outra versão do jogo, que pode dar erro ao abrir. O melhor é voltar ao original."
            )}
          </p>
        )}
        {!applied.undo && (
          <p>
            {l(
              "Ela foi aplicada sem cópia de segurança. Para voltar ao original, repare o jogo pela loja ou instale de novo."
            )}
          </p>
        )}
        <div className="translation-modal__actions">
          {(applied.update || !applied.intact) && (
            <Button disabled={busy} onClick={() => apply({ id: applied.id })}>
              {applied.update ? l("Atualizar tradução") : l("Traduzir de novo")}
            </Button>
          )}
          {applied.undo && (
            <Button
              theme={applied.mismatch ? "primary" : "outline"}
              disabled={busy}
              onClick={undo}
            >
              {l("Voltar ao original")}
            </Button>
          )}
        </div>
      </div>
    </section>
  );
}

const applyText = ({ installed, already }: GameTranslations) => {
  if (!installed) return l("Instale o jogo para traduzir");
  return already ? l("Trocar por esta tradução") : l("Traduzir para português");
};

/** Traduzido fora da Medusa. */
function AlreadyView({ data }: Readonly<{ data: GameTranslations }>) {
  return (
    <section className="translation-box translation-box--good">
      <CheckCircleIcon size={18} />
      <div>
        <strong>{l("Este jogo já está em português")}</strong>
        <p>{signText(data.already!)}</p>
        {data.options.length > 0 && (
          <p>
            {l(
              "Não é preciso fazer nada. Se quiser trocar pela tradução abaixo, a Medusa guarda uma cópia para voltar."
            )}
          </p>
        )}
      </div>
    </section>
  );
}

function OptionsView({
  data,
  busy,
  apply,
}: Readonly<{
  data: GameTranslations;
  busy: boolean;
  apply: (choice: ApplyChoice) => void;
}>) {
  const options = data.options.filter(
    (option) => option.id !== data.applied?.id
  );
  const [chosen, setChosen] = useState<string | null>(null);
  const [file, setFile] = useState<string | null>(null);
  const option = options.find((item) => item.id === chosen) ?? options[0];
  useEffect(() => setFile(null), [option?.id]);
  if (!option) return null;

  const url = file ?? option.files[0]?.url;
  return (
    <>
      {options.length > 1 && (
        <div className="translation-options" role="radiogroup">
          {options.map((item) => (
            <label
              key={item.id}
              className={`translation-options__item${item === option ? " translation-options__item--chosen" : ""}`}
            >
              <input
                type="radio"
                name="translation"
                checked={item === option}
                onChange={() => setChosen(item.id)}
              />
              <span>
                <strong>{item.game}</strong>
                <small>
                  {[
                    kindText(item.kind),
                    item.language === "pt-PT" && l("português de Portugal"),
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </small>
              </span>
              <em
                className={`translation-verdict translation-verdict--${item.verdict}`}
              >
                {verdictText(item, data.installed)}
              </em>
            </label>
          ))}
        </div>
      )}

      {!data.already && <Verdict option={option} data={data} />}

      <dl className="translation-facts">
        <Fact label={l("Traduz")} value={kindText(option.kind)} />
        <Fact label={l("Versão da tradução")} value={option.version} />
        <Fact label={l("Feita para")} value={option.supported} />
        <Fact label={l("Tamanho")} value={option.size} />
        <Fact label={l("Créditos")} value={option.credits} />
      </dl>

      {option.files.length > 1 && (
        <div
          className="translation-options"
          role="radiogroup"
          aria-label={l("Arquivo")}
        >
          {option.files.map((item) => (
            <label
              key={item.url}
              className={`translation-options__item${item.url === url ? " translation-options__item--chosen" : ""}`}
            >
              <input
                type="radio"
                name="translation-file"
                checked={item.url === url}
                onChange={() => setFile(item.url)}
              />
              <span>
                <strong>{item.name}</strong>
                {item.team && <small>{item.team}</small>}
              </span>
            </label>
          ))}
        </div>
      )}

      <Notes
        key={option.id}
        open={!data.already && toneOf(option, data.installed) !== "good"}
        notes={option.notes}
      />

      <div className="translation-modal__actions">
        {url && (
          <Button
            disabled={busy || !data.installed}
            theme={
              data.already || option.verdict === "improvavel"
                ? "outline"
                : "primary"
            }
            onClick={() => apply({ id: option.id, file: url })}
          >
            {applyText(data)}
          </Button>
        )}
        <Button theme="outline" onClick={() => openPage(option.link)}>
          <LinkExternalIcon size={14} />
          {l("Ver no site")}
        </Button>
      </div>
    </>
  );
}

const Notes = ({
  notes,
  open,
}: Readonly<{ notes: string[]; open?: boolean }>) =>
  notes.length > 0 ? (
    <details className="translation-notes" open={open}>
      <summary>{l("Observações dos tradutores")}</summary>
      <ul>
        {notes.map((note) => (
          <li key={note}>{note}</li>
        ))}
      </ul>
    </details>
  ) : null;

const Fact = ({ label, value }: Readonly<{ label: string; value: string }>) =>
  value ? (
    <div>
      <dt>{label}</dt>
      <dd>{value}</dd>
    </div>
  ) : null;

const toneOf = ({ verdict, reasons }: TranslationOption, installed: boolean) =>
  installed && verdict === "boa" && reasons.includes("versao-desconhecida")
    ? "neutral"
    : TONES[verdict];

const TONES = { boa: "good", talvez: "warning", improvavel: "danger" } as const;

function Verdict({
  option,
  data,
}: Readonly<{ option: TranslationOption; data: GameTranslations }>) {
  const reason = option.files.length
    ? reasonText(option, data)
    : l(
        "Esta não tem download direto. A página no site explica como instalar."
      );
  return (
    <section
      className={`translation-box translation-box--${toneOf(option, data.installed)}`}
    >
      {toneOf(option, data.installed) === "good" ? (
        <CheckCircleIcon size={18} />
      ) : (
        <InfoIcon size={18} />
      )}
      <div>
        <strong>{verdictText(option, data.installed)}</strong>
        {reason && <p>{reason}</p>}
      </div>
    </section>
  );
}

function JobView({
  job,
  option,
  busy,
  retry,
  verify,
  close,
  leave,
}: Readonly<{
  job: TranslationJob;
  option?: TranslationOption;
  busy: boolean;
  retry: (extra?: Partial<ApplyChoice>) => void;
  verify: () => void;
  close: () => void;
  /** Fecha a janela. */
  leave: () => void;
}>) {
  if (isWorking(job)) {
    const canCancel = job.stage !== "aplicando" && job.stage !== "instalador";
    return (
      <>
        <div className="translation-stage">
          <strong>{stageText(job)}</strong>
          <div
            className={`translation-progress${job.progress ? "" : " translation-progress--unknown"}`}
          >
            <span
              style={
                job.progress ? { width: `${job.progress * 100}%` } : undefined
              }
            />
          </div>
          {job.stage === "guardando" && (
            <p>
              {l(
                "Esta tradução usa um instalador próprio. A cópia permite voltar ao original depois; só o que mudar fica guardado."
              )}
            </p>
          )}
        </div>
        {job.stage === "instalador" && <InstallerSteps folder={job.folder} />}
        {canCancel && (
          <div className="translation-modal__actions">
            <Button theme="outline" disabled={busy} onClick={close}>
              {l("Cancelar")}
            </Button>
          </div>
        )}
      </>
    );
  }

  const { title, detail } = problemText(job, option);
  return (
    <>
      <section className="translation-box translation-box--warning">
        <InfoIcon size={18} />
        <div>
          <strong>{title}</strong>
          <p>{detail}</p>
        </div>
      </section>
      {job.stage === "nada-mudou" && <InstallerSteps folder={job.folder} />}
      {job.stage === "incompativel" && (
        <RightDownloads
          leave={() => {
            close();
            leave();
          }}
        />
      )}
      {/* Muitas postagens ensinam a pôr o jogo na versão certa. */}
      {job.stage === "incompativel" && (
        <Notes open notes={option?.notes ?? []} />
      )}
      <div className="translation-modal__actions">
        {job.stage === "escolher" &&
          job.installers.map((installer) => (
            <Button
              key={installer}
              disabled={busy}
              onClick={() => retry({ installer })}
            >
              {installer
                .replace(/\.exe$/i, "")
                .split(/[\\/]/)
                .slice(-2)
                .join(" · ")}
            </Button>
          ))}
        {job.stage === "so-instalador" && (
          <Button
            theme="outline"
            disabled={busy}
            onClick={() => retry({ useInstaller: true })}
          >
            {l("Abrir o instalador")}
          </Button>
        )}
        {job.stage === "sem-espaco" && (
          <Button
            disabled={busy}
            onClick={() => retry({ withoutBackup: true })}
          >
            {l("Continuar sem a cópia")}
          </Button>
        )}
        {job.stage === "pasta" && (
          <Button
            onClick={() => void window.electron.showItemInFolder(job.folder)}
          >
            {l("Abrir a pasta")}
          </Button>
        )}
        {job.stage === "nada-mudou" && (
          <Button disabled={busy} onClick={verify}>
            {l("Conferir de novo")}
          </Button>
        )}
        {(job.stage === "erro" || job.stage === "nada-mudou") && (
          <Button theme="outline" disabled={busy} onClick={() => retry()}>
            {job.stage === "erro"
              ? l("Tentar de novo")
              : l("Abrir o instalador")}
          </Button>
        )}
        {job.stage === "incompativel" && option && (
          <Button onClick={() => openPage(option.link)}>
            <LinkExternalIcon size={14} />
            {l("Ver no site")}
          </Button>
        )}
        {job.stage === "incompativel" && (
          <Button
            theme="outline"
            disabled={busy}
            onClick={() => retry({ force: true })}
          >
            {l("Aplicar mesmo assim")}
          </Button>
        )}
        <Button theme="outline" disabled={busy} onClick={close}>
          {l("Fechar")}
        </Button>
      </div>
    </>
  );
}

/** Downloads das fontes que têm a versão do jogo que a tradução pede. */
function RightDownloads({ leave }: Readonly<{ leave: () => void }>) {
  const { repacks, setShowRepacksModal } = useContext(gameDetailsContext);
  const compatible = useTranslatableDownloads(true, repacks)?.compatible ?? [];
  const downloads = repacks.filter(({ id }) => compatible.includes(id));
  if (!downloads.length) return null;
  return (
    <section className="translation-box translation-box--good">
      <CheckCircleIcon size={18} />
      <div>
        <strong>{l("Há download da versão certa")}</strong>
        <p>
          {l("Com ela instalada, a tradução funciona:")}{" "}
          {downloads
            .slice(0, 3)
            .map(({ title }) => title)
            .join(" · ")}
        </p>
        <div className="translation-modal__actions">
          <Button
            onClick={() => {
              leave();
              setShowRepacksModal(true);
            }}
          >
            {l("Ver opções de download")}
          </Button>
        </div>
      </div>
    </section>
  );
}

const problemText = (job: TranslationJob, option?: TranslationOption) => {
  switch (job.stage) {
    case "incompativel":
      return {
        title: l("Esta tradução é de outra versão do jogo"),
        detail: [
          option?.supported &&
            l("Ela foi feita para: {{versoes}}.", {
              versoes: option.supported,
            }),
          lmsg(job.message ?? ""),
          l("O jogo está como antes."),
        ]
          .filter(Boolean)
          .join(" "),
      };
    case "so-instalador":
      return {
        title: l("A Medusa não consegue aplicar esta sozinha"),
        detail: l(
          "Ela muda o jogo de um jeito que só o instalador original sabe fazer. O jogo está como antes. Se quiser, a Medusa guarda uma cópia do jogo e abre o instalador."
        ),
      };
    case "escolher":
      return {
        title: l("De qual loja é o seu jogo?"),
        detail: l("Esta tradução tem um instalador para cada loja."),
      };
    case "sem-espaco":
      return {
        title: l("Falta espaço para a cópia de segurança"),
        detail: l(
          "Sem a cópia, para voltar ao original será preciso reparar o jogo pela loja ou instalar de novo. Também dá para liberar espaço e tentar depois."
        ),
      };
    case "pasta":
      return {
        title: l("Esta tradução precisa ser copiada à mão"),
        detail: l(
          "Os arquivos já foram baixados. Siga as instruções da página no site."
        ),
      };
    case "nada-mudou":
      return {
        title: l("Nada mudou na pasta do jogo"),
        detail: job.message
          ? lmsg(job.message)
          : l(
              "O instalador foi fechado antes do fim ou a tradução foi para outra pasta."
            ),
      };
    default:
      return {
        title: l("Não foi possível traduzir"),
        detail: lmsg(job.message ?? ""),
      };
  }
};

function InstallerSteps({ folder }: Readonly<{ folder: string }>) {
  return (
    <ol className="translation-steps">
      <li>{l("Se o Windows pedir permissão, clique em Sim.")}</li>
      <li>
        {l(
          "Quando ele perguntar onde está o jogo, use esta pasta (já copiada, é só colar com Ctrl+V):"
        )}
        <code>{folder}</code>
      </li>
      <li>
        {l(
          "Avance até o fim e feche o instalador. A Medusa confere o resultado sozinha."
        )}
      </li>
    </ol>
  );
}
