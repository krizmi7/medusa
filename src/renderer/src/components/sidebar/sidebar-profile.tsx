import { useCallback, useEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { ChevronDownIcon, PersonIcon, VideoIcon, ZapIcon } from "@renderer/components/icons";
import cn from "classnames";

import { useLiteModeSwitch } from "@renderer/hooks";
import { l } from "@shared/l";

interface ProfileSummary {
  nickname: string;
  avatar: string | null;
}

/** Evento disparado quando o perfil muda (salvar, baixar do Drive). */
export const PROFILE_UPDATED_EVENT = "libre-profile-updated";

/**
 * Perfil local na barra superior: avatar + nickname + seta. Abre um menu com o perfil e os modos
 * de exibição (Big Picture e Modo Lite), que antes ocupavam ícones soltos na barra.
 */
export function ProfileMenu() {
  const navigate = useNavigate();
  const location = useLocation();
  const { switchLiteMode, switching: liteSwitching } = useLiteModeSwitch();
  const [profile, setProfile] = useState<ProfileSummary | null>(null);
  const [avatarFailed, setAvatarFailed] = useState(false);
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  const load = useCallback(() => {
    window.electron.hydraApi
      .get<ProfileSummary>("/local/profile")
      .then((data) => {
        setProfile(data);
        setAvatarFailed(false);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    load();
    window.addEventListener(PROFILE_UPDATED_EVENT, load);
    // O perfil pode ser baixado do Drive em segundo plano ao abrir o launcher.
    const timer = setTimeout(load, 60_000);
    return () => {
      window.removeEventListener(PROFILE_UPDATED_EVENT, load);
      clearTimeout(timer);
    };
  }, [load]);

  // Fecha ao trocar de página, ao clicar fora e com Esc.
  useEffect(() => setOpen(false), [location.pathname]);

  useEffect(() => {
    if (!open) return;
    const onPointer = (event: MouseEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const active = location.pathname === "/profile";
  const name = profile?.nickname ?? l("Perfil");

  return (
    <div className="profile-menu" ref={rootRef}>
      <button
        type="button"
        className={cn("sidebar-profile", {
          "sidebar-profile--active": active,
          "sidebar-profile--open": open,
        })}
        onClick={() => setOpen((value) => !value)}
        title={name}
        aria-haspopup="menu"
        aria-expanded={open}
      >
        <span className="sidebar-profile__avatar">
          {profile?.avatar && !avatarFailed ? (
            <img src={profile.avatar} alt="" onError={() => setAvatarFailed(true)} />
          ) : (
            <PersonIcon size={16} />
          )}
        </span>
        <span className="sidebar-profile__info">
          <span className="sidebar-profile__name">{name}</span>
        </span>
        <ChevronDownIcon size={14} className="sidebar-profile__chevron" />
      </button>

      {open && (
        <div className="profile-menu__panel" role="menu">
          <button
            type="button"
            role="menuitem"
            className="profile-menu__item"
            onClick={() => {
              setOpen(false);
              navigate("/profile");
            }}
          >
            <PersonIcon size={16} />
            <span>{l("Ver perfil")}</span>
          </button>
          <span className="profile-menu__separator" aria-hidden="true" />
          <button
            type="button"
            role="menuitem"
            className="profile-menu__item"
            onClick={() => {
              setOpen(false);
              window.electron.openBigPictureWindow();
            }}
          >
            <VideoIcon size={16} />
            <span>Big Picture</span>
            <small>beta</small>
          </button>
          <button
            type="button"
            role="menuitem"
            className="profile-menu__item"
            disabled={liteSwitching}
            title={l("Reinicia numa janela compacta e leve")}
            onClick={() => {
              setOpen(false);
              void switchLiteMode(true);
            }}
          >
            <ZapIcon size={16} />
            <span>{l("Modo Lite")}</span>
          </button>
        </div>
      )}
    </div>
  );
}
