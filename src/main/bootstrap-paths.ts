import { app } from "electron";
import fs from "node:fs";
import path from "node:path";

/**
 * Medusa — pasta de dados.
 *
 * O nome do app passou de "Hydra Livre Local" para "Medusa", e o Electron deriva a pasta de dados
 * (userData) do nome. Para não perder nada (biblioteca, configurações, conquistas, perfil,
 * credenciais do Google Drive, estado dos saves, armazenamento local da interface), quem já usava
 * o launcher continua na pasta antiga; instalações novas usam %APPDATA%\Medusa.
 *
 * Precisa ser o PRIMEIRO import de src/main/index.ts: vários módulos calculam caminhos a partir
 * de userData no momento em que são carregados (banco de dados, logs, saves, Modo Lite).
 */
const LEGACY_FOLDERS = ["Hydra Livre Local"];

function hasUserData(folder: string) {
  return (
    fs.existsSync(path.join(folder, "hydra-db")) ||
    fs.existsSync(path.join(folder, "libre")) ||
    fs.existsSync(path.join(folder, "Local Storage"))
  );
}

/**
 * Modo portátil: se existir o arquivo "medusa-portatil.txt" ao lado do medusa.exe, TODOS os dados
 * (biblioteca, configurações, conquistas, perfil, Drive, saves locais) ficam em "<pasta>\dados".
 * Assim a pasta inteira pode ir para um pen drive ou outro PC. Criado pelo instalador online
 * (tools\medusa-downloader) e pela pasta portátil (tools\40-gerar-portatil.cmd).
 * Instalações normais não têm o arquivo e continuam como antes.
 */
function portableDataFolder(): string | null {
  try {
    if (!app.isPackaged) return null;
    const exeDir = path.dirname(process.env.PORTABLE_EXECUTABLE_FILE || process.execPath);
    if (!fs.existsSync(path.join(exeDir, "medusa-portatil.txt"))) return null;
    const data = path.join(exeDir, "dados");
    fs.mkdirSync(data, { recursive: true });
    return data;
  } catch {
    return null;
  }
}

const portable = portableDataFolder();

if (portable) {
  app.setPath("userData", portable);
} else {
  try {
    const appData = app.getPath("appData");
    const legacy = LEGACY_FOLDERS.map((name) => path.join(appData, name)).find(hasUserData);
    if (legacy) app.setPath("userData", legacy);
  } catch {
    /* sem appData: o Electron usa o padrão */
  }
}

export {};
