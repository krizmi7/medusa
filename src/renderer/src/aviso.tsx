/**
 * A Medusa — janelinhas: notificação de conquista, abertura do jogo e escolha de save.
 *
 * Página separada da interface principal de propósito: ela carrega só estas três telas. A janela das
 * conquistas fica aberta o tempo todo (ver window-manager.ts), e com a interface inteira dentro dela
 * ocupava a memória de uma segunda Medusa. Não importe nada de ./app, ./store ou das outras páginas.
 */
import ReactDOM from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { HashRouter, Route, Routes } from "react-router-dom";

import "@fontsource/noto-sans/400.css";
import "@fontsource/noto-sans/500.css";
import "@fontsource/noto-sans/700.css";
import "@fontsource/space-grotesk/700.css";

// "?inline": como CSS comum, estes estilos seriam movidos para um arquivo compartilhado, que a interface
// principal carregaria antes dos componentes — e a ordem dos estilos dela mudaria.
import appStyles from "./app.scss?inline";
import medusaStyles from "./scss/medusa.scss?inline";

import { levelDBService } from "./services/leveldb.service";
import { AchievementNotification } from "./pages/achievements/notification/achievement-notification";
import GameLauncher from "./pages/game-launcher/game-launcher";
import SaveChoice from "./pages/save-choice/save-choice";
import { supportedLanguage } from "@shared/l-core";

const style = document.createElement("style");
style.textContent = `${appStyles}\n${medusaStyles}`;
// Antes dos estilos das telas, como na interface principal.
document.head.prepend(style);

// Só o idioma em uso e o inglês (reserva).
const translations = import.meta.glob<string>("../../locales/*/translation.json", {
  query: "?raw",
  import: "default",
});

const loadLanguage = async (language: string) => {
  const load = translations[`../../locales/${language}/translation.json`];
  return load ? JSON.parse(await load()) : null;
};

const preferences = (await levelDBService
  .get("userPreferences", null, "json")
  .catch(() => null)) as { language?: string } | null;
const language = supportedLanguage(preferences?.language || navigator.language);

const resources: Record<string, Record<string, Record<string, string>>> = {
  en: await loadLanguage("en"),
};
const current = await loadLanguage(language);
if (current) resources[language] = current;

await i18n.use(initReactI18next).init({
  resources,
  lng: language,
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});

document.documentElement.lang = language;
document.documentElement.dir = i18n.dir(language);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <HashRouter>
    <Routes>
      <Route path="/achievement-notification" element={<AchievementNotification />} />
      <Route path="/game-launcher" element={<GameLauncher />} />
      <Route path="/save-choice" element={<SaveChoice />} />
    </Routes>
  </HashRouter>
);
