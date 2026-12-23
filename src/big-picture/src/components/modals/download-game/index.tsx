import { l } from "@shared/l";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Downloader, parseBytes } from "@shared";
import { DOWNLOADER_NAME, IS_DESKTOP } from "../../../constants";
import { getDownloaderAvailabilityOptions } from "../../../helpers";
import type { Game, GameRepack, LibraryGame } from "@types";
import {
  useFeature,
  useNavigationActions,
  useNavigationScreenActions,
  useBigPictureToast,
  useUserPreferences,
} from "../../../hooks";
import {
  Button,
  Checkbox,
  FocusItem,
  GridFocusGroup,
  HorizontalFocusGroup,
  Modal,
  Tabs,
  type TabsItem,
  UserDiskItem,
  VerticalFocusGroup,
} from "../../common";
import {
  CheckCircle,
  DownloadSimpleIcon,
  FolderPlusIcon,
  StarIcon,
} from "@phosphor-icons/react";

import {
  type DownloadLocation,
  getDownloadLocation,
  listDownloadLocations,
} from "./download-locations";
import { describeVersion, VersionsStep } from "./versions-step";
import "./styles.scss";

const DOWNLOAD_GAME_START_ID = "download-game-start";

interface DownloadGameModalProps {
  visible: boolean;
  onClose: () => void;
  game: {
    objectId: string;
    shop: Game["shop"];
    title: string;
    libraryHeroImageUrl: string | null;
    iconUrl?: string | null;
    libraryImageUrl?: string | null;
    coverImageUrl?: string | null;
  };
}

interface DownloadGameOptionsProps {
  game: DownloadGameModalProps["game"];
  option: GameRepack;
  visible: boolean;
  onClose: () => void;
}

function hasActiveLibraryDownload(
  library: Array<Pick<LibraryGame, "download">>
) {
  return library.some((libraryGame) => {
    const download = libraryGame.download;

    return Boolean(
      download &&
        (download.status === "active" ||
          download.status === "extracting" ||
          download.extracting)
    );
  });
}

enum DownloadGameStep {
  SourceList,
  Options,
}

const DOWNLOAD_GAME_AUTOMATIC_EXTRACT_CHECKBOX_ID =
  "download-game-modal-automatic-extract";
const DOWNLOAD_GAME_DELETE_ARCHIVE_CHECKBOX_ID =
  "download-game-modal-delete-archive";

export function DownloadGameModal({
  visible,
  onClose,
  game,
}: Readonly<DownloadGameModalProps>) {
  const [selectedOption, setSelectedOption] = useState<GameRepack | null>(null);
  const [step, setStep] = useState<DownloadGameStep>(
    DownloadGameStep.SourceList
  );

  const isntFirstStep = useMemo(() => {
    return step !== DownloadGameStep.SourceList;
  }, [step]);

  const handleNextStep = (option: GameRepack) => {
    setSelectedOption(option);
    setStep(DownloadGameStep.Options);
  };

  const handleOnBack = () => {
    if (isntFirstStep) setStep(DownloadGameStep.SourceList);
  };

  useNavigationScreenActions(
    isntFirstStep ? { press: { b: handleOnBack } } : {}
  );

  const stepTransitionKey =
    step === DownloadGameStep.SourceList ? "source-list" : "options";

  return (
    <Modal
      visible={visible}
      onClose={onClose}
      title={game.title}
      description={
        isntFirstStep ? l("Confira e comece o download") : l("Escolha a versão")
      }
      coverImage={game.libraryHeroImageUrl ?? undefined}
      className="download-game-modal"
      closeOnB={!isntFirstStep}
      onBack={isntFirstStep ? handleOnBack : undefined}
      animateLayout
    >
      <div className="download-game-modal__content">
        <AnimatePresence mode="wait" initial={false}>
          <motion.div
            key={stepTransitionKey}
            className={`download-game-modal__step download-game-modal__step--${stepTransitionKey}`}
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={{
              opacity: { duration: 0.18, ease: "easeOut" },
              y: { duration: 0.18, ease: "easeOut" },
            }}
          >
            {step === DownloadGameStep.SourceList && (
              <VersionsStep
                game={game}
                visible={visible}
                lastOptionId={selectedOption?.id}
                onSelect={handleNextStep}
                onClose={onClose}
              />
            )}

            {step === DownloadGameStep.Options && selectedOption && (
              <DownloadGameOptions
                key={selectedOption.id}
                game={game}
                option={selectedOption}
                visible={visible}
                onClose={onClose}
              />
            )}
          </motion.div>
        </AnimatePresence>
      </div>
    </Modal>
  );
}

function DownloadGameOptions({
  game,
  option,
  visible,
  onClose,
}: Readonly<DownloadGameOptionsProps>) {
  const { showErrorToast, showSuccessToast } = useBigPictureToast();
  const { setFocus } = useNavigationActions();
  const hasInitialFocusRef = useRef(false);
  const customPathRef = useRef<string | null>(null);
  const downloadPathTouchedRef = useRef(false);
  const automaticExtractionTouchedRef = useRef(false);
  const deleteArchiveTouchedRef = useRef(false);
  const [selectedDownloadPath, setSelectedDownloadPath] = useState("");
  const [downloadDirectorySuggestions, setDownloadDirectorySuggestions] =
    useState<DownloadLocation[]>([]);
  const [automaticExtractionEnabled, setAutomaticExtractionEnabled] =
    useState(true);
  const [
    deleteArchiveFilesAfterExtraction,
    setDeleteArchiveFilesAfterExtraction,
  ] = useState(false);
  const [selectedDownloader, setSelectedDownloader] = useState<string>();
  const [hasActiveDownload, setHasActiveDownload] = useState(false);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const { features } = useFeature();
  const userPreferences = useUserPreferences();

  const availableDownloaderOptions = useMemo(() => {
    return getDownloaderAvailabilityOptions(
      option,
      userPreferences,
      features
    ).filter((downloaderOption) => downloaderOption.isAvailable);
  }, [features, option, userPreferences]);

  const downloaderItems = useMemo(() => {
    return availableDownloaderOptions.map((downloaderOption) => ({
      value: String(downloaderOption.downloader),
      label: (
        <span className="download-game-modal__downloader-option-label">
          <span className="download-game-modal__downloader-option-slot download-game-modal__downloader-option-slot--left">
            {downloaderOption.downloader === Downloader.Hydra && (
              <StarIcon
                size={14}
                weight="fill"
                aria-hidden="true"
                className="download-game-modal__downloader-option-icon"
              />
            )}
          </span>
          <span className="download-game-modal__downloader-option-name">
            {DOWNLOADER_NAME[downloaderOption.downloader]}
          </span>
          <span className="download-game-modal__downloader-option-slot download-game-modal__downloader-option-slot--right">
            {selectedDownloader === String(downloaderOption.downloader) && (
              <CheckCircle
                size={16}
                weight="fill"
                aria-hidden="true"
                className="download-game-modal__downloader-option-checkmark"
              />
            )}
          </span>
        </span>
      ),
    })) satisfies Array<TabsItem<string>>;
  }, [availableDownloaderOptions, selectedDownloader]);

  const getDefaultDownloader = useCallback(
    (availableDownloaders: Downloader[]) => {
      if (availableDownloaders.length === 0) return null;

      if (availableDownloaders.includes(Downloader.RealDebrid)) {
        return Downloader.RealDebrid;
      }

      if (availableDownloaders.includes(Downloader.Premiumize)) {
        return Downloader.Premiumize;
      }

      if (availableDownloaders.includes(Downloader.AllDebrid)) {
        return Downloader.AllDebrid;
      }

      if (availableDownloaders.includes(Downloader.TorBox)) {
        return Downloader.TorBox;
      }

      return availableDownloaders[0];
    },
    []
  );

  useEffect(() => {
    const availableDownloaders = availableDownloaderOptions.map(
      (downloaderOption) => downloaderOption.downloader
    );
    const defaultDownloader = getDefaultDownloader(availableDownloaders);
    const availableDownloaderValues = new Set(
      availableDownloaders.map((downloader) => String(downloader))
    );

    setSelectedDownloader((currentSelectedDownloader) => {
      if (
        currentSelectedDownloader &&
        availableDownloaderValues.has(currentSelectedDownloader)
      ) {
        return currentSelectedDownloader;
      }

      return defaultDownloader != null ? String(defaultDownloader) : undefined;
    });
  }, [availableDownloaderOptions, getDefaultDownloader]);

  useEffect(() => {
    if (!visible || !IS_DESKTOP) {
      setHasActiveDownload(false);
      return;
    }

    let cancelled = false;

    const refreshActiveDownloadState = async () => {
      const library = await globalThis.window.electron.getLibrary();

      if (cancelled) return;

      setHasActiveDownload(hasActiveLibraryDownload(library));
    };

    void refreshActiveDownloadState();

    const unsubscribe = globalThis.window.electron.onDownloadsUpdated(() => {
      void refreshActiveDownloadState();
    });

    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [visible]);

  useEffect(() => {
    if (!visible || !IS_DESKTOP) {
      downloadPathTouchedRef.current = false;
      automaticExtractionTouchedRef.current = false;
      deleteArchiveTouchedRef.current = false;
      setSelectedDownloadPath("");
      setDownloadDirectorySuggestions([]);
      setSelectedDownloader(undefined);
      setAutomaticExtractionEnabled(true);
      setDeleteArchiveFilesAfterExtraction(false);
      setIsSubmitting(false);
      return;
    }

    let cancelled = false;

    const buildDownloadDirectorySuggestions = async () => {
      const { defaultPath, locations } =
        await listDownloadLocations(userPreferences);

      if (cancelled) return;

      if (!downloadPathTouchedRef.current) {
        setSelectedDownloadPath(defaultPath);
      }

      setDownloadDirectorySuggestions((current) => [
        ...locations,
        // Pasta escolhida na hora continua na lista.
        ...current.filter(
          ({ path }) =>
            path === customPathRef.current &&
            !locations.some((location) => location.path === path)
        ),
      ]);

      if (!automaticExtractionTouchedRef.current) {
        setAutomaticExtractionEnabled(
          userPreferences?.extractFilesByDefault ?? true
        );
      }

      if (!deleteArchiveTouchedRef.current) {
        setDeleteArchiveFilesAfterExtraction(
          userPreferences?.deleteArchiveFilesAfterExtractionByDefault ?? false
        );
      }
    };

    void buildDownloadDirectorySuggestions();

    return () => {
      cancelled = true;
    };
  }, [userPreferences, visible]);

  const handleSelectDownloadPath = useCallback((path: string) => {
    downloadPathTouchedRef.current = true;
    setSelectedDownloadPath(path);
  }, []);

  const handleChooseFolder = useCallback(async () => {
    const { filePaths } = await globalThis.window.electron.showOpenDialog({
      properties: ["openDirectory"],
      defaultPath: selectedDownloadPath || undefined,
    });
    const folder = filePaths?.[0];
    if (!folder) return;

    const location = await getDownloadLocation(folder);
    customPathRef.current = folder;
    setDownloadDirectorySuggestions((current) =>
      current.some(({ path }) => path === folder)
        ? current
        : [...current, location]
    );
    handleSelectDownloadPath(folder);
  }, [handleSelectDownloadPath, selectedDownloadPath]);

  const handleAutomaticExtractionChange = useCallback((checked: boolean) => {
    automaticExtractionTouchedRef.current = true;
    setAutomaticExtractionEnabled(checked);
  }, []);

  const handleDeleteArchiveFilesAfterExtractionChange = useCallback(
    (checked: boolean) => {
      deleteArchiveTouchedRef.current = true;
      setDeleteArchiveFilesAfterExtraction(checked);
    },
    []
  );

  const resolvedDownloader = useMemo(() => {
    if (!selectedDownloader) return null;

    return Number(selectedDownloader) as Downloader;
  }, [selectedDownloader]);

  const selectedDownloaderOption = useMemo(() => {
    if (resolvedDownloader == null) return null;

    return (
      availableDownloaderOptions.find(
        (downloaderOption) => downloaderOption.downloader === resolvedDownloader
      ) ?? null
    );
  }, [availableDownloaderOptions, resolvedDownloader]);

  const selectedUri = selectedDownloaderOption?.availableUri ?? null;
  const hasAvailableDownloader = availableDownloaderOptions.length > 0;

  const selectedLocation = downloadDirectorySuggestions.find(
    ({ path }) => path === selectedDownloadPath
  );
  const downloadSize = parseBytes(option.fileSize) ?? 0;
  const isSpaceShort =
    !!selectedLocation?.totalBytes && selectedLocation.freeBytes < downloadSize;

  const isSubmitDisabled =
    isSubmitting ||
    !selectedDownloadPath ||
    resolvedDownloader == null ||
    !selectedUri;

  // Tudo já vem preenchido: o foco começa no botão que baixa.
  useEffect(() => {
    if (isSubmitDisabled || hasInitialFocusRef.current) return;
    hasInitialFocusRef.current = !!setFocus(DOWNLOAD_GAME_START_ID);
  }, [isSubmitDisabled, setFocus]);

  const handleStartDownload = async () => {
    if (
      !IS_DESKTOP ||
      !selectedDownloadPath ||
      resolvedDownloader == null ||
      !selectedUri
    ) {
      return;
    }

    const payload = {
      objectId: game.objectId,
      title: game.title,
      shop: game.shop,
      uri: selectedUri,
      downloadPath: selectedDownloadPath,
      downloader: resolvedDownloader,
      automaticallyExtract: automaticExtractionEnabled,
      automaticallyDeleteArchiveFiles: deleteArchiveFilesAfterExtraction,
      fileSize: option.fileSize,
    } as const;

    setIsSubmitting(true);
    let shouldQueue = hasActiveDownload;

    try {
      const library = await globalThis.window.electron.getLibrary();
      shouldQueue = hasActiveLibraryDownload(library);

      const response = shouldQueue
        ? await globalThis.window.electron.addGameToQueue(payload)
        : await globalThis.window.electron.startGameDownload(payload);

      if (response.ok) {
        showSuccessToast(
          shouldQueue ? l("Download na fila") : l("O download começou"),
          { fallbackVisual: "downloads", message: game.title }
        );
        onClose();
        return;
      }

      showErrorToast(l("O download falhou"), {
        fallbackVisual: "downloads",
        color: "var(--error)",
        message:
          response.error ??
          l(
            "A Medusa não conseguiu começar este download. Tente de novo daqui a pouco."
          ),
      });

      console.error("download-game-modal failed to submit download", {
        action: shouldQueue ? "queue" : "start",
        error: response.error,
        game,
        option,
        downloader: resolvedDownloader,
        downloadPath: selectedDownloadPath,
        uri: selectedUri,
      });
    } catch (error) {
      const message =
        error instanceof Error && error.message
          ? error.message
          : l(
              "A Medusa não conseguiu começar este download. Tente de novo daqui a pouco."
            );
      showErrorToast(l("O download falhou"), {
        fallbackVisual: "downloads",
        color: "var(--error)",
        message,
      });

      console.error("download-game-modal failed to submit download", {
        action: hasActiveDownload ? "queue" : "start",
        error,
        game,
        option,
        downloader: resolvedDownloader,
        downloadPath: selectedDownloadPath,
        uri: selectedUri,
      });
    } finally {
      setIsSubmitting(false);
    }
  };

  const { headline, edition, detail, size, date } = describeVersion(
    option,
    game.title
  );

  return (
    <HorizontalFocusGroup asChild>
      <div className="download-setup">
        <VerticalFocusGroup asChild>
          <div className="download-setup__summary">
            <strong className="download-setup__version">{headline}</strong>
            <p>{[edition, detail].filter(Boolean).join(" · ")}</p>
            <dl>
              <dt>{l("Fonte")}</dt>
              <dd>{option.downloadSourceName}</dd>
              {size && (
                <>
                  <dt>{l("Tamanho")}</dt>
                  <dd>
                    {size.value} {size.unit}
                  </dd>
                </>
              )}
              {date && (
                <>
                  <dt>{l("Data")}</dt>
                  <dd>{date}</dd>
                </>
              )}
            </dl>
            <Button
              focusId={DOWNLOAD_GAME_START_ID}
              icon={<DownloadSimpleIcon size={20} />}
              loading={isSubmitting}
              disabled={isSubmitDisabled}
              onClick={handleStartDownload}
            >
              {hasActiveDownload ? l("Colocar na fila") : l("Baixar")}
            </Button>
          </div>
        </VerticalFocusGroup>

        <VerticalFocusGroup asChild>
          <div className="download-setup__settings">
            <section>
              <h5>{l("Onde baixar")}</h5>
              <GridFocusGroup className="download-game-modal__directory-disks">
                {downloadDirectorySuggestions.map((directory) => (
                  <UserDiskItem
                    key={directory.path}
                    title={directory.title}
                    path={directory.path}
                    freeBytes={directory.freeBytes}
                    totalBytes={directory.totalBytes}
                    isSelected={selectedDownloadPath === directory.path}
                    showSelectedIndicator
                    onClick={() => handleSelectDownloadPath(directory.path)}
                    className="download-game-modal__directory-disk"
                  />
                ))}

                <FocusItem asChild>
                  <button
                    type="button"
                    className="download-game-modal__directory-other"
                    onClick={() => void handleChooseFolder()}
                  >
                    <FolderPlusIcon size={24} />
                    {l("Escolher outra pasta")}
                  </button>
                </FocusItem>
              </GridFocusGroup>

              {isSpaceShort && (
                <p className="download-game-modal__space-warning" role="status">
                  {l(
                    "Este disco tem menos espaço livre do que o tamanho do download ({{size}}).",
                    { size: option.fileSize ?? "" }
                  )}
                </p>
              )}
            </section>

            <section>
              <h5>{l("Baixar por")}</h5>
              {hasAvailableDownloader ? (
                <Tabs
                  items={downloaderItems}
                  value={selectedDownloader}
                  defaultValue={downloaderItems[0]?.value}
                  onValueChange={setSelectedDownloader}
                  variant="segmented"
                  ariaLabel={l("Formas de baixar")}
                  className="download-game-modal__downloader-tabs"
                />
              ) : (
                <p className="download-game-modal__downloader-empty">
                  {l(
                    "Nenhuma forma de baixar está disponível com os seus ajustes atuais."
                  )}
                </p>
              )}
            </section>

            <section>
              <h5>{l("Ao terminar")}</h5>
              <Checkbox
                block
                focusId={DOWNLOAD_GAME_AUTOMATIC_EXTRACT_CHECKBOX_ID}
                label={l("Extrair os arquivos")}
                checked={automaticExtractionEnabled}
                onChange={handleAutomaticExtractionChange}
              />

              <Checkbox
                block
                focusId={DOWNLOAD_GAME_DELETE_ARCHIVE_CHECKBOX_ID}
                label={l("Apagar os compactados depois de extrair")}
                checked={deleteArchiveFilesAfterExtraction}
                onChange={handleDeleteArchiveFilesAfterExtractionChange}
              />
            </section>
          </div>
        </VerticalFocusGroup>
      </div>
    </HorizontalFocusGroup>
  );
}
