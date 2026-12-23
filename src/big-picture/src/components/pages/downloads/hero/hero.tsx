import { l } from "@shared/l";
import { PauseIcon, PlayIcon } from "@phosphor-icons/react";
import cn from "classnames";
import type { CSSProperties, ReactNode } from "react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getOptionalItemFocusTarget } from "../../../../helpers";
import type { FocusOverrides } from "../../../../services";
import type { FocusItemActions } from "../../../../types";
import { FocusItem, HorizontalFocusGroup, Typography } from "../../../common";
import {
  DOWNLOADS_HERO_ACTIONS_REGION_ID,
  DOWNLOADS_HERO_CANCEL_BUTTON_ID,
  DOWNLOADS_HERO_PAUSE_RESUME_BUTTON_ID,
} from "../navigation";
import type {
  DownloadsHeroProgressPanelState,
  DownloadsHeroSnapshot,
  DownloadsHeroSnapshotLayer,
} from "./use-downloads-hero-visual-state";

import { StoneReveal } from "../stone-reveal/stone-reveal";
import type { StoneRevealStatus } from "../stone-reveal/draw";
import "./hero.scss";

interface DownloadsHeroProps {
  snapshot: DownloadsHeroSnapshot | null;
  backgroundLayers: DownloadsHeroSnapshotLayer[];
  getLayerEventHandlers: (layer: DownloadsHeroSnapshotLayer) => {
    onLoad: () => void;
    onError: () => void;
    onTransitionEnd: () => void;
  };
  progressPanel: DownloadsHeroProgressPanelState | null;
  speedLabel: string | null;
  status: StoneRevealStatus;
  navigationOrder?: number;
  isInteractive?: boolean;
  onPauseOrResume: () => void;
  onCancel: () => void;
  onOpenDetails: () => void;
  isMoveGrabbed?: boolean;
  isDragSource?: boolean;
  isDragging?: boolean;
  isDropActive?: boolean;
  isDropDisabled?: boolean;
  isMoveModeActive?: boolean;
  nextListFocusId?: string;
}

interface HeroActionButtonProps {
  focusId: string;
  navigationOverrides: FocusOverrides;
  focusActions?: FocusItemActions;
  variant: "primary" | "secondary" | "danger";
  icon?: ReactNode;
  label: string;
  disabled?: boolean;
  style?: CSSProperties;
  onClick?: () => void;
}

function HeroActionButton({
  focusId,
  navigationOverrides,
  focusActions,
  variant,
  icon,
  label,
  disabled = false,
  style,
  onClick,
}: Readonly<HeroActionButtonProps>) {
  return (
    <FocusItem
      id={focusId}
      actions={focusActions}
      navigationOverrides={navigationOverrides}
      asChild
    >
      <button
        type="button"
        className={cn(
          "button",
          `button--${variant}`,
          "button--large",
          disabled && "button--disabled"
        )}
        onClick={() => {
          if (disabled) return;
          onClick?.();
        }}
        aria-disabled={disabled}
        style={style}
      >
        {icon ? (
          <div className="button__icon-container--left button__icon-container">
            {icon}
          </div>
        ) : null}
        <p className="button__text">{label}</p>
      </button>
    </FocusItem>
  );
}

export function DownloadsHero({
  snapshot,
  backgroundLayers,
  getLayerEventHandlers,
  progressPanel,
  speedLabel,
  status,
  navigationOrder = 0,
  isInteractive = true,
  onPauseOrResume,
  onCancel,
  onOpenDetails,
  isMoveGrabbed = false,
  isDragSource = false,
  isDragging = false,
  isDropActive = false,
  isDropDisabled = false,
  isMoveModeActive = false,
  nextListFocusId,
}: Readonly<DownloadsHeroProps>) {
  const heroRef = useRef<HTMLElement | null>(null);
  const getScrollAnchor = useCallback(() => heroRef.current, []);
  const [shouldShowLogoFallback, setShouldShowLogoFallback] = useState(false);

  useEffect(() => {
    setShouldShowLogoFallback(false);
  }, [snapshot?.id, snapshot?.logoImageUrl]);

  const pauseResumeNavigationOverrides = useMemo<FocusOverrides>(
    () => ({
      left: { type: "block" },
      right: {
        type: "item",
        itemId: DOWNLOADS_HERO_CANCEL_BUTTON_ID,
      },
      down: getOptionalItemFocusTarget(nextListFocusId),
    }),
    [nextListFocusId]
  );

  const cancelNavigationOverrides = useMemo<FocusOverrides>(
    () => ({
      left: {
        type: "item",
        itemId: DOWNLOADS_HERO_PAUSE_RESUME_BUTTON_ID,
      },
      right: {
        type: "block",
      },
      down: getOptionalItemFocusTarget(nextListFocusId),
    }),
    [nextListFocusId]
  );

  const pauseResumeIcon =
    snapshot?.pauseOrResumeAction === "resume" ? (
      <PlayIcon size={24} weight="fill" />
    ) : (
      <PauseIcon size={24} weight="fill" />
    );
  const actionsDisabled = isMoveModeActive || !isInteractive;
  const blockedHeroActions = useMemo<FocusItemActions>(
    () => ({
      primary: "off",
      secondary: "off",
    }),
    []
  );
  const pauseHeroActions = useMemo<FocusItemActions>(
    () => ({
      primary: "auto",
      secondary: "off",
    }),
    []
  );
  const cancelHeroActions = useMemo<FocusItemActions>(
    () => ({
      primary: "auto",
      secondary: "off",
    }),
    []
  );

  return (
    <section
      ref={heroRef}
      className="downloads-hero"
      aria-label={snapshot?.title ?? l("Download atual")}
    >
      {backgroundLayers.map((layer) => {
        const layerHandlers = getLayerEventHandlers(layer);

        return (
          <div
            key={layer.key}
            className={cn(
              `downloads-hero__bg-layer downloads-hero__bg-layer--${layer.role}`,
              layer.isVisible && "downloads-hero__bg-layer--visible"
            )}
            onTransitionEnd={layerHandlers.onTransitionEnd}
          >
            <StoneReveal
              imageUrl={layer.snapshot.backgroundImageUrl}
              progress={progressPanel?.progress ?? 0}
              status={status}
              onLoad={layerHandlers.onLoad}
              onError={layerHandlers.onError}
            />
          </div>
        );
      })}

      <div className="downloads-hero__overlay" />

      <div className="downloads-hero__content" data-download-drop-target="hero">
        {snapshot ? (
          <div className="downloads-hero__active">
            <button
              type="button"
              className={cn(
                "downloads-hero__main",
                isDragSource && "downloads-hero__main--drag-source",
                isDragging && "downloads-hero__main--dragging",
                isDropActive && "downloads-hero__main--drop-active",
                isDropDisabled && "downloads-hero__main--drop-disabled",
                isMoveGrabbed && "downloads-hero__main--move-grabbed"
              )}
              onClick={() => {
                if (!isInteractive) return;
                onOpenDetails();
              }}
              data-download-drag-source={
                isDragSource && isInteractive ? "true" : undefined
              }
              data-drag-placement={
                isDragSource && isInteractive ? "hero" : undefined
              }
              data-game-id={snapshot.id}
              tabIndex={-1}
              aria-disabled={!isInteractive}
            >
              <div className="downloads-hero__logo">
                {snapshot.logoImageUrl && !shouldShowLogoFallback ? (
                  <img
                    src={snapshot.logoImageUrl}
                    alt={snapshot.title}
                    className="downloads-hero__logo-image"
                    onError={() => setShouldShowLogoFallback(true)}
                  />
                ) : (
                  <span className="downloads-hero__logo-fallback">
                    {snapshot.title}
                  </span>
                )}
              </div>

              {progressPanel && (
                <div className="downloads-hero__progress">
                  <strong className="downloads-hero__percent">
                    {Math.floor(progressPanel.progress * 100)}
                    <small>%</small>
                  </strong>
                  <div className="downloads-hero__facts">
                    <span
                      className="downloads-hero__state"
                      data-status={status}
                    >
                      {progressPanel.title}
                    </span>
                    <span>
                      {[
                        progressPanel.transferLabel,
                        status === "active" ? speedLabel : null,
                        status === "active" && progressPanel.etaLabel !== "--"
                          ? progressPanel.etaLabel
                          : null,
                      ]
                        .filter(Boolean)
                        .join("  ·  ")}
                    </span>
                  </div>
                </div>
              )}
            </button>

            <HorizontalFocusGroup
              className="downloads-hero__actions"
              regionId={DOWNLOADS_HERO_ACTIONS_REGION_ID}
              navigationOrder={navigationOrder}
              getScrollAnchor={getScrollAnchor}
            >
              <HeroActionButton
                focusId={DOWNLOADS_HERO_PAUSE_RESUME_BUTTON_ID}
                navigationOverrides={pauseResumeNavigationOverrides}
                focusActions={
                  actionsDisabled ? blockedHeroActions : pauseHeroActions
                }
                variant="primary"
                icon={pauseResumeIcon}
                label={snapshot.pauseOrResumeLabel}
                disabled={actionsDisabled || !snapshot.canPauseOrResume}
                onClick={onPauseOrResume}
              />

              <HeroActionButton
                focusId={DOWNLOADS_HERO_CANCEL_BUTTON_ID}
                navigationOverrides={cancelNavigationOverrides}
                focusActions={
                  actionsDisabled ? blockedHeroActions : cancelHeroActions
                }
                variant="danger"
                label={l("Cancelar")}
                disabled={actionsDisabled}
                onClick={onCancel}
              />
            </HorizontalFocusGroup>
          </div>
        ) : (
          <div
            className={cn(
              "downloads-hero__empty",
              isDropActive && "downloads-hero__empty--drop-active"
            )}
          >
            <div className="downloads-hero__empty-copy">
              <Typography variant="h2">
                {l("Solte aqui para começar agora")}
              </Typography>
              <Typography className="downloads-page__empty-copy">
                {l(
                  "Arraste para cá um download pausado ou da fila para ele começar."
                )}
              </Typography>
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
