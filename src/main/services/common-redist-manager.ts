import { commonRedistPath } from "@main/constants";
import axios from "axios";
import fs from "node:fs";
import crypto from "node:crypto";
import cp from "node:child_process";
import path from "node:path";
import { logger } from "./logger";
import { WindowManager } from "./window-manager";
import { SystemPath } from "./system-path";
import { db, levelKeys } from "@main/level";
import { l, lmsg, msg } from "@shared/l";

interface RedistCheck {
  name: string;
  check: () => boolean;
}

/**
 * Componentes recomendados para jogos (.NET 4, DirectX, OpenAL, Visual C++, XNA).
 *
 * Origem: repositório público do Hydra Launcher no GitHub (hydralauncher/hydra-common-redist), com
 * crédito na tela. A Medusa NÃO segue a versão mais recente ("main"): baixa sempre a mesma versão
 * (commit fixo abaixo) e confere o SHA-256 de cada arquivo antes de guardar e de novo antes de rodar
 * o install.bat como administrador. Se o repositório mudar ou sumir, nada diferente é executado — no
 * máximo o download falha. Para trocar de versão: atualizar o commit e os SHA-256 juntos.
 * (Commit de 20/07/2026 "fix: remove pause from install.bat"; hashes conferidos com o git em 08/12/2026.)
 */
export const REDIST_SOURCE = {
  repository: "hydralauncher/hydra-common-redist",
  url: "https://github.com/hydralauncher/hydra-common-redist",
  commit: "1e1e479301dc476bc52c8fc3c621e53d74390a23",
};

const REDIST_SHA256: Record<string, string> = {
  "dotNetFx40_Full_setup.exe": "fa1afff978325f8818ce3a559d67a58297d9154674de7fd8eb03656d93104425",
  "directx_Jun2010_redist.exe": "053f76dcbb28802e23341b6a787e3b0791c0fa5c8d4d011b1044172dbf89c73b",
  "oalinst.exe": "b8f39714d41e009f75efb183c37100f2cbabb71784bbd243be881ac5b42d86fd",
  "install.bat": "f1b688ceea493bda09607aa900da335b2911dcab9969f06878ab7534f3567cce",
  "xnafx40_redist.msi": "e6c41d692ebcba854dad4b1c52bb7ddd05926bad3105595d6596b8bab01c25e7",
  "VisualCppRedist_AIO_x86_x64.exe": "341513a8c49e3780bc01acde9c893e8176072412f042e83f2a9f296e6328eba4",
};

function sha256OfFile(filePath: string): Promise<string | null> {
  return new Promise((resolve) => {
    const hash = crypto.createHash("sha256");
    const stream = fs.createReadStream(filePath);
    stream.on("error", () => resolve(null));
    stream.on("data", (chunk) => hash.update(chunk));
    stream.on("end", () => resolve(hash.digest("hex")));
  });
}

export class CommonRedistManager {
  private static readonly redistributables = [
    "dotNetFx40_Full_setup.exe",
    "directx_Jun2010_redist.exe",
    "oalinst.exe",
    "install.bat",
    "xnafx40_redist.msi",
    "VisualCppRedist_AIO_x86_x64.exe",
  ];
  private static readonly installationTimeout = 1000 * 60 * 5; // 5 minutes
  private static readonly installationLog = path.join(
    SystemPath.getPath("temp"),
    "common_redist_install.log"
  );

  private static readonly system32Path = process.env.SystemRoot
    ? path.join(process.env.SystemRoot, "System32")
    : "C:\\Windows\\System32";

  private static readonly systemChecks: RedistCheck[] = [
    {
      name: "Visual C++ Runtime",
      check: () => {
        // Check for VS 2015-2022 runtime DLLs
        const vcRuntime140 = path.join(
          CommonRedistManager.system32Path,
          "vcruntime140.dll"
        );
        const msvcp140 = path.join(
          CommonRedistManager.system32Path,
          "msvcp140.dll"
        );
        return fs.existsSync(vcRuntime140) && fs.existsSync(msvcp140);
      },
    },
    {
      name: "DirectX June 2010",
      check: () => {
        // Check for DirectX June 2010 DLLs
        const d3dx9_43 = path.join(
          CommonRedistManager.system32Path,
          "d3dx9_43.dll"
        );
        return fs.existsSync(d3dx9_43);
      },
    },
    {
      name: "OpenAL",
      check: () => {
        const openAL = path.join(
          CommonRedistManager.system32Path,
          "OpenAL32.dll"
        );
        return fs.existsSync(openAL);
      },
    },
    {
      name: ".NET Framework 4.0",
      check: () => {
        // Check for .NET 4.x runtime
        const dotNetPath = path.join(
          process.env.SystemRoot || "C:\\Windows",
          "Microsoft.NET",
          "Framework",
          "v4.0.30319",
          "clr.dll"
        );
        return fs.existsSync(dotNetPath);
      },
    },
    {
      name: "XNA Framework 4.0",
      check: () => {
        // XNA Framework installs to GAC - check for the assembly folder
        const windowsDir = process.env.SystemRoot || "C:\\Windows";
        const xnaGacPath = path.join(
          windowsDir,
          "Microsoft.NET",
          "assembly",
          "GAC_32",
          "Microsoft.Xna.Framework"
        );
        const xnaGacPath64 = path.join(
          windowsDir,
          "Microsoft.NET",
          "assembly",
          "GAC_MSIL",
          "Microsoft.Xna.Framework"
        );
        // XNA is rare - most modern games don't need it
        // Consider it installed if either GAC path exists
        return fs.existsSync(xnaGacPath) || fs.existsSync(xnaGacPath64);
      },
    },
  ];

  /** Envia o andamento à tela de Ajustes (Compatibilidade → Componentes recomendados). */
  private static sendSettingsProgress(payload: {
    log: string;
    complete: boolean;
    error?: string | null;
    missing?: string[];
  }) {
    WindowManager.mainWindow?.webContents.send("common-redist-progress", payload);
  }

  private static installing = false;

  /**
   * Botão "Baixar e instalar" dos Ajustes: baixa o que faltar (com andamento), roda o install.bat
   * com elevação (UAC) e informa a conclusão, o erro ou o que ainda falta no sistema.
   */
  public static async installCommonRedist() {
    if (this.installing) return;
    this.installing = true;
    try {
      if (!(await this.canInstallCommonRedist())) {
        try {
          await this.downloadCommonRedist((name, index, total) =>
            this.sendSettingsProgress({ log: l("Baixando {{nome}} ({{atual}}/{{total}})", { nome: name, atual: index, total }), complete: false })
          );
        } catch (error) {
          logger.error("Failed to download common redist", error);
          this.sendSettingsProgress({
            log: "",
            complete: false,
            error:
              error instanceof Error && error.message.includes("não confere")
                ? lmsg(error.message)
                : l("Não foi possível baixar os componentes. Verifique a internet e tente de novo."),
          });
          return;
        }
      }

      this.sendSettingsProgress({ log: l("Aguardando permissão do Windows (UAC)…"), complete: false });
      const result = await this.runInstaller((line) => this.sendSettingsProgress({ log: line, complete: false }));
      if (!result.ok) {
        this.sendSettingsProgress({ log: "", complete: false, error: lmsg(result.message) });
        return;
      }
      const { missing } = this.checkSystemRedistributables();
      if (!missing.length) await this.markPreflightPassed();
      this.sendSettingsProgress({ log: "Installation complete", complete: true, missing });
    } finally {
      this.installing = false;
    }
  }

  /** Traduz as linhas do install.bat. */
  private static describeLog(line: string) {
    const known: Record<string, string> = {
      "Installing .NET Framework 4.0": msg("Instalando .NET Framework 4.0…"),
      "Installing DirectX": msg("Instalando DirectX…"),
      "Installing OpenAL": msg("Instalando OpenAL…"),
      "Installing Visual C++ Redistributable AIO": msg("Instalando Visual C++…"),
      "Installing XNA Framework 4.0": msg("Instalando XNA Framework 4.0…"),
      "Installation complete": msg("Instalação concluída"),
    };
    return known[line] ? l(known[line]) : line;
  }

  /**
   * Roda o install.bat elevado e espera terminar. O caminho pode ter espaços, por
   * isso não pode ir sem aspas para o cmd — era o motivo de o botão não fazer nada.
   */
  private static async runInstaller(onLog: (line: string) => void): Promise<{ ok: boolean; message: string }> {
    if (!(await this.verifyAll())) {
      return {
        ok: false,
        message: "Os arquivos dos componentes não conferem com a versão verificada. Toque em instalar de novo para baixá-los outra vez.",
      };
    }
    return this.runVerifiedInstaller(onLog);
  }

  private static runVerifiedInstaller(onLog: (line: string) => void): Promise<{ ok: boolean; message: string }> {
    return new Promise((resolve) => {
      const batPath = path.join(commonRedistPath, "install.bat");
      if (!fs.existsSync(batPath)) {
        resolve({ ok: false, message: "O instalador dos componentes não foi encontrado." });
        return;
      }
      try {
        fs.writeFileSync(this.installationLog, "");
      } catch {
        // o próprio .bat recria o log
      }

      const abortController = new AbortController();
      let lastLine = "";
      const readLog = () => {
        fs.readFile(this.installationLog, "utf-8", (err, data) => {
          if (err) return;
          const tail = data
            .split(/\r?\n/)
            .map((line) => line.trim())
            .filter(Boolean)
            .at(-1);
          if (tail && tail !== lastLine) {
            lastLine = tail;
            logger.log("Redist log:", tail);
            onLog(this.describeLog(tail));
          }
        });
      };
      try {
        fs.watch(this.installationLog, { signal: abortController.signal }, readLog);
      } catch (error) {
        logger.warn("Não foi possível acompanhar o log dos componentes", error);
      }
      const poll = setInterval(readLog, 1500);

      const finish = (result: { ok: boolean; message: string }) => {
        clearInterval(poll);
        clearTimeout(timeout);
        if (!abortController.signal.aborted) abortController.abort();
        resolve(result);
      };
      const timeout = setTimeout(() => {
        logger.error("Installation timed out");
        finish({ ok: false, message: "A instalação passou de 5 minutos e foi interrompida." });
      }, this.installationTimeout);

      // Elevação pedida aqui (com espera); cancelar o UAC vira o código 1223.
      const quoted = batPath.replace(/'/g, "''");
      const script =
        "try { $p = Start-Process -FilePath 'cmd.exe' -ArgumentList '/d','/c','\"" +
        quoted +
        "\"' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop; exit $p.ExitCode } catch { exit 1223 }";
      cp.execFile(
        "powershell.exe",
        ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script],
        { windowsHide: true },
        (error) => {
          const code = (error as (Error & { code?: number }) | null)?.code ?? 0;
          if (code === 1223) {
            finish({ ok: false, message: "A permissão de administrador foi negada no Windows." });
            return;
          }
          fs.readFile(this.installationLog, "utf-8", (_err, data) => {
            if (data?.includes("Installation complete")) {
              onLog(this.describeLog("Installation complete"));
              finish({ ok: true, message: "" });
            } else {
              logger.error("Failed to run install.bat", error);
              finish({ ok: false, message: "O instalador dos componentes terminou com erro." });
            }
          });
        }
      );
    });
  }

  /**
   * Checks if all installer files are present in the CommonRedist folder
   */
  /**
   * Arquivos já conferidos (tamanho + data), guardados em CommonRedist\.medusa-conferido.json para não
   * reler ~140 MB a cada abertura. Antes de rodar como administrador a conferência é sempre completa.
   */
  private static stampsLoaded = false;
  private static verifiedStamp = new Map<string, string>();
  private static stampFile = () => path.join(commonRedistPath, ".medusa-conferido.json");

  private static loadStamps() {
    if (this.stampsLoaded) return;
    this.stampsLoaded = true;
    try {
      const saved = JSON.parse(fs.readFileSync(this.stampFile(), "utf-8")) as Record<string, string>;
      for (const [name, value] of Object.entries(saved)) {
        if (value.startsWith(`${REDIST_SOURCE.commit}:`)) this.verifiedStamp.set(name, value.slice(REDIST_SOURCE.commit.length + 1));
      }
    } catch {
      /* sem arquivo: confere tudo */
    }
  }

  private static saveStamps() {
    try {
      const data: Record<string, string> = {};
      for (const [name, value] of this.verifiedStamp) data[name] = `${REDIST_SOURCE.commit}:${value}`;
      fs.writeFileSync(this.stampFile(), JSON.stringify(data));
    } catch {
      /* opcional */
    }
  }

  /**
   * O arquivo existe e tem exatamente o SHA-256 da versão fixa. `strict` relê o arquivo sempre
   * (usado logo antes de rodar como administrador).
   */
  private static async isFileVerified(redist: string, strict = false): Promise<boolean> {
    const filePath = path.join(commonRedistPath, redist);
    if (!fs.existsSync(filePath)) return false;
    let stamp = "";
    try {
      const st = fs.statSync(filePath);
      stamp = `${st.size}:${st.mtimeMs}`;
    } catch {
      return false;
    }
    this.loadStamps();
    if (!strict && this.verifiedStamp.get(redist) === stamp) return true;
    const digest = await sha256OfFile(filePath);
    if (digest === REDIST_SHA256[redist]) {
      if (this.verifiedStamp.get(redist) !== stamp) {
        this.verifiedStamp.set(redist, stamp);
        this.saveStamps();
      }
      return true;
    }
    this.verifiedStamp.delete(redist);
    this.saveStamps();
    logger.warn(`[Componentes] ${redist} diferente da versão conferida; será baixado de novo`);
    await fs.promises.rm(filePath, { force: true }).catch(() => undefined);
    return false;
  }

  /** Confere todos os arquivos antes de rodar como administrador. */
  private static async verifyAll(): Promise<boolean> {
    for (const redist of this.redistributables) {
      if (!(await this.isFileVerified(redist, true))) return false;
    }
    return true;
  }

  public static async canInstallCommonRedist() {
    const missingFiles: string[] = [];

    for (const redist of this.redistributables) {
      if (!(await this.isFileVerified(redist))) missingFiles.push(redist);
    }

    if (missingFiles.length > 0) {
      logger.log("Missing redistributable installer files:", missingFiles);
      logger.log("CommonRedist path:", commonRedistPath);
      return false;
    }

    logger.log("All redistributable installer files present");
    return true;
  }

  /**
   * Checks if redistributables are actually installed on the Windows system
   * by checking for DLLs in System32 and other locations
   */
  public static checkSystemRedistributables(): {
    allInstalled: boolean;
    missing: string[];
  } {
    const missing: string[] = [];

    for (const redistCheck of this.systemChecks) {
      try {
        const isInstalled = redistCheck.check();
        if (!isInstalled) {
          missing.push(redistCheck.name);
        }
        logger.log(
          `System check: ${redistCheck.name} - ${isInstalled ? "installed" : "MISSING"}`
        );
      } catch (error) {
        logger.error(`Error checking ${redistCheck.name}:`, error);
        missing.push(redistCheck.name);
      }
    }

    const allInstalled = missing.length === 0;

    if (allInstalled) {
      logger.log("All system redistributables are installed");
    } else {
      logger.log("Missing system redistributables:", missing);
    }

    return { allInstalled, missing };
  }

  public static async downloadCommonRedist(
    onProgress?: (name: string, index: number, total: number) => void
  ) {
    logger.log("Starting download of redistributables to:", commonRedistPath);

    if (!fs.existsSync(commonRedistPath)) {
      await fs.promises.mkdir(commonRedistPath, { recursive: true });
      logger.log("Created CommonRedist directory");
    }

    const total = this.redistributables.length;
    for (const [index, redist] of this.redistributables.entries()) {
      const filePath = path.join(commonRedistPath, redist);
      onProgress?.(redist, index + 1, total);

      if (await this.isFileVerified(redist)) {
        logger.log(`Skipping ${redist} - already exists (verified)`);
        continue;
      }

      logger.log(`Downloading ${redist}...`);

      const response = await axios.get(
        `${REDIST_SOURCE.url}/raw/${REDIST_SOURCE.commit}/${redist}`,
        {
          responseType: "arraybuffer",
        }
      );

      const data = Buffer.from(response.data);
      const digest = crypto.createHash("sha256").update(data).digest("hex");
      if (digest !== REDIST_SHA256[redist]) {
        logger.error(`[Componentes] ${redist} não confere`, { esperado: REDIST_SHA256[redist], recebido: digest });
        throw new Error(`O arquivo ${redist} baixado não confere (SHA-256 diferente). Nada foi instalado.`);
      }

      await fs.promises.writeFile(filePath + ".part", data);
      await fs.promises.rename(filePath + ".part", filePath);
      logger.log(`Downloaded ${redist} successfully`);
    }

    logger.log("All redistributables downloaded");
  }

  public static async hasPreflightPassed(): Promise<boolean> {
    try {
      const passed = await db.get<string, boolean>(
        levelKeys.commonRedistPassed,
        { valueEncoding: "json" }
      );
      return passed === true;
    } catch {
      return false;
    }
  }

  public static async markPreflightPassed(): Promise<void> {
    await db.put(levelKeys.commonRedistPassed, true, { valueEncoding: "json" });
    logger.log("Common redistributables preflight marked as passed");
  }

  public static async resetPreflightStatus(): Promise<void> {
    try {
      await db.del(levelKeys.commonRedistPassed);
      logger.log("Common redistributables preflight status reset");
    } catch {
      // Key might not exist, ignore
    }
  }

  /**
   * Run preflight check for game launch
   * Returns true if preflight succeeded, false if it failed
   * Note: Game launch proceeds regardless of return value
   */
  public static async runPreflight(): Promise<boolean> {
    logger.log("Running common redistributables preflight check");

    // Short-circuit if preflight already passed
    const alreadyPassed = await this.hasPreflightPassed();
    if (alreadyPassed) {
      logger.log("Preflight already passed, skipping checks");
      this.sendPreflightProgress("complete", null);
      return true;
    }

    // Send initial status to game launcher
    this.sendPreflightProgress("checking", null);

    // First, ensure installer files are downloaded (quick check)
    const canInstall = await this.canInstallCommonRedist();

    if (!canInstall) {
      logger.log("Installer files not downloaded, downloading now");
      this.sendPreflightProgress("downloading", null);

      try {
        await this.downloadCommonRedist();
        logger.log("Installer files downloaded successfully");
      } catch (error) {
        logger.error("Failed to download installer files", error);
        this.sendPreflightProgress("error", "download_failed");
        return false;
      }
    }

    // Always check if redistributables are actually installed on the system
    const systemCheck = this.checkSystemRedistributables();

    if (systemCheck.allInstalled) {
      logger.log("All redistributables are installed on the system");
      await this.markPreflightPassed();
      this.sendPreflightProgress("complete", null);
      return true;
    }

    logger.log(
      "Some redistributables are missing on the system:",
      systemCheck.missing
    );

    // Install redistributables
    logger.log("Installing common redistributables");
    this.sendPreflightProgress("installing", null);

    try {
      const success = await this.installCommonRedistForPreflight();

      if (success) {
        await this.markPreflightPassed();
        this.sendPreflightProgress("complete", null);
        logger.log("Preflight completed successfully");
        return true;
      }

      logger.error("Preflight installation did not complete successfully");
      this.sendPreflightProgress("error", "install_failed");
      return false;
    } catch (error) {
      logger.error("Preflight installation error", error);
      this.sendPreflightProgress("error", "install_failed");
      return false;
    }
  }

  private static sendPreflightProgress(
    status: "checking" | "downloading" | "installing" | "complete" | "error",
    detail: string | null
  ) {
    WindowManager.gameLauncherWindow?.webContents.send("preflight-progress", {
      status,
      detail,
    });
  }

  /**
   * Install common redistributables with preflight-specific handling
   * Returns a promise that resolves when installation completes
   */
  private static async installCommonRedistForPreflight(): Promise<boolean> {
    const result = await this.runInstaller((line) => this.sendPreflightProgress("installing", line));
    if (!result.ok) logger.error("Preflight installation failed:", result.message);
    return result.ok;
  }
}
