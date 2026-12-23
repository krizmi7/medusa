import React from "react";
import ReactDOM from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { Provider } from "react-redux";
import LanguageDetector from "i18next-browser-languagedetector";
import { HashRouter, Route, Routes } from "react-router-dom";

import "@fontsource/noto-sans/400.css";
import "@fontsource/noto-sans/500.css";
import "@fontsource/noto-sans/700.css";

import "react-loading-skeleton/dist/skeleton.css";
import "react-tooltip/dist/react-tooltip.css";

import { App } from "./app";

import { store } from "./store";

import resources from "@locales";

import { logger } from "./logger";
import { addCookieInterceptor } from "./cookies";
import { levelDBService } from "./services/leveldb.service";
import Catalogue from "./pages/catalogue/catalogue";
import Home from "./pages/home/home";
import Downloads from "./pages/downloads/downloads";
import GameDetails from "./pages/game-details/game-details";
import Settings from "./pages/settings/settings";
import Achievements from "./pages/achievements/achievements";
import AchievementsStats from "./pages/achievements-stats/achievements-stats";
import ThemeEditor from "./pages/theme-editor/theme-editor";
import Library from "./pages/library/library";
import Profile from "./pages/profile/profile";
import { AchievementNotificationOverlay } from "./components/achievements/notification/achievement-notification-overlay";
// Notificação de conquista, abertura do jogo e escolha de save: ./aviso.tsx (página própria e leve).
import BigPictureApp from "../../big-picture/src/app";
import BigPictureCatalogue from "../../big-picture/src/pages/catalogue/catalogue";
import BigPictureComponentLab from "../../big-picture/src/pages/component-lab/component-lab";
import BigPictureDownloads from "../../big-picture/src/pages/downloads/downloads";
import BigPictureGames from "../../big-picture/src/pages/games/games";
import BigPictureHome from "../../big-picture/src/pages/home/home";
import BigPictureSettings from "../../big-picture/src/pages/settings/settings";
import BigPictureLibrary from "../../big-picture/src/pages/library/page";
import BigPictureAchievementsStats from "../../big-picture/src/pages/achievements-stats/achievements-stats";
import BigPictureGame from "../../big-picture/src/pages/game/game";
import BigPictureGameAchievements from "../../big-picture/src/pages/game-achievements/game-achievements";
import { l } from "@shared/l";
import { supportedLanguage } from "@shared/l-core";

console.log = logger.log;

const isStaging = await globalThis.electron.isStaging();
addCookieInterceptor(isStaging);

const syncDocumentLanguage = (language: string) => {
  document.documentElement.lang = language;
  document.documentElement.dir = i18n.dir(language);
  // Os botões da janela (tauri/shim/medusa-window.js) usam a mesma tradução.
  Object.assign(window, { __medusaText: l });
  window.dispatchEvent(new Event("medusa-language"));
};

await i18n
  .use(LanguageDetector)
  .use(initReactI18next)
  .init({
    resources,
    fallbackLng: "en",
    interpolation: {
      escapeValue: false,
    },
  });

const userPreferences = (await levelDBService.get(
  "userPreferences",
  null,
  "json"
)) as { language?: string } | null;

// Idioma do Windows na primeira abertura, ou um idioma que a Medusa não oferece mais.
const language = supportedLanguage(userPreferences?.language || i18n.language);
await i18n.changeLanguage(language);
if (userPreferences?.language !== language) {
  globalThis.electron.updateUserPreferences({ language });
}

syncDocumentLanguage(i18n.language);
i18n.on("languageChanged", syncDocumentLanguage);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Provider store={store}>
      <HashRouter>
        <AchievementNotificationOverlay />
        <Routes>
          <Route element={<App />}>
            <Route path="/" element={<Home />} />
            <Route path="/catalogue" element={<Catalogue />} />
            <Route path="/library" element={<Library />} />
            <Route path="/downloads" element={<Downloads />} />
            <Route path="/game/:shop/:objectId" element={<GameDetails />} />
            <Route path="/settings" element={<Settings />} />
            <Route path="/achievements" element={<Achievements />} />
            <Route path="/achievements-stats" element={<AchievementsStats />} />
            <Route path="/profile" element={<Profile />} />
          </Route>

          <Route path="/theme-editor" element={<ThemeEditor />} />

          <Route path="/big-picture" element={<BigPictureApp />}>
            <Route index element={<BigPictureGames />} />
            <Route path="discover" element={<BigPictureHome />} />
            <Route path="catalogue" element={<BigPictureCatalogue />} />
            <Route path="component-lab" element={<BigPictureComponentLab />} />
            <Route path="downloads" element={<BigPictureDownloads />} />
            <Route path="settings" element={<BigPictureSettings />} />
            <Route path="library" element={<BigPictureLibrary />} />
            <Route
              path="achievements-stats"
              element={<BigPictureAchievementsStats />}
            />
            <Route path="game/:shop/:objectId" element={<BigPictureGame />} />
            <Route
              path="game/:shop/:objectId/achievements"
              element={<BigPictureGameAchievements />}
            />
          </Route>
        </Routes>
      </HashRouter>
    </Provider>
  </React.StrictMode>
);
