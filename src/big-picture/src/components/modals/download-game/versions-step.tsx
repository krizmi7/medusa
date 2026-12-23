import { l, ln, msg } from "@shared/l";
import {
  readRepackTitle,
  readSize,
  shortDate,
} from "@renderer/helpers/repack-title";
import { MagnifyingGlassIcon, SortAscendingIcon } from "@phosphor-icons/react";
import type { GameRepack } from "@types";
import cn from "classnames";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  sortDownloadOptions,
  type DownloadOptionsSortBy,
} from "../../../helpers";
import { useGameDownloadOptions, useNavigationActions } from "../../../hooks";
import {
  Button,
  DropdownSelect,
  FocusItem,
  HorizontalFocusGroup,
  Input,
  VerticalFocusGroup,
} from "../../common";

const ALL_SOURCES = "all";
const EMPTY_ACTION_ID = "download-game-empty-action";
const getVersionFocusId = (id: string) => `download-game-version:${id}`;
const getSourceFocusId = (id: string) => `download-game-source:${id}`;

const SORT_OPTIONS: Array<{ value: DownloadOptionsSortBy; label: string }> = [
  { value: "newest", label: msg("Mais novos") },
  { value: "oldest", label: msg("Mais antigos") },
  { value: "largest", label: msg("Maiores") },
  { value: "smallest", label: msg("Menores") },
];

const getTime = (option: GameRepack) =>
  new Date(option.uploadDate ?? 0).getTime() || 0;

/** O que o título da fonte diz, já separado: versão, edição, extras, tamanho e data. */
export function describeVersion(option: GameRepack, gameTitle: string) {
  return {
    ...readRepackTitle(option.title, gameTitle),
    size: readSize(option.fileSize).size,
    date: shortDate(getTime(option)),
  };
}

interface VersionsStepProps {
  game: { objectId: string; shop: GameRepackGame["shop"]; title: string };
  visible: boolean;
  /** Versão escolhida antes, para voltar a ela com o botão B. */
  lastOptionId?: string;
  onSelect: (option: GameRepack) => void;
  onClose: () => void;
}

type GameRepackGame = Parameters<typeof useGameDownloadOptions>[0];

/** Primeiro passo: escolher a versão. A mais recente vem primeiro. */
export function VersionsStep({
  game,
  visible,
  lastOptionId,
  onSelect,
  onClose,
}: Readonly<VersionsStepProps>) {
  const { setFocus } = useNavigationActions();
  const [search, setSearch] = useState("");
  const [sourceId, setSourceId] = useState(ALL_SOURCES);
  const [sortBy, setSortBy] = useState<DownloadOptionsSortBy>("newest");
  const { downloadOptions, localDownloadSources, isLoading } =
    useGameDownloadOptions(game, visible);

  const sources = useMemo(() => {
    const names = new Map(
      localDownloadSources.map(({ id, name }) => [id, name])
    );
    const found = new Map<
      string,
      { id: string; name: string; count: number }
    >();

    for (const option of downloadOptions) {
      const id = option.downloadSourceId;
      const source = found.get(id) ?? {
        id,
        name: names.get(id) ?? option.downloadSourceName,
        count: 0,
      };
      source.count += 1;
      found.set(id, source);
    }

    return [...found.values()];
  }, [downloadOptions, localDownloadSources]);
  const sourceNames = useMemo(
    () => new Map(sources.map(({ id, name }) => [id, name])),
    [sources]
  );

  const versions = useMemo(() => {
    const term = search.trim().toLowerCase();
    const filtered = downloadOptions.filter(
      (option) =>
        (sourceId === ALL_SOURCES || option.downloadSourceId === sourceId) &&
        option.title.toLowerCase().includes(term)
    );

    return sortDownloadOptions(filtered, sortBy);
  }, [downloadOptions, search, sortBy, sourceId]);

  const newestId = useMemo(() => {
    const [newest, second] = sortDownloadOptions(downloadOptions, "newest");

    return newest && second && getTime(newest) > getTime(second)
      ? newest.id
      : null;
  }, [downloadOptions]);

  // O foco começa na versão mais recente, e não na busca.
  const hasInitialFocusRef = useRef(false);
  const initialFocusId =
    (lastOptionId ?? versions[0]?.id)
      ? getVersionFocusId((lastOptionId ?? versions[0]?.id) as string)
      : EMPTY_ACTION_ID;
  useEffect(() => {
    if (isLoading || hasInitialFocusRef.current) return;

    // A janela entra com uma transição curta: tenta até o item existir na tela.
    let attempts = 0;
    const timer = globalThis.setInterval(() => {
      attempts += 1;
      hasInitialFocusRef.current = !!setFocus(initialFocusId);
      if (hasInitialFocusRef.current || attempts >= 20) {
        globalThis.clearInterval(timer);
      }
    }, 60);

    return () => globalThis.clearInterval(timer);
  }, [initialFocusId, isLoading, setFocus]);

  if (isLoading) {
    return (
      <div className="download-versions download-versions--loading" aria-busy>
        {[0, 1, 2, 3].map((row) => (
          <div key={row} className="download-version download-version--ghost" />
        ))}
      </div>
    );
  }

  if (downloadOptions.length === 0) {
    const hasSources = localDownloadSources.length > 0;

    return (
      <VerticalFocusGroup className="download-game-modal__empty">
        <h3>
          {hasSources
            ? l("Nenhum download para este jogo")
            : l("Você ainda não tem fontes de download")}
        </h3>
        <p>
          {hasSources
            ? l(
                "Este jogo não está em nenhuma das suas fontes. Se você já tem o jogo no PC, use “Escolher o .exe”."
              )
            : l(
                "Para adicionar uma, abra os Ajustes da Medusa normal e escolha um arquivo .json. Depois é só voltar aqui e baixar."
              )}
        </p>
        <Button focusId={EMPTY_ACTION_ID} variant="primary" onClick={onClose}>
          {l("Entendi")}
        </Button>
      </VerticalFocusGroup>
    );
  }

  const hasSourceList = sources.length > 1;

  return (
    <VerticalFocusGroup asChild>
      <div
        className="download-versions"
        data-sources={hasSourceList || undefined}
      >
        <HorizontalFocusGroup asChild>
          <div className="download-versions__tools">
            <Input
              placeholder={l("Procurar uma versão")}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              iconLeft={<MagnifyingGlassIcon size={22} />}
            />
            <DropdownSelect
              value={sortBy}
              options={SORT_OPTIONS.map((option) => ({
                ...option,
                label: l(option.label),
              }))}
              onValueChange={setSortBy}
              leadingIcon={<SortAscendingIcon size={22} />}
              ariaLabel={l("Ordenar opções")}
            />
          </div>
        </HorizontalFocusGroup>

        <HorizontalFocusGroup asChild>
          <div className="download-versions__columns">
            {hasSourceList && (
              <VerticalFocusGroup asChild>
                <div className="download-versions__sources">
                  {[
                    {
                      id: ALL_SOURCES,
                      name: l("Todas as fontes"),
                      count: downloadOptions.length,
                    },
                    ...sources,
                  ].map((source) => (
                    <FocusItem
                      key={source.id}
                      id={getSourceFocusId(source.id)}
                      asChild
                    >
                      <button
                        type="button"
                        className="download-source"
                        aria-pressed={source.id === sourceId}
                        onClick={() => setSourceId(source.id)}
                      >
                        <span>{source.name}</span>
                        <small>{source.count}</small>
                      </button>
                    </FocusItem>
                  ))}
                </div>
              </VerticalFocusGroup>
            )}

            <VerticalFocusGroup asChild>
              <div className="download-versions__list">
                {versions.map((option) => {
                  const { headline, edition, detail, size, date } =
                    describeVersion(option, game.title);

                  return (
                    <FocusItem
                      key={option.id}
                      id={getVersionFocusId(option.id)}
                      navigationOverrides={
                        hasSourceList
                          ? {
                              left: {
                                type: "item",
                                itemId: getSourceFocusId(sourceId),
                              },
                            }
                          : undefined
                      }
                      asChild
                    >
                      <button
                        type="button"
                        className={cn("download-version", {
                          "download-version--newest": option.id === newestId,
                        })}
                        title={option.title}
                        onClick={() => onSelect(option)}
                      >
                        <span className="download-version__text">
                          <strong>
                            {headline}
                            {edition && <em>{edition}</em>}
                            {option.id === newestId && (
                              <mark>{l("Mais recente")}</mark>
                            )}
                          </strong>
                          <small>
                            {[
                              sourceNames.get(option.downloadSourceId) ??
                                option.downloadSourceName,
                              detail,
                            ]
                              .filter(Boolean)
                              .join(" · ")}
                          </small>
                        </span>
                        <span className="download-version__numbers">
                          {size && (
                            <strong>
                              {size.value} <small>{size.unit}</small>
                            </strong>
                          )}
                          {date && <small>{date}</small>}
                        </span>
                      </button>
                    </FocusItem>
                  );
                })}

                {versions.length === 0 && (
                  <p className="download-versions__nothing">
                    {l("Nenhuma versão com esse nome.")}
                  </p>
                )}
              </div>
            </VerticalFocusGroup>
          </div>
        </HorizontalFocusGroup>

        <p className="download-versions__summary">
          {l("{{versoes}} em {{fontes}}", {
            versoes: ln(
              downloadOptions.length,
              "{{count}} versão",
              "{{count}} versões"
            ),
            fontes: ln(sources.length, "{{count}} fonte", "{{count}} fontes"),
          })}
        </p>
      </div>
    </VerticalFocusGroup>
  );
}
