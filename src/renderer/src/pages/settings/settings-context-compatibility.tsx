import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { GAMEMODE_SITE_URL, MANGOHUD_SITE_URL } from "@shared";

import {
  Button,
  CheckboxField,
  Link,
  ProtonPathPicker,
} from "@renderer/components";
import { settingsContext } from "@renderer/context";
import { useAppSelector } from "@renderer/hooks";
import type { ProtonVersion } from "@types";
import { DesktopDownloadIcon, LinkExternalIcon } from "@renderer/components/icons";
import { logger } from "@renderer/logger";
import { Tooltip } from "react-tooltip";

import { SettingsModDll } from "./settings-mod-dll";
import "./settings-behavior.scss";
import "./settings-general.scss";
import { l } from "@shared/l";

export function SettingsContextCompatibility() {
  const { t } = useTranslation("settings");
  const { t: tGameDetails } = useTranslation("game_details");
  const { updateUserPreferences } = useContext(settingsContext);
  const shouldShowCommonRedist = window.electron.platform === "win32";

  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );

  const [canInstallCommonRedist, setCanInstallCommonRedist] = useState(false);
  const [installingCommonRedist, setInstallingCommonRedist] = useState(false);
  const [redistStatus, setRedistStatus] = useState<{
    tone: "info" | "ok" | "error";
    text: string;
  } | null>(null);
  const [protonVersions, setProtonVersions] = useState<ProtonVersion[]>([]);
  const [protonVersionsLoaded, setProtonVersionsLoaded] = useState(false);
  const [selectedDefaultProtonPath, setSelectedDefaultProtonPath] =
    useState("");

  const [autoRunMangohud, setAutoRunMangohud] = useState(false);
  const [autoRunGamemode, setAutoRunGamemode] = useState(false);
  const [gamemodeAvailable, setGamemodeAvailable] = useState(false);
  const [mangohudAvailable, setMangohudAvailable] = useState(false);

  useEffect(() => {
    if (!shouldShowCommonRedist) return;

    window.electron.canInstallCommonRedist().then((canInstall) => {
      setCanInstallCommonRedist(canInstall);
    });

    const interval = setInterval(() => {
      window.electron.canInstallCommonRedist().then((canInstall) => {
        setCanInstallCommonRedist(canInstall);
      });
    }, 1000 * 5);

    return () => {
      clearInterval(interval);
    };
  }, [shouldShowCommonRedist]);

  useEffect(() => {
    if (!shouldShowCommonRedist) return;

    const unlisten = window.electron.onCommonRedistProgress(
      ({ log, complete, error, missing }) => {
        if (error) {
          setInstallingCommonRedist(false);
          setRedistStatus({ tone: "error", text: error });
          return;
        }
        if (complete) {
          setInstallingCommonRedist(false);
          setRedistStatus(
            missing?.length
              ? {
                  tone: "error",
                  text: l("Instalação concluída, mas o Windows ainda não mostra: {{lista}}. Reinicie o PC e tente de novo se algum jogo reclamar.", { lista: missing.join(", ") }),
                }
              : { tone: "ok", text: l("Componentes baixados e instalados.") }
          );
          window.electron.canInstallCommonRedist().then(setCanInstallCommonRedist);
          return;
        }
        if (log) setRedistStatus({ tone: "info", text: log });
      }
    );

    return () => unlisten();
  }, [shouldShowCommonRedist]);

  useEffect(() => {
    if (!userPreferences) return;

    setSelectedDefaultProtonPath(userPreferences.defaultProtonPath ?? "");
    setAutoRunMangohud(userPreferences.autoRunMangohud ?? false);
    setAutoRunGamemode(userPreferences.autoRunGamemode ?? false);
  }, [userPreferences]);

  useEffect(() => {
    if (window.electron.platform !== "linux") {
      setGamemodeAvailable(false);
      setMangohudAvailable(false);
      return;
    }

    window.electron
      .isGamemodeAvailable()
      .then(setGamemodeAvailable)
      .catch(() => setGamemodeAvailable(false));

    window.electron
      .isMangohudAvailable()
      .then(setMangohudAvailable)
      .catch(() => setMangohudAvailable(false));
  }, []);

  useEffect(() => {
    if (window.electron.platform !== "linux") return;

    window.electron
      .getInstalledProtonVersions()
      .then(setProtonVersions)
      .catch(() => setProtonVersions([]))
      .finally(() => setProtonVersionsLoaded(true));
  }, []);

  useEffect(() => {
    if (!protonVersionsLoaded || !selectedDefaultProtonPath) return;

    const hasSelectedVersion = protonVersions.some(
      (version) => version.path === selectedDefaultProtonPath
    );

    if (!hasSelectedVersion) {
      setSelectedDefaultProtonPath("");
    }
  }, [protonVersions, protonVersionsLoaded, selectedDefaultProtonPath]);

  const protonVersionAutoLabel = t("proton_version_auto", {
    ns: ["settings", "game_details"],
  });

  const protonSourceUmuDefault = t("proton_source_umu_default", {
    ns: ["settings", "game_details"],
  });

  const protonSourceSteam = t("proton_source_steam", {
    ns: ["settings", "game_details"],
  });

  const protonSourceCompatibilityTools = t(
    "proton_source_compatibility_tools",
    {
      ns: ["settings", "game_details"],
    }
  );

  const handleInstallCommonRedist = async () => {
    setInstallingCommonRedist(true);
    setRedistStatus({
      tone: "info",
      text: canInstallCommonRedist ? l("Preparando a instalação…") : l("Baixando os componentes…"),
    });
    try {
      await window.electron.installCommonRedist();
    } catch (err) {
      logger.error(err);
      setInstallingCommonRedist(false);
      setRedistStatus({ tone: "error", text: l("Não foi possível iniciar a instalação.") });
    }
  };

  return (
    <div className="settings-context-panel settings-context-compatibility">
      {window.electron.platform === "linux" && (
        <div className="settings-context-panel__group">
          <div className="settings-context-compatibility__stack">
            <div className="settings-behavior__proton-section settings-context-compatibility__section">
              <p className="settings-behavior__proton-description">
                {t("default_proton_version_description")}
              </p>

              <ProtonPathPicker
                versions={protonVersions}
                selectedPath={selectedDefaultProtonPath}
                onChange={(value) => {
                  setSelectedDefaultProtonPath(value);
                  updateUserPreferences({ defaultProtonPath: value || null });
                }}
                radioName="default-proton-version"
                autoLabel={protonVersionAutoLabel}
                autoSourceDescription={protonSourceUmuDefault}
                steamSourceDescription={protonSourceSteam}
                compatibilityToolsSourceDescription={
                  protonSourceCompatibilityTools
                }
              />
            </div>

            <div className="settings-context-compatibility__section settings-context-compatibility__global-toggles">
              <h3 className="settings-behavior__proton-title">
                {t("behavior")}
              </h3>

              <div className="settings-behavior__gamemode-toggle">
                <CheckboxField
                  label={
                    <span
                      className={`settings-behavior__gamemode-label ${
                        !gamemodeAvailable
                          ? "settings-behavior__gamemode-label--disabled"
                          : ""
                      }`}
                      data-tooltip-id={
                        !gamemodeAvailable
                          ? "settings-gamemode-unavailable-tooltip"
                          : undefined
                      }
                      data-tooltip-content={
                        !gamemodeAvailable
                          ? tGameDetails("gamemode_not_available_tooltip", {
                              defaultValue:
                                "GameMode is not available in your PATH",
                            })
                          : undefined
                      }
                    >
                      <span>{tGameDetails("run_with_gamemode_prefix")}</span>
                      <Link
                        to={GAMEMODE_SITE_URL}
                        className="settings-behavior__gamemode-link"
                      >
                        GameMode
                        <LinkExternalIcon />
                      </Link>
                    </span>
                  }
                  checked={autoRunGamemode}
                  disabled={!gamemodeAvailable}
                  onChange={() =>
                    setAutoRunGamemode((previousValue) => {
                      const nextValue = !previousValue;
                      updateUserPreferences({ autoRunGamemode: nextValue });
                      return nextValue;
                    })
                  }
                />

                {!gamemodeAvailable && (
                  <Tooltip id="settings-gamemode-unavailable-tooltip" />
                )}
              </div>

              <div className="settings-behavior__mangohud-toggle">
                <CheckboxField
                  label={
                    <span
                      className={`settings-behavior__mangohud-label ${
                        !mangohudAvailable
                          ? "settings-behavior__mangohud-label--disabled"
                          : ""
                      }`}
                      data-tooltip-id={
                        !mangohudAvailable
                          ? "settings-mangohud-unavailable-tooltip"
                          : undefined
                      }
                      data-tooltip-content={
                        !mangohudAvailable
                          ? tGameDetails("mangohud_not_available_tooltip", {
                              defaultValue:
                                "MangoHud is not available in your PATH",
                            })
                          : undefined
                      }
                    >
                      <span>{tGameDetails("run_with_mangohud_prefix")}</span>
                      <Link
                        to={MANGOHUD_SITE_URL}
                        className="settings-behavior__mangohud-link"
                      >
                        MangoHud
                        <LinkExternalIcon />
                      </Link>
                    </span>
                  }
                  checked={autoRunMangohud}
                  disabled={!mangohudAvailable}
                  onChange={() =>
                    setAutoRunMangohud((previousValue) => {
                      const nextValue = !previousValue;
                      updateUserPreferences({ autoRunMangohud: nextValue });
                      return nextValue;
                    })
                  }
                />

                {!mangohudAvailable && (
                  <Tooltip id="settings-mangohud-unavailable-tooltip" />
                )}
              </div>
            </div>
          </div>
        </div>
      )}

      {shouldShowCommonRedist && (
        <div className="settings-context-panel__group">
          <h3>{t("common_redist")}</h3>

          <p className="settings-general__common-redist-description">
            {t("common_redist_description")}
          </p>

          <p className="settings-general__common-redist-source">
            {l("Fonte: repositório do Hydra Launcher no GitHub")} (
            <button
              type="button"
              className="settings-general__common-redist-link"
              onClick={() =>
                window.electron.openExternal("https://github.com/hydralauncher/hydra-common-redist")
              }
            >
              hydralauncher/hydra-common-redist
            </button>
            ). {l("Créditos aos desenvolvedores do Hydra. A Medusa baixa sempre a mesma versão conferida e verifica cada arquivo (SHA-256) antes de instalar.")}
          </p>

          <Button
            onClick={handleInstallCommonRedist}
            className="settings-general__common-redist-button"
            disabled={installingCommonRedist}
          >
            <DesktopDownloadIcon />
            {installingCommonRedist
              ? l("Instalando…")
              : canInstallCommonRedist
                ? l("Instalar componentes")
                : l("Baixar e instalar componentes")}
          </Button>

          {redistStatus && (
            <p
              role="status"
              className={`settings-general__common-redist-status settings-general__common-redist-status--${redistStatus.tone}`}
            >
              {redistStatus.text}
            </p>
          )}
        </div>
      )}

      <SettingsModDll />
    </div>
  );
}
