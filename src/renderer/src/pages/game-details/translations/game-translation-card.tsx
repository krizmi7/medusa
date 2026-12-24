import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { GameTranslations, TranslationJob } from "@types";
import { GlobeIcon } from "@renderer/components/icons";
import { l } from "@shared/l";
import { isPortuguese } from "@shared/l-core";
import { TranslationModal } from "./translation-modal";
import {
  isWorking,
  kindText,
  officialText,
  stageText,
  versionText,
} from "./translation-texts";
import { useGameTranslations } from "./use-game-translations";
import "./translations.scss";

interface Summary {
  value: string;
  hint: string;
  badge?: string;
  /** Chama atenção: há algo a fazer. */
  action?: string;
  opens: boolean;
}

function summarize(
  data: GameTranslations,
  job: TranslationJob | null
): Summary | null {
  const { applied, options, official, installed } = data;
  if (job && isWorking(job)) {
    return {
      value: stageText(job),
      hint: l("Central de Traduções"),
      opens: true,
    };
  }
  if (job && job.stage !== "pronto" && job.stage !== "cancelado") {
    return {
      value: l("A tradução não terminou"),
      hint: l("Clique para ver o que fazer"),
      opens: true,
    };
  }
  if (applied?.mismatch) {
    return {
      value: l("Tradução de outra versão"),
      hint: l("O jogo pode dar erro ao abrir"),
      action: applied.undo ? l("Voltar ao original") : undefined,
      opens: true,
    };
  }
  if (applied) {
    if (!applied.intact) {
      return {
        value: l("A tradução saiu do jogo"),
        hint: l(
          "Uma atualização do jogo trouxe os arquivos originais de volta"
        ),
        action: l("Traduzir de novo"),
        opens: true,
      };
    }
    return {
      value: l("Jogo traduzido"),
      hint: applied.update
        ? l("Saiu a versão {{versao}} da tradução", { versao: applied.update })
        : versionText(applied.version) || l("Central de Traduções"),
      badge: applied.update ? undefined : l("Ativo"),
      action: applied.update ? l("Atualizar tradução") : undefined,
      opens: true,
    };
  }

  const best = options[0];
  if (best && best.verdict !== "improvavel") {
    return {
      value:
        best.kind === "dublagem"
          ? l("Dublagem em português")
          : l("Tradução em português"),
      hint: installed
        ? `${kindText(best.kind)} · ${l("feita por fãs")}`
        : l("Feita por fãs. Instale o jogo para aplicar"),
      action: installed ? l("Traduzir para português") : undefined,
      opens: true,
    };
  }
  if (official !== "nao" && official !== "pt") return null;
  return {
    value: officialText(official),
    hint: best
      ? l("Só há tradução para outro jogo com este nome")
      : l("Ainda não há tradução no Central de Traduções"),
    opens: !!best,
  };
}

/**
 * A Medusa — tradução para português do Brasil (Central de Traduções). Aparece quando a loja diz que o
 * jogo não tem português ou quando há uma tradução ou dublagem feita por fãs.
 */
export function GameTranslationCard() {
  const { i18n } = useTranslation();
  const translations = useGameTranslations();
  const { data, job } = translations;
  const [open, setOpen] = useState(false);

  // Em inglês, a Medusa não oferece traduções para português; o que já foi aplicado continua à mão.
  if (!data || (!isPortuguese(i18n.language) && !data.applied && !job))
    return null;
  const summary = summarize(data, job);
  if (!summary) return null;

  const content = (
    <>
      <header className="game-panel__header">
        <span className="game-panel__icon">
          <GlobeIcon size={16} />
        </span>
        <div className="game-panel__heading">
          <span className="game-panel__label">{l("Tradução")}</span>
          <strong className="game-panel__value game-panel__value--small">
            {summary.value}
          </strong>
          <small className="game-panel__hint">{summary.hint}</small>
        </div>
        {summary.badge && (
          <span className="game-panel__badge">{summary.badge}</span>
        )}
      </header>
      {job && isWorking(job) && (
        <div className="translation-progress">
          <span style={{ width: `${Math.round(job.progress * 100)}%` }} />
        </div>
      )}
      {summary.action && (
        <span className="translation-card__action">{summary.action}</span>
      )}
    </>
  );

  return (
    <>
      {summary.opens ? (
        <button
          type="button"
          className="game-panel game-panel--button translation-card"
          onClick={() => setOpen(true)}
        >
          {content}
        </button>
      ) : (
        <section className="game-panel translation-card translation-card--quiet">
          {content}
        </section>
      )}
      <TranslationModal
        visible={open}
        onClose={() => setOpen(false)}
        translations={translations}
      />
    </>
  );
}
