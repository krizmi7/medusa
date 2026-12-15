/**
 * A Medusa — privacidade e anonimato.
 *
 * - Identificação do navegador interno: o Electron se apresenta como "… medusa/4.0.0 … Electron/40…"
 *   em TODO pedido (Steam, Wikipédia, sites das fontes, Google Drive). Isso marca quem usa a Medusa e
 *   a versão. Trocamos pelo texto padrão do Chrome da mesma versão, igual ao de milhões de navegadores.
 * - Links externos: só http(s) e mailto vão para o navegador/cliente de e-mail. Outros esquemas
 *   (file:, ms-msdt:, search-ms:, smb: …) podem abrir programas no PC e ficam bloqueados.
 * - Corretor ortográfico desligado: o Chromium baixaria dicionários de um servidor do Google ao abrir.
 *
 * Importar estaticamente (ver regra do bootstrap em electron.vite.config.ts).
 */
import { app, session, shell } from "electron";
import { execFile } from "node:child_process";

function plainChromeUserAgent(): string {
  const major = (process.versions.chrome ?? "140").split(".")[0];
  const platform =
    process.platform === "win32"
      ? "Windows NT 10.0; Win64; x64"
      : process.platform === "darwin"
        ? "Macintosh; Intel Mac OS X 10_15_7"
        : "X11; Linux x86_64";
  return `Mozilla/5.0 (${platform}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${major}.0.0.0 Safari/537.36`;
}

/** Chamar o quanto antes (antes de criar janelas ou fazer pedidos). */
export function applyPrivacyDefaults() {
  app.userAgentFallback = plainChromeUserAgent();
}

/** Chamar depois de app.whenReady(). */
export function applyPrivacySessionDefaults() {
  try {
    session.defaultSession.setUserAgent(plainChromeUserAgent());
    session.defaultSession.setSpellCheckerEnabled(false);
  } catch {
    /* sem efeito colateral se a sessão não existir */
  }
}

const ALLOWED_EXTERNAL = new Set(["http:", "https:", "mailto:"]);

export function isSafeExternalUrl(raw: string): boolean {
  try {
    return ALLOWED_EXTERNAL.has(new URL(raw).protocol);
  } catch {
    return false;
  }
}

/** shell.openExternal só para http(s)/mailto. Devolve false quando o link foi recusado. */
export async function safeOpenExternal(raw: string): Promise<boolean> {
  if (!isSafeExternalUrl(raw)) return false;
  await shell.openExternal(raw);
  return true;
}

/**
 * Devolve o "hydralauncher://" (protocolo do Hydra original), que versões antigas da Medusa / Hydra
 * Livre registravam. Só apaga o registro do Windows quando ele aponta para um executável da Medusa
 * ou do Hydra Livre (qualquer pasta, inclusive cópias portáteis); se o Hydra oficial for o dono,
 * nada é tocado. Depois disso, o link volta a abrir o Hydra (se instalado) ou nenhum programa.
 */
export function releaseHydraProtocol() {
  if (process.platform !== "win32") {
    try {
      app.removeAsDefaultProtocolClient("hydralauncher");
    } catch {
      /* nada */
    }
    return;
  }
  const key = "HKCU\\Software\\Classes\\hydralauncher";
  execFile("reg", ["query", `${key}\\shell\\open\\command`, "/ve"], { windowsHide: true }, (error, stdout) => {
    if (error || !stdout) return;
    if (!/medusa|hydra[ -]?livre/i.test(stdout)) return;
    execFile("reg", ["delete", key, "/f"], { windowsHide: true }, () => undefined);
  });
}
