import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { CSSProperties, KeyboardEvent as ReactKeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import {
  AlertIcon,
  DownloadIcon,
  GearIcon,
  PlusCircleIcon,
  SearchIcon,
  StackIcon,
  XIcon,
} from "@renderer/components/icons";

import { DebridBadge, Modal } from "@renderer/components";
import type { DownloadSource, Game, GameRepack } from "@types";

import { DownloadSettingsModal } from "./download-settings-modal";
import { gameDetailsContext } from "@renderer/context";
import { Downloader, getDownloadersForUri } from "@shared";
import { orderBy } from "lodash-es";
import {
  useFeature,
  useAppDispatch,
  useAppSelector,
  useToast,
} from "@renderer/hooks";
import { clearNewDownloadOptions } from "@renderer/features";
import { levelDBService } from "@renderer/services/leveldb.service";
import { getGameKey } from "@renderer/helpers";
import "./repacks-modal.scss";
import { l, ln, locale } from "@shared/l";
import { lx } from "@renderer/lx";

export interface RepacksModalProps {
  visible: boolean;
  startDownload: (
    repack: GameRepack,
    downloader: Downloader,
    downloadPath: string,
    automaticallyExtract: boolean,
    addToQueueOnly?: boolean,
    fileIndices?: number[],
    selectedFilesSize?: number | null,
    automaticallyDeleteArchiveFiles?: boolean,
    signal?: AbortSignal
  ) => Promise<{ ok: boolean; error?: string }>;
  onClose: () => void;
}

type Availability = "online" | "partial" | "offline";

interface VersionOption {
  repack: GameRepack;
  /** Destaque do cartão: build/versão quando o título traz uma, senão a edição ou o título limpo. */
  headline: string;
  edition: string | null;
  /** O que sobra do título (extras, DLCs) — sem o nome do jogo nem o que já está no destaque. */
  detail: string;
  sizeBytes: number | null;
  size: { value: string; unit: string } | null;
  date: number | null;
  availability: Availability;
  /** Mesmo arquivo (mesmo link) publicado também por outras fontes. */
  alsoIn: string[];
}

interface SourceEntry {
  name: string;
  count: number;
  hue: number;
  pinned: boolean;
}

// ---------------------------------------------------------------------------------------------
// Leitura dos títulos das fontes (JSON): versão, edição e extras
// ---------------------------------------------------------------------------------------------

const VERSION =
  /\b(?:builds?\s*\d[\d.]*[a-z]?(?:\s*\/\s*\d[\d.]*)*|v\s?\d+(?:[._]\d+)+[a-z]?|v\d{2,}|(?:version|versão|ver\.)\s*\d+(?:[._]\d+)*|update\s*\d+(?:[._]\d+)*)\b/i;
const EDITION =
  /\b(?:(?:digital\s+)?(?:ultimate|deluxe|complete|definitive|gold|premium|anniversary|enhanced|collector'?s|special|standard|legendary|royal|game of the year|goty)(?:\s+edition)?|director'?s\s+cut|remastered)\b/i;

const escapeRegex = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const formatVersion = (token: string) => {
  const clean = token.replace(/\s+/g, " ").trim();
  if (/^build/i.test(clean)) return "Build " + clean.replace(/^builds?\s*/i, "").replace(/\s*\/\s*/g, "/");
  if (/^update/i.test(clean)) return "Update " + clean.replace(/^update\s*/i, "");
  if (/^(version|versão|ver\.)/i.test(clean)) return "v" + clean.replace(/^(version|versão|ver\.)\s*/i, "");
  return "v" + clean.replace(/^v\s?/i, "");
};

const titleCase = (text: string) =>
  text
    .toLowerCase()
    .replace(/(^|\s)(\S)/g, (_, space: string, letter: string) => space + letter.toUpperCase())
    .replace(/\bGoty\b/, "GOTY");

/** Tira parênteses sobrando ou que embrulham o texto todo ("(extras)" → "extras"). */
function balance(text: string) {
  let out = text;
  if (/^\([^()]*\)$/.test(out)) out = out.slice(1, -1);
  let depth = 0;
  out = [...out]
    .filter((char) => {
      if (char === "(") depth++;
      if (char === ")") {
        if (depth === 0) return false;
        depth--;
      }
      return true;
    })
    .join("");
  while (depth-- > 0) out = out.replace(/\((?!.*\()/, "");
  return out.replace(/\s+/g, " ").trim();
}

export function readRepackTitle(title: string, gameTitle: string) {
  let rest = ` ${title} `;
  if (gameTitle.trim()) {
    const words = gameTitle
      .trim()
      .split(/[^\p{L}\p{N}]+/u)
      .filter(Boolean)
      .map(escapeRegex);
    // O nome do jogo sai junto com a pontuação colada nele ("Plus!", "2:").
    if (words.length) rest = rest.replace(new RegExp(words.join("[^\\p{L}\\p{N}]*") + "[^\\p{L}\\p{N}\\s(]*", "iu"), " ");
  }
  const versionMatch = rest.match(VERSION);
  if (versionMatch) rest = rest.replace(versionMatch[0], " ");
  const editionMatch = rest.match(EDITION);
  if (editionMatch) rest = rest.replace(editionMatch[0], " ");

  const cleaned = rest
    .replace(/\[[^\]]*\]/g, " ") // [FitGirl Repack], [DODI] — a fonte já aparece na janela
    .replace(/\bfree\s+download\b/gi, " ")
    .replace(/\(\s*[+&,]\s*/g, "(")
    .replace(/\(\s*\)/g, " ")
    .replace(/\s*[–—:|,]\s*/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[^\p{L}\p{N}(]+|[^\p{L}\p{N})]+$/gu, "")
    .replace(/^\)+|\(+$/g, "")
    .trim();
  const detail = balance(cleaned);

  const version = versionMatch ? formatVersion(versionMatch[0]) : null;
  const edition = editionMatch ? titleCase(editionMatch[0].trim()) : null;
  if (version) return { headline: version, edition, detail };
  if (edition) return { headline: edition, edition: null, detail };
  // Título é só o nome do jogo: não há o que destacar além de ser a versão padrão da fonte.
  return { headline: detail || l("Versão padrão"), edition: null, detail: "" };
}

function readSize(fileSize: string | null) {
  const match = fileSize?.replace(",", ".").match(/(\d+(?:\.\d+)?)\s*(TB|GB|MB|KB)/i);
  if (!match) return { bytes: null, size: null };
  const number = Number.parseFloat(match[1]);
  const unit = match[2].toUpperCase();
  const scale = { KB: 1e3, MB: 1e6, GB: 1e9, TB: 1e12 }[unit] ?? 1;
  const value = number.toLocaleString(locale(), { maximumFractionDigits: number >= 100 ? 0 : 1 });
  return { bytes: number * scale, size: { value, unit } };
}

const magnetHash = (uri: string) => uri.match(/xt=urn:btih:([a-z0-9]+)/i)?.[1]?.toLowerCase() ?? null;

/** Paleta discreta para identificar cada fonte (mesma cor em toda a janela). */
const SOURCE_HUES = [158, 196, 268, 32, 340, 222, 96, 12];
const hueFor = (name: string) => {
  let hash = 0;
  for (const char of name) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return SOURCE_HUES[hash % SOURCE_HUES.length];
};

const monogram = (name: string) => {
  const words = name.replace(/[^\p{L}\p{N}\s]/gu, " ").trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "?";
  if (words.length === 1) {
    const caps = words[0].match(/\p{Lu}/gu);
    return (caps && caps.length >= 2 ? caps.slice(0, 2).join("") : words[0].slice(0, 2)).toUpperCase();
  }
  return (words[0][0] + words[1][0]).toUpperCase();
};

const shortDate = (time: number | null) => {
  if (!time) return null;
  return new Date(time)
    .toLocaleDateString(locale(), { day: "numeric", month: "short", year: "numeric" })
    .replace(/\./g, "")
    .replace(/ de /g, " ");
};

const sourceStyle = (hue: number) => ({ "--vpick-hue": String(hue) }) as CSSProperties;

const ALL = "__all__";

/**
 * Opções de download (fontes JSON) — também usada pelo menu de versões ("Baixar nova versão").
 * Lista as versões agrupadas por fonte, com tamanho, data e o que cada uma traz; o download em si
 * continua com o fluxo de sempre (DownloadSettingsModal → startDownload).
 */
export function RepacksModal({
  visible,
  startDownload,
  onClose,
}: Readonly<RepacksModalProps>) {
  const [repack, setRepack] = useState<GameRepack | null>(null);
  const [showSelectFolderModal, setShowSelectFolderModal] = useState(false);
  const [downloadSources, setDownloadSources] = useState<DownloadSource[]>([]);
  const [filterTerm, setFilterTerm] = useState("");
  const [activeSource, setActiveSource] = useState<string>(ALL);
  const [copySaves, setCopySaves] = useState(true);

  const [hashesInDebrid, setHashesInDebrid] = useState<Record<string, boolean>>(
    {}
  );
  const [lastCheckTimestamp, setLastCheckTimestamp] = useState<string | null>(
    null
  );
  const [isLoadingTimestamp, setIsLoadingTimestamp] = useState(true);
  const [viewedRepackIds, setViewedRepackIds] = useState<Set<string>>(
    new Set()
  );

  const {
    game,
    repacks,
    gameTitle,
    shopDetails,
    repacksMode,
    setRepacksMode,
  } = useContext(gameDetailsContext);
  const versionMode = repacksMode === "version";

  const { t } = useTranslation("game_details");
  const { showSuccessToast, showErrorToast } = useToast();

  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );

  const { isFeatureEnabled, Feature } = useFeature();

  useEffect(() => {
    if (!isFeatureEnabled(Feature.NimbusPreview)) {
      return;
    }

    const magnets = repacks.flatMap((repack) =>
      repack.uris.filter((uri) => uri.startsWith("magnet:"))
    );

    window.electron.checkDebridAvailability(magnets).then((availableHashes) => {
      setHashesInDebrid(availableHashes);
    });
  }, [repacks, isFeatureEnabled, Feature]);

  useEffect(() => {
    const fetchDownloadSources = async () => {
      const sources = (await levelDBService.values(
        "downloadSources"
      )) as DownloadSource[];
      const sorted = orderBy(
        sources,
        [
          (source) => (source.pinned ? 0 : 1),
          (source) => source.order ?? Number.MAX_SAFE_INTEGER,
          "createdAt",
        ],
        ["asc", "asc", "desc"]
      );
      setDownloadSources(sorted);
    };

    fetchDownloadSources();
  }, []);

  useEffect(() => {
    const fetchLastCheckTimestamp = async () => {
      setIsLoadingTimestamp(true);

      try {
        const timestamp = (await levelDBService.get(
          "downloadSourcesSinceValue",
          null,
          "utf8"
        )) as string | null;

        setLastCheckTimestamp(timestamp);
      } catch {
        setLastCheckTimestamp(null);
      } finally {
        setIsLoadingTimestamp(false);
      }
    };

    if (visible && userPreferences?.enableNewDownloadOptionsBadges !== false) {
      fetchLastCheckTimestamp();
    } else {
      setIsLoadingTimestamp(false);
    }
  }, [visible, repacks, userPreferences?.enableNewDownloadOptionsBadges]);

  useEffect(() => {
    if (
      visible &&
      game?.newDownloadOptionsCount &&
      game.newDownloadOptionsCount > 0
    ) {
      const gameKey = getGameKey(game.shop, game.objectId);
      levelDBService
        .get(gameKey, "games")
        .then((gameData) => {
          if (gameData) {
            const updated = {
              ...(gameData as Game),
              newDownloadOptionsCount: undefined,
            };
            return levelDBService.put(gameKey, updated, "games");
          }
          return Promise.resolve();
        })
        .catch(() => {});

      const gameId = `${game.shop}:${game.objectId}`;
      dispatch(clearNewDownloadOptions({ gameId }));
    }
  }, [visible, game, dispatch]);

  useEffect(() => {
    if (!visible) {
      setFilterTerm("");
      setActiveSource(ALL);
      setCopySaves(true);
      // Próxima abertura pelo botão de download volta ao modo normal.
      setRepacksMode("download");
    }
  }, [visible, setRepacksMode]);

  const pinnedSourceNames = useMemo(
    () =>
      new Set(
        downloadSources
          .filter((source) => source.pinned)
          .map((source) => source.name)
      ),
    [downloadSources]
  );

  const isInDebrid = useCallback(
    (repack: GameRepack) => {
      const magnet = repack.uris.find((uri) => uri.startsWith("magnet:"));
      const hash = magnet ? magnetHash(magnet) : null;
      return hash ? (hashesInDebrid[hash] ?? false) : false;
    },
    [hashesInDebrid]
  );

  const sortedRepacks = useMemo(() => {
    return orderBy(
      repacks,
      [
        // Repacks from pinned sources surface at the top.
        (repack) => (pinnedSourceNames.has(repack.downloadSourceName) ? 1 : 0),
        (repack) => (isInDebrid(repack) ? 1 : 0),
        (repack) => repack.uploadDate,
      ],
      ["desc", "desc", "desc"]
    );
  }, [repacks, isInDebrid, pinnedSourceNames]);

  /** Versões sem repetição: o mesmo link publicado por várias fontes aparece uma vez só. */
  const options = useMemo(() => {
    const availabilityOf = (repack: GameRepack): Availability => {
      const unavailableSet = new Set(repack.unavailableUris ?? []);
      const availableCount = repack.uris.filter((uri) => !unavailableSet.has(uri)).length;
      if (availableCount === repack.uris.length) return "online";
      if (availableCount === 0) return "offline";
      return "partial";
    };
    const byLink = new Map<string, VersionOption>();
    const seenTitles = new Set<string>();
    const result: VersionOption[] = [];
    for (const repack of sortedRepacks) {
      const titleKey = `${repack.downloadSourceName}|${repack.title.trim().toLowerCase()}|${repack.fileSize ?? ""}`;
      if (seenTitles.has(titleKey)) continue;
      seenTitles.add(titleKey);

      const links = repack.uris.map((uri) => magnetHash(uri) ?? uri.trim().toLowerCase());
      const existing = links.map((link) => byLink.get(link)).find(Boolean);
      if (existing) {
        if (
          existing.repack.downloadSourceName !== repack.downloadSourceName &&
          !existing.alsoIn.includes(repack.downloadSourceName)
        ) {
          existing.alsoIn.push(repack.downloadSourceName);
        }
        continue;
      }

      const { headline, edition, detail } = readRepackTitle(repack.title, gameTitle);
      const { bytes, size } = readSize(repack.fileSize);
      const date = repack.uploadDate ? new Date(repack.uploadDate).getTime() : null;
      const option: VersionOption = {
        repack,
        headline,
        edition,
        detail,
        sizeBytes: bytes,
        size,
        date: date && !Number.isNaN(date) ? date : null,
        availability: availabilityOf(repack),
        alsoIn: [],
      };
      links.forEach((link) => byLink.set(link, option));
      result.push(option);
    }
    return result;
  }, [sortedRepacks, gameTitle]);

  const sources = useMemo(() => {
    const entries = new Map<string, SourceEntry>();
    for (const option of options) {
      const name = option.repack.downloadSourceName;
      const entry = entries.get(name);
      if (entry) entry.count++;
      else entries.set(name, { name, count: 1, hue: hueFor(name), pinned: pinnedSourceNames.has(name) });
    }
    const order = new Map(downloadSources.map((source, index) => [source.name, index]));
    return orderBy(
      [...entries.values()],
      [(entry) => (entry.pinned ? 0 : 1), (entry) => order.get(entry.name) ?? Number.MAX_SAFE_INTEGER],
      ["asc", "asc"]
    );
  }, [options, downloadSources, pinnedSourceNames]);

  const hueOf = useMemo(() => new Map(sources.map((source) => [source.name, source.hue])), [sources]);

  // Destaques para comparar: a mais recente e a mais leve (só quando há o que comparar).
  const highlights = useMemo(() => {
    const dated = options.filter((option) => option.date);
    const sized = options.filter((option) => option.sizeBytes);
    const newest = dated.length > 1 ? orderBy(dated, (option) => option.date, "desc")[0] : null;
    const oldest = dated.length > 1 ? orderBy(dated, (option) => option.date, "asc")[0] : null;
    const lightest = sized.length > 1 ? orderBy(sized, (option) => option.sizeBytes, "asc")[0] : null;
    const heaviest = sized.length > 1 ? orderBy(sized, (option) => option.sizeBytes, "desc")[0] : null;
    return {
      newest: newest && oldest && newest.date! > oldest.date! ? newest.repack.id : null,
      lightest: lightest && heaviest && lightest.sizeBytes! < heaviest.sizeBytes! ? lightest.repack.id : null,
    };
  }, [options]);

  const visibleOptions = useMemo(() => {
    const term = filterTerm.trim().toLowerCase();
    return options.filter((option) => {
      if (activeSource !== ALL && option.repack.downloadSourceName !== activeSource) return false;
      if (!term) return true;
      return (
        option.repack.title.toLowerCase().includes(term) ||
        option.repack.downloadSourceName.toLowerCase().includes(term)
      );
    });
  }, [options, activeSource, filterTerm]);

  const groups = useMemo(() => {
    const bySource = new Map<string, VersionOption[]>();
    for (const option of visibleOptions) {
      const list = bySource.get(option.repack.downloadSourceName) ?? [];
      list.push(option);
      bySource.set(option.repack.downloadSourceName, list);
    }
    return sources
      .filter((source) => bySource.has(source.name))
      .map((source) => ({ source, options: bySource.get(source.name)! }));
  }, [visibleOptions, sources]);

  const handleRepackClick = (repack: GameRepack) => {
    setRepack(repack);
    setShowSelectFolderModal(true);
    setViewedRepackIds((prev) => new Set(prev).add(repack.id));
  };

  const checkIfLastDownloadedOption = (repack: GameRepack) => {
    if (!game?.download) return false;
    return repack.uris.some((uri) => uri.includes(game.download!.uri));
  };

  const isNewRepack = (repack: GameRepack): boolean => {
    if (isLoadingTimestamp) return false;

    if (viewedRepackIds.has(repack.id)) return false;

    if (!lastCheckTimestamp || !repack.createdAt) {
      return false;
    }

    try {
      const lastCheckDate = new Date(lastCheckTimestamp);

      if (isNaN(lastCheckDate.getTime())) {
        return false;
      }

      const lastCheckUtc = lastCheckDate.toISOString();

      return repack.createdAt > lastCheckUtc;
    } catch {
      return false;
    }
  };

  /** Modo versão: depois que o download começa, o menu de versões passa a acompanhar esse download. */
  const startDownloadForMode: RepacksModalProps["startDownload"] = async (
    chosen,
    downloader,
    ...rest
  ) => {
    const asVersion = versionMode;
    const keepSaves = copySaves;
    const target = game;
    const response = await startDownload(chosen, downloader, ...rest);
    if (!response.ok || !asVersion || !target) return response;

    const uri = chosen.uris.find((link) => getDownloadersForUri(link).includes(downloader));
    const option = options.find((item) => item.repack.id === chosen.id);
    const label = option ? option.headline : chosen.title;
    const name = `${label} · ${chosen.downloadSourceName}`.slice(0, 60);
    try {
      await window.electron.hydraApi.post("/local/versions/download", {
        data: {
          shop: target.shop,
          objectId: target.objectId,
          name,
          uri,
          sourceName: chosen.downloadSourceName,
          fileSize: chosen.fileSize,
          copySaves: keepSaves,
        },
      });
      showSuccessToast(
        l("Baixando nova versão"),
        l("Quando terminar, ela aparece no seletor ao lado do Jogar.")
      );
    } catch (error) {
      showErrorToast(
        l("O download começou, mas a versão não foi registrada"),
        error instanceof Error ? error.message : String(error)
      );
    }
    return response;
  };

  const runningDownload =
    versionMode &&
    !!game?.download &&
    ["active", "paused", "waiting"].includes(game.download.status ?? "") &&
    !game.download.extracting;

  const heroImage =
    shopDetails?.assets?.libraryHeroImageUrl ?? game?.libraryHeroImageUrl ?? null;
  const showBadges = userPreferences?.enableNewDownloadOptionsBadges !== false;

  const onCardKey = (event: ReactKeyboardEvent, repack: GameRepack) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      handleRepackClick(repack);
    }
  };

  const goToSources = () => {
    onClose();
    navigate("/settings?tab=2");
  };

  const summary = options.length
    ? l("{{versoes}} em {{fontes}}", {
        versoes: ln(options.length, "{{count}} versão", "{{count}} versões"),
        fontes: ln(sources.length, "{{count}} fonte", "{{count}} fontes"),
      })
    : l("Nenhuma versão nas suas fontes");

  const renderCard = (option: VersionOption, showSource: boolean) => {
    const { repack } = option;
    const hue = hueOf.get(repack.downloadSourceName) ?? 158;
    const tags: { key: string; label: string; tone: string; title?: string }[] = [];
    if (highlights.newest === repack.id) tags.push({ key: "newest", label: l("Mais recente"), tone: "accent" });
    if (highlights.lightest === repack.id) tags.push({ key: "lightest", label: l("Mais leve"), tone: "soft" });
    if (showBadges && isNewRepack(repack)) tags.push({ key: "new", label: t("new_download_option"), tone: "accent" });
    if (checkIfLastDownloadedOption(repack)) tags.push({ key: "last", label: l("Já baixada"), tone: "soft" });
    if (option.availability !== "online") {
      tags.push({
        key: "availability",
        label: option.availability === "offline" ? l("Links offline") : l("Alguns links offline"),
        tone: option.availability === "offline" ? "danger" : "warn",
        title: t(`source_${option.availability}`),
      });
    }
    if (option.alsoIn.length) {
      tags.push({
        key: "also",
        label: "+" + ln(option.alsoIn.length, "{{count}} fonte", "{{count}} fontes"),
        tone: "soft",
        title: l("Também em: {{fontes}}", { fontes: option.alsoIn.join(", ") }),
      });
    }
    const date = shortDate(option.date);
    const debrid = isInDebrid(repack);

    return (
      <div
        key={repack.id}
        role="button"
        tabIndex={0}
        className={`vpick-card vpick-card--${option.availability}`}
        style={sourceStyle(hue)}
        onClick={() => handleRepackClick(repack)}
        onKeyDown={(event) => onCardKey(event, repack)}
        title={repack.title}
      >
        <div className="vpick-card__size" aria-label={repack.fileSize ?? l("Tamanho desconhecido")}>
          {option.size ? (
            <>
              <strong>{option.size.value}</strong>
              <span>{option.size.unit}</span>
            </>
          ) : (
            <span className="vpick-card__size-unknown">—</span>
          )}
        </div>

        <div className="vpick-card__body">
          <div className="vpick-card__headline">
            <strong>{option.headline}</strong>
            {option.edition && <span className="vpick-card__edition">{option.edition}</span>}
          </div>
          {option.detail && <p className="vpick-card__detail">{option.detail}</p>}
          {(showSource || tags.length > 0 || debrid) && (
            <div className="vpick-card__tags">
              {showSource && (
                <span className="vpick-card__source">
                  <i aria-hidden="true" />
                  {repack.downloadSourceName}
                </span>
              )}
              {tags.map((tag) => (
                <span key={tag.key} className={`vpick-tag vpick-tag--${tag.tone}`} title={tag.title}>
                  {tag.label}
                </span>
              ))}
              {debrid && <DebridBadge />}
            </div>
          )}
        </div>

        <div className="vpick-card__side">
          {date && <span className="vpick-card__date">{date}</span>}
          <span className="vpick-card__get">
            <DownloadIcon size={15} />
            {l("Baixar")}
          </span>
        </div>
      </div>
    );
  };

  return (
    <>
      <DownloadSettingsModal
        visible={showSelectFolderModal}
        onClose={() => setShowSelectFolderModal(false)}
        startDownload={startDownloadForMode}
        repack={repack}
      />

      <Modal
        visible={visible}
        title={versionMode ? l("Baixar nova versão") : t("download_options_title")}
        onClose={onClose}
        large
        noContentPadding
      >
        <div className={`vpick${versionMode ? " vpick--version" : ""}`}>
          <header className="vpick__hero">
            {heroImage && (
              <img className="vpick__hero-art" src={heroImage} alt="" aria-hidden="true" />
            )}
            <div className="vpick__hero-text">
              <span className="vpick__eyebrow">
                {versionMode ? l("Baixar nova versão") : t("download_options_title")}
              </span>
              <h2>{gameTitle}</h2>
              <span className="vpick__summary">{summary}</span>
            </div>
            <div className="vpick__hero-tools">
              {options.length > 1 && (
                <label className="vpick__search">
                  <SearchIcon size={15} />
                  <input
                    value={filterTerm}
                    onChange={(event) => setFilterTerm(event.target.value)}
                    placeholder={l("Buscar versão ou fonte")}
                    aria-label={t("filter")}
                  />
                  {filterTerm && (
                    <button type="button" onClick={() => setFilterTerm("")} aria-label={l("Limpar busca")}>
                      <XIcon size={13} />
                    </button>
                  )}
                </label>
              )}
              <button type="button" className="vpick__close" onClick={onClose} aria-label={l("Fechar")}>
                <XIcon size={18} />
              </button>
            </div>
          </header>

          {versionMode && options.length > 0 && (
            <div className="vpick__version-note">
              <span className="vpick__version-icon" aria-hidden="true">
                <StackIcon size={16} />
              </span>
              <p>
                {lx("A versão baixada entra no seletor ao lado do {{jogar}}, sem duplicar o jogo na biblioteca, e guarda os próprios saves.", {
                  jogar: <strong>{l("Jogar")}</strong>,
                })}
              </p>
              <label className="vpick__switch">
                <input
                  type="checkbox"
                  checked={copySaves}
                  onChange={(event) => setCopySaves(event.target.checked)}
                />
                <span className="vpick__switch-track" aria-hidden="true" />
                {l("Começar com meus saves atuais")}
              </label>
              {runningDownload && (
                <p className="vpick__warning">
                  <AlertIcon size={14} />
                  {l("Este jogo já tem um download em andamento; baixar outra versão vai substituí-lo.")}
                </p>
              )}
            </div>
          )}

          {options.length === 0 ? (
            <div className="vpick__empty">
              <span className="vpick__empty-mark" aria-hidden="true">
                <StackIcon size={26} />
              </span>
              <strong>{versionMode ? l("Nenhuma fonte oferece este jogo") : t("no_repacks_found")}</strong>
              <p>
                {downloadSources.length
                  ? l("As fontes de download que você adicionou não têm versões deste jogo agora. Adicione outra fonte ou volte mais tarde.")
                  : l("Você ainda não adicionou fontes de download. Adicione uma para ver as versões disponíveis.")}
              </p>
              <button type="button" className="vpick__empty-action" onClick={goToSources}>
                <PlusCircleIcon size={15} />
                {downloadSources.length ? l("Gerenciar fontes") : t("add_download_source", { ns: "settings" })}
              </button>
            </div>
          ) : (
            <div className="vpick__layout">
              <nav className="vpick__rail" aria-label={l("Fontes")}>
                <span className="vpick__rail-label">{l("Fontes")}</span>
                <button
                  type="button"
                  className={`vpick__rail-item${activeSource === ALL ? " vpick__rail-item--active" : ""}`}
                  onClick={() => setActiveSource(ALL)}
                >
                  <span className="vpick__rail-mark vpick__rail-mark--all" aria-hidden="true">
                    <StackIcon size={14} />
                  </span>
                  <span className="vpick__rail-name">{l("Todas")}</span>
                  <span className="vpick__rail-count">{options.length}</span>
                </button>
                {sources.map((source) => (
                  <button
                    key={source.name}
                    type="button"
                    style={sourceStyle(source.hue)}
                    className={`vpick__rail-item${activeSource === source.name ? " vpick__rail-item--active" : ""}`}
                    onClick={() => setActiveSource(source.name)}
                    title={source.name}
                  >
                    <span className="vpick__rail-mark" aria-hidden="true">
                      {monogram(source.name)}
                    </span>
                    <span className="vpick__rail-name">{source.name}</span>
                    <span className="vpick__rail-count">{source.count}</span>
                  </button>
                ))}
                <button type="button" className="vpick__rail-manage" onClick={goToSources}>
                  <GearIcon size={13} />
                  {l("Gerenciar fontes")}
                </button>
              </nav>

              <div className="vpick__list">
                {visibleOptions.length === 0 ? (
                  <div className="vpick__no-match">
                    <SearchIcon size={20} />
                    <span>{l("Nada encontrado para “{{busca}}”.", { busca: filterTerm.trim() })}</span>
                    <button type="button" onClick={() => setFilterTerm("")}>
                      {l("Limpar busca")}
                    </button>
                  </div>
                ) : activeSource === ALL && groups.length > 1 ? (
                  groups.map(({ source, options: list }) => (
                    <section key={source.name} className="vpick__group" style={sourceStyle(source.hue)}>
                      <h3 className="vpick__group-title">
                        <span className="vpick__group-mark" aria-hidden="true" />
                        {source.name}
                        <span className="vpick__group-count">
                          {ln(list.length, "{{count}} versão", "{{count}} versões")}
                        </span>
                      </h3>
                      {list.map((option) => renderCard(option, false))}
                    </section>
                  ))
                ) : (
                  <section className="vpick__group">
                    {visibleOptions.map((option) => renderCard(option, activeSource === ALL))}
                  </section>
                )}
              </div>
            </div>
          )}
        </div>
      </Modal>
    </>
  );
}
