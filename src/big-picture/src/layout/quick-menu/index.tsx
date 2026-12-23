import {
  BookOpenIcon,
  CompassIcon,
  DownloadSimpleIcon,
  GameControllerIcon,
  GearIcon,
  SignOutIcon,
  SquaresFourIcon,
  TrophyIcon,
} from "@phosphor-icons/react";
import { l } from "@shared/l";
import cn from "classnames";
import { createPortal } from "react-dom";
import { useLocation, useNavigate } from "react-router-dom";
import {
  FocusItem,
  FocusRegionContext,
  NavigationLayer,
  VerticalFocusGroup,
} from "../../components";
import { useNavigationScreenActions } from "../../hooks";
import { useBigPictureDownloadsStore, useShellStore } from "../../stores";
import { getBigPicturePath, normalizeBigPicturePathname } from "../navigation";
import { ProfileCard } from "./profile-card";
import "./styles.scss";

const QUICK_MENU_REGION_ID = "quick-menu";
const getItemId = (path: string) => `quick-menu-item:${path}`;

function QuickMenuPanel({ onClose }: Readonly<{ onClose: () => void }>) {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const progress = useBigPictureDownloadsStore(
    (state) => state.lastPacket?.progress
  );
  const current = normalizeBigPicturePathname(pathname);

  useNavigationScreenActions({
    press: { b: onClose, start: onClose },
  });

  const items = [
    { path: "/", label: l("Jogos"), icon: GameControllerIcon },
    { path: "/library", label: l("Biblioteca"), icon: BookOpenIcon },
    {
      path: "/achievements-stats",
      label: l("Conquistas"),
      icon: TrophyIcon,
    },
    {
      path: "/downloads",
      label: l("Downloads"),
      icon: DownloadSimpleIcon,
      note:
        progress == null ? undefined : `${Math.floor((progress || 0) * 100)}%`,
    },
    { path: "/catalogue", label: l("Catálogo"), icon: SquaresFourIcon },
    { path: "/discover", label: l("Descobertas"), icon: CompassIcon },
    { path: "/settings", label: l("Ajustes"), icon: GearIcon },
  ];
  const initialPath = items.some((item) => item.path === current)
    ? current
    : "/";

  const open = (path: string) => {
    onClose();
    if (path !== current) navigate(getBigPicturePath(path));
  };

  return (
    <div className="quick-menu">
      <button
        type="button"
        className="quick-menu__backdrop"
        aria-label={l("Fechar o menu")}
        tabIndex={-1}
        onClick={onClose}
      />

      <NavigationLayer
        rootRegionId={QUICK_MENU_REGION_ID}
        initialFocusId={getItemId(initialPath)}
      >
        <VerticalFocusGroup regionId={QUICK_MENU_REGION_ID} asChild>
          <aside className="quick-menu__panel" aria-label={l("Menu")}>
            <ProfileCard />

            {items.map((item) => (
              <FocusItem key={item.path} id={getItemId(item.path)} asChild>
                <button
                  type="button"
                  className={cn("quick-menu__item", {
                    "quick-menu__item--current": item.path === current,
                  })}
                  onClick={() => open(item.path)}
                >
                  <item.icon />
                  {item.label}
                  {item.note && <small>{item.note}</small>}
                </button>
              </FocusItem>
            ))}

            <FocusItem id="quick-menu-exit" asChild>
              <button
                type="button"
                className="quick-menu__item quick-menu__item--exit"
                onClick={() => globalThis.close()}
              >
                <SignOutIcon />
                {l("Sair do Big Picture")}
              </button>
            </FocusItem>
          </aside>
        </VerticalFocusGroup>
      </NavigationLayer>
    </div>
  );
}

/** Menu rápido (☰): todas as telas do Big Picture. */
export function QuickMenu() {
  const isOpen = useShellStore((state) => state.isMenuOpen);
  const setMenuOpen = useShellStore((state) => state.setMenuOpen);

  if (!isOpen) return null;

  return createPortal(
    <FocusRegionContext.Provider value={null}>
      <QuickMenuPanel onClose={() => setMenuOpen(false)} />
    </FocusRegionContext.Provider>,
    document.getElementById("big-picture") ?? document.body
  );
}
