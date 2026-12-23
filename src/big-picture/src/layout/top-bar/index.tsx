import { UserIcon } from "@phosphor-icons/react";
import { l } from "@shared/l";
import cn from "classnames";
import { useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { FocusItem, HorizontalFocusGroup } from "../../components";
import { resolveImageSource } from "../../helpers";
import { useButtonGlyphs, useClock, useUserDetails } from "../../hooks";
import {
  BIG_PICTURE_HEADER_REGION_ID,
  BIG_PICTURE_TABS,
  getBigPicturePath,
  getBigPictureTabFocusId,
  getBigPictureTabFromPathname,
} from "../navigation";
import "./styles.scss";

/** Verdadeiro quando o conteúdo da tela rolou para baixo do topo. */
function useIsContentUnderTopBar(pathname: string) {
  const [isUnder, setIsUnder] = useState(false);

  useEffect(() => {
    setIsUnder(false);

    const onScroll = (event: Event) => {
      const scroller = event.target;
      if (
        !(scroller instanceof HTMLElement) ||
        !scroller.closest(".big-picture__content") ||
        scroller.getBoundingClientRect().top > 0
      ) {
        return;
      }

      setIsUnder(scroller.scrollTop > 8);
    };

    // "scroll" não sobe pela página: só a fase de captura vê o de cada tela.
    document.addEventListener("scroll", onScroll, true);
    return () => document.removeEventListener("scroll", onScroll, true);
  }, [pathname]);

  return isUnder;
}

export function TopBar() {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const { glyphs } = useButtonGlyphs();
  const { userDetails } = useUserDetails();
  const time = useClock();
  const isSolid = useIsContentUnderTopBar(pathname);
  const activeTab = getBigPictureTabFromPathname(pathname);
  const avatar = resolveImageSource(userDetails?.profileImageUrl);

  return (
    <header className="top-bar" data-solid={isSolid || undefined}>
      <HorizontalFocusGroup regionId={BIG_PICTURE_HEADER_REGION_ID} asChild>
        <nav className="top-bar__tabs" aria-label={l("Principal")}>
          <kbd className="top-bar__key">{glyphs.lb}</kbd>

          {BIG_PICTURE_TABS.map((tab) => (
            <FocusItem
              key={tab.key}
              id={getBigPictureTabFocusId(tab.key)}
              asChild
            >
              <button
                type="button"
                className={cn("top-bar__tab", {
                  "top-bar__tab--active": tab.key === activeTab,
                })}
                aria-current={tab.key === activeTab ? "page" : undefined}
                onClick={() => navigate(getBigPicturePath(tab.path))}
              >
                {l(tab.label)}
              </button>
            </FocusItem>
          ))}

          <kbd className="top-bar__key">{glyphs.rb}</kbd>
        </nav>
      </HorizontalFocusGroup>

      <div className="top-bar__status">
        <span>{time}</span>
        <span className="top-bar__avatar" title={userDetails?.displayName}>
          {avatar ? (
            <img src={avatar} alt={userDetails?.displayName ?? ""} />
          ) : (
            <UserIcon weight="fill" />
          )}
        </span>
      </div>
    </header>
  );
}
