import { l } from "@shared/l";
import type { LibraryGame, ShopAssets } from "@types";
import {
  BookmarkSimpleIcon,
  DownloadSimpleIcon,
  ExportIcon,
  FileIcon,
  GearIcon,
  HeartIcon,
  PlayIcon,
  TrashIcon,
  TrophyIcon,
  XCircleIcon,
} from "@phosphor-icons/react";

import { getGameActionKind, getGameActionLabel } from "../../../helpers";
import type { ContextMenuItem } from "../../common";

export interface LibraryGameContextMenuHandlers {
  onLaunchOrDownload: (game: LibraryGame) => void | Promise<void>;
  onLocateExecutable?: (game: LibraryGame) => void | Promise<void>;
  onToggleFavorite: (game: LibraryGame) => void | Promise<void>;
  onViewAchievements?: (game: LibraryGame) => void;
  onShare?: (game: LibraryGame) => void;
  onOptions?: (game: LibraryGame) => void;
  onUninstall?: (game: LibraryGame) => void;
  onRemoveFromLibrary?: (game: LibraryGame) => void;
}

export function buildLibraryGameContextMenuItems(
  game: LibraryGame,
  handlers: LibraryGameContextMenuHandlers,
  isFavoriteLoading: boolean
): ContextMenuItem[] {
  const {
    onLaunchOrDownload,
    onLocateExecutable,
    onToggleFavorite,
    onViewAchievements,
    onShare,
    onOptions,
    onUninstall,
    onRemoveFromLibrary,
  } = handlers;

  const actionKind = getGameActionKind(game);
  const nextItems: ContextMenuItem[] = [
    {
      id: "launch-or-download",
      label: getGameActionLabel(actionKind, game.download),
      icon:
        actionKind === "play" ? (
          <PlayIcon size={18} weight="fill" />
        ) : actionKind === "locate" ? (
          <FileIcon size={18} />
        ) : (
          <DownloadSimpleIcon size={18} />
        ),
      restoreFocusOnClose: actionKind !== "download",
      onSelect: () => onLaunchOrDownload(game),
    },
    {
      id: "favorite",
      label: game.favorite
        ? l("Tirar dos favoritos")
        : l("Adicionar aos favoritos"),
      icon: <HeartIcon size={18} weight={game.favorite ? "fill" : "regular"} />,
      disabled: isFavoriteLoading,
      onSelect: () => onToggleFavorite(game),
    },
  ];

  if (onLocateExecutable && actionKind !== "locate") {
    nextItems.splice(1, 0, {
      id: "locate-executable",
      label: game.executablePath ? l("Trocar o .exe") : l("Escolher o .exe"),
      icon: <FileIcon size={18} />,
      onSelect: () => onLocateExecutable(game),
    });
  }

  if (onViewAchievements) {
    nextItems.push({
      id: "view-achievements",
      label: l("Ver conquistas"),
      icon: <TrophyIcon size={18} />,
      onSelect: () => onViewAchievements(game),
    });
  }

  if (onShare) {
    nextItems.push({
      id: "share",
      label: l("Abrir na loja da Steam"),
      icon: <ExportIcon size={18} />,
      onSelect: () => onShare(game),
    });
  }

  if (onOptions) {
    nextItems.push({
      id: "options",
      label: l("Opções"),
      icon: <GearIcon size={18} />,
      onSelect: () => onOptions(game),
    });
  }

  if (onUninstall && game.download?.downloadPath) {
    nextItems.push({
      id: "uninstall",
      label: l("Apagar arquivos baixados"),
      icon: <TrashIcon size={18} />,
      danger: true,
      restoreFocusOnClose: false,
      onSelect: () => onUninstall(game),
    });
  }

  if (onRemoveFromLibrary) {
    nextItems.push({
      id: "remove-from-library",
      label: l("Remover da biblioteca"),
      icon: <XCircleIcon size={18} />,
      danger: true,
      restoreFocusOnClose: false,
      onSelect: () => onRemoveFromLibrary(game),
    });
  }

  return nextItems;
}

export interface BuildCatalogGameContextMenuItemsArgs {
  canAddToLibrary: boolean;
  isAddingToLibrary: boolean;
  onOpenDownloadOptions: () => void;
  onAddToLibrary: () => void | Promise<void>;
  onViewAchievements: () => void;
  onShare: () => void;
}

export function buildCatalogGameContextMenuItems(
  _catalogGame: ShopAssets,
  args: BuildCatalogGameContextMenuItemsArgs
): ContextMenuItem[] {
  const {
    canAddToLibrary,
    isAddingToLibrary,
    onOpenDownloadOptions,
    onAddToLibrary,
    onViewAchievements,
    onShare,
  } = args;

  const nextItems: ContextMenuItem[] = [];

  if (canAddToLibrary) {
    nextItems.push({
      id: "download-options",
      label: l("Opções de download"),
      icon: <DownloadSimpleIcon aria-hidden size={18} weight="regular" />,
      restoreFocusOnClose: false,
      onSelect: onOpenDownloadOptions,
    });

    nextItems.push({
      id: "add-to-library",
      label: l("Adicionar à biblioteca"),
      icon: <BookmarkSimpleIcon aria-hidden size={18} weight="regular" />,
      disabled: isAddingToLibrary,
      restoreFocusOnClose: false,
      onSelect: onAddToLibrary,
    });
  }

  nextItems.push(
    {
      id: "view-achievements",
      label: l("Ver conquistas"),
      icon: <TrophyIcon aria-hidden size={18} />,
      onSelect: onViewAchievements,
    },
    {
      id: "share",
      label: l("Abrir na loja da Steam"),
      icon: <ExportIcon aria-hidden size={18} />,
      onSelect: onShare,
    }
  );

  return nextItems;
}
