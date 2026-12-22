import { useEffect } from "react";
import { setHeaderTitle } from "@renderer/features";
import { useAppDispatch } from "@renderer/hooks";
import { ProfileView } from "./profile-view";
import "./profile.scss";
import { l } from "@shared/l";

/** Página do perfil local (aberta pelo topo da barra lateral). */
export default function Profile() {
  const dispatch = useAppDispatch();
  useEffect(() => {
    dispatch(setHeaderTitle(l("Perfil")));
  }, [dispatch]);
  return (
    <section className="libre-profile-page">
      <ProfileView />
    </section>
  );
}
