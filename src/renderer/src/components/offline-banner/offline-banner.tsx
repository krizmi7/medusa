import { useTranslation } from "react-i18next";
import { CloudOfflineIcon } from "@renderer/components/icons";
import { useConnectivity } from "@renderer/hooks/use-connectivity";
import "./offline-banner.scss";
import { l } from "@shared/l";

/** Faixa discreta exibida só sem internet: explica o modo local, sem tom de erro. */
export function OfflineBanner() {
  const online = useConnectivity();
  useTranslation(); // redesenha ao trocar de idioma
  if (online) return null;

  return (
    <div className="offline-banner" role="status">
      <CloudOfflineIcon size={14} />
      <span>
        <strong>{l("Modo local")}</strong>{" "}
        {l("— sem internet. Biblioteca, jogos, perfil e conquistas continuam funcionando; os saves serão sincronizados com o Drive quando a conexão voltar.")}
      </span>
    </div>
  );
}
