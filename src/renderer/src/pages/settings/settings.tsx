import { useTranslation } from "react-i18next";
import {
  SettingsContextConsumer,
  SettingsContextProvider,
} from "@renderer/context";
import { useMemo } from "react";
import "./settings.scss";
import {
  ArchiveIcon,
  BellIcon,
  CloudIcon,
  DownloadIcon,
  GearIcon,
  InfoIcon,
  PlayIcon,
} from "@renderer/components/icons";
import { HardDrive, Wrench } from "lucide-react";
import { SettingsDrive } from "./settings-drive";
import { SettingsContextGeneral } from "./settings-context-general";
import { SettingsContextDownloads } from "./settings-context-downloads";
import { SettingsContextNotifications } from "./settings-context-notifications";
import { SettingsContextContentGameplay } from "./settings-context-content-gameplay";
import { SettingsContextIntegrations } from "./settings-context-integrations";
import { SettingsContextCompatibility } from "./settings-context-compatibility";
import { SettingsBackup } from "./settings-backup";
import { SettingsAbout } from "./settings-about";
import { l } from "@shared/l";


export default function Settings() {
  const { t } = useTranslation("settings");

  const categories = useMemo(
    () => [
      {
        id: "general" as const,
        label: t("general"),
        icon: <GearIcon size={16} />,
      },
      {
        id: "drive" as const,
        label: l("Salvar no Drive"),
        icon: <HardDrive size={16} />,
      },
      {
        id: "downloads" as const,
        label: t("downloads"),
        icon: <DownloadIcon size={16} />,
      },
      {
        id: "notifications" as const,
        label: t("notifications"),
        icon: <BellIcon size={16} />,
      },
      {
        id: "content_gameplay" as const,
        label: t("content_gameplay"),
        icon: <PlayIcon size={16} />,
      },
      {
        id: "integrations" as const,
        label: t("integrations"),
        icon: <CloudIcon size={16} />,
      },
      {
        id: "compatibility" as const,
        label: t("compatibility"),
        icon: <Wrench size={16} />,
      },
      {
        id: "backup" as const,
        label: t("backup"),
        icon: <ArchiveIcon size={16} />,
      },
      {
        id: "about" as const,
        label: t("about"),
        icon: <InfoIcon size={16} />,
      },
    ],
    [t]
  );

  return (
    <SettingsContextProvider>
      <SettingsContextConsumer>
        {({ currentCategoryId, setCurrentCategoryId, appearance }) => {
          const currentCategory =
            categories.find((category) => category.id === currentCategoryId) ??
            categories[0];
          const selectedCategoryId = currentCategory.id;

          const renderCategory = () => {
            if (selectedCategoryId === "general") {
              return <SettingsContextGeneral appearance={appearance} />;
            }

            if (selectedCategoryId === "drive") {
              return <SettingsDrive />;
            }

            if (selectedCategoryId === "downloads") {
              return <SettingsContextDownloads />;
            }

            if (selectedCategoryId === "notifications") {
              return <SettingsContextNotifications />;
            }

            if (selectedCategoryId === "content_gameplay") {
              return <SettingsContextContentGameplay />;
            }

            if (selectedCategoryId === "integrations") {
              return <SettingsContextIntegrations />;
            }

            if (selectedCategoryId === "compatibility") {
              return <SettingsContextCompatibility />;
            }

            if (selectedCategoryId === "backup") {
              return <SettingsBackup />;
            }

            if (selectedCategoryId === "about") {
              return <SettingsAbout />;
            }

            return <SettingsContextGeneral appearance={appearance} />;
          };

          return (
            <section className="settings__container">
              {/* Medusa: cabeçalho da página de configurações. */}
              <header className="settings__banner">
                <span className="settings__banner-icon">
                  <GearIcon size={22} />
                </span>
                <div className="settings__banner-text">
                  <h1>{l("Configurações")}</h1>
                  <p>{l("Personalize o Medusa do seu jeito.")}</p>
                </div>
                {/* Ornamento discreto: arcos finos concêntricos (sem ilustração). */}
                <svg
                  className="settings__banner-ornament"
                  viewBox="0 0 360 120"
                  preserveAspectRatio="xMaxYMid slice"
                  aria-hidden="true"
                  focusable="false"
                >
                  <defs>
                    <linearGradient id="settings-banner-fade" x1="0" x2="1" y1="0" y2="0">
                      <stop offset="0" stopColor="#fff" stopOpacity="0" />
                      <stop offset="0.55" stopColor="#fff" stopOpacity="0.7" />
                      <stop offset="1" stopColor="#fff" stopOpacity="1" />
                    </linearGradient>
                    <mask id="settings-banner-mask">
                      <rect width="360" height="120" fill="url(#settings-banner-fade)" />
                    </mask>
                  </defs>
                  <g mask="url(#settings-banner-mask)" fill="none" stroke="currentColor">
                    {[28, 52, 76, 100, 124, 148, 172, 196].map((radius, index) => (
                      <circle
                        key={radius}
                        cx="318"
                        cy="60"
                        r={radius}
                        strokeWidth={index === 2 ? 1.25 : 0.75}
                        strokeOpacity={index === 2 ? 0.38 : 0.2 - index * 0.015}
                      />
                    ))}
                  </g>
                  <circle cx={318 - 76 * Math.cos(Math.PI / 5)} cy={60 - 76 * Math.sin(Math.PI / 5)} r="2.5" fill="currentColor" fillOpacity="0.85" />
                </svg>
              </header>

              <div className="settings__content">
                <aside className="settings__sidebar">
                  {categories.map((category) => (
                    <button
                      key={category.id}
                      type="button"
                      className={`settings__sidebar-button ${
                        currentCategory.id === category.id
                          ? "settings__sidebar-button--active"
                          : ""
                      }`}
                      onClick={() => setCurrentCategoryId(category.id)}
                    >
                      <span className="settings__sidebar-button-icon">
                        {category.icon}
                      </span>
                      <span>{category.label}</span>
                    </button>
                  ))}
                </aside>

                <div className="settings__panel">
                  <div className="settings__panel-header">
                    <span className="settings__panel-icon">{currentCategory.icon}</span>
                    <h2>{currentCategory.label}</h2>
                  </div>
                  {renderCategory()}
                </div>
              </div>
            </section>
          );
        }}
      </SettingsContextConsumer>
    </SettingsContextProvider>
  );
}
