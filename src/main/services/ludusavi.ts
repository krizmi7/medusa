import type { GameShop, LudusaviBackup, LudusaviConfig } from "@types";

import { app } from "electron";
import fs from "node:fs";
import path from "node:path";
import YAML from "yaml";
import cp from "node:child_process";
import { SystemPath } from "./system-path";

export class Ludusavi {
  private static ludusaviResourcesPath = app.isPackaged
    ? path.join(process.resourcesPath, "ludusavi")
    : path.join(__dirname, "..", "..", "ludusavi");

  private static configPath = path.join(
    SystemPath.getPath("userData"),
    "ludusavi"
  );
  private static binaryName =
    process.platform === "win32" ? "ludusavi.exe" : "ludusavi";

  private static binaryPath = path.join(this.configPath, this.binaryName);

  public static async resolveTitle(objectId: string, shop: GameShop): Promise<string | null> {
    const config = await this.getConfig();
    if (config.customGames?.some(game => game.name === objectId)) return objectId;
    if (shop !== "steam") return null;
    const { titleById } = await import("./libre-runtime");
    return titleById.get(objectId) ?? null;
  }

  public static async getConfig() {
    const config = YAML.parse(
      fs.readFileSync(path.join(this.configPath, "config.yaml"), "utf-8")
    ) as LudusaviConfig;

    return config;
  }

  public static async copyConfigFileToUserData() {
    if (!fs.existsSync(this.configPath)) {
      fs.mkdirSync(this.configPath, { recursive: true });

      fs.cpSync(
        path.join(this.ludusaviResourcesPath, "config.yaml"),
        path.join(this.configPath, "config.yaml")
      );
    }
  }

  public static async copyBinaryToUserData() {
    const manifest = path.join(this.configPath,"manifest.yaml");
    if (!fs.existsSync(manifest)) fs.copyFileSync(path.join(this.ludusaviResourcesPath,"manifest.yaml"),manifest);
    if (!fs.existsSync(this.binaryPath)) {
      fs.cpSync(
        path.join(this.ludusaviResourcesPath, this.binaryName),
        this.binaryPath
      );
    }
  }

  public static async backupGame(
    _shop: GameShop,
    objectId: string,
    backupPath?: string | null,
    winePrefix?: string | null,
    preview?: boolean
  ): Promise<LudusaviBackup> {
    const gameTitle = await this.resolveTitle(objectId,_shop) ?? objectId;
    return new Promise((resolve, reject) => {
      const args = [
        "--config",
        this.configPath,
        "--no-manifest-update",
        "backup",
        gameTitle,
        "--api",
        "--force",
      ];

      if (preview) args.push("--preview");
      if (backupPath) args.push("--path", backupPath);
      if (winePrefix) args.push("--wine-prefix", winePrefix);

      cp.execFile(
        this.binaryPath,
        args,
        (err: cp.ExecFileException | null, stdout: string) => {
          if (err) {
            return reject(err);
          }

          return resolve(JSON.parse(stdout) as LudusaviBackup);
        }
      );
    });
  }

  public static async restoreGame(
    objectId: string,
    backupPath: string,
    winePrefix?: string | null
  ): Promise<void> {
    const gameTitle = await this.resolveTitle(objectId,"steam") ?? objectId;
    return new Promise((resolve, reject) => {
      const args = [
        "--config",
        this.configPath,
        "--no-manifest-update",
        "restore",
        gameTitle,
        "--api",
        "--force",
        "--path",
        backupPath,
      ];

      if (winePrefix) args.push("--wine-prefix", winePrefix);

      cp.execFile(this.binaryPath, args, (err: cp.ExecFileException | null) => {
        if (err) return reject(err);
        return resolve();
      });
    });
  }

  public static async getBackupPreview(
    _shop: GameShop,
    objectId: string,
    winePrefix?: string | null
  ): Promise<LudusaviBackup | null> {
    const config = await this.getConfig();

    const backupData = await this.backupGame(
      _shop,
      objectId,
      null,
      winePrefix,
      true
    );

    const customGame = config.customGames.find(
      (game) => game.name === objectId
    );

    return {
      ...backupData,
      customBackupPath: customGame?.files[0] || null,
    };
  }

  /**
   * Medusa: o manifesto (onde cada jogo salva, ~19 mil jogos, vindo da PCGamingWiki) é atualizado
   * sozinho, no máximo uma vez por semana. Baixa só se mudou (ETag), confere antes de trocar e troca
   * de uma vez (o arquivo antigo fica até o novo estar completo). Sem internet ou com erro: fica o atual.
   */
  static async updateManifest(): Promise<"atualizado" | "igual" | "cedo" | "falhou"> {
    const target = path.join(this.configPath, "manifest.yaml");
    const stamp = path.join(this.configPath, "manifest-medusa.json");
    let state: { checkedAt?: number; etag?: string } = {};
    try {
      state = JSON.parse(fs.readFileSync(stamp, "utf8"));
    } catch { /* primeira vez */ }
    if (state.checkedAt && Date.now() - state.checkedAt < 7 * 24 * 3600 * 1000) return "cedo";
    try {
      const response = await fetch("https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml", {
        headers: state.etag && fs.existsSync(target) ? { "If-None-Match": state.etag } : {},
        signal: AbortSignal.timeout(180_000),
      });
      if (response.status === 304) {
        fs.writeFileSync(stamp, JSON.stringify({ ...state, checkedAt: Date.now() }));
        return "igual";
      }
      if (!response.ok) return "falhou";
      const text = await response.text();
      // Um manifesto de verdade tem milhares de jogos; uma página de erro ou um corte não passa daqui.
      const games = (text.match(/^\S[^\n]*:\s*$/gm) ?? []).length;
      if (text.length < 5_000_000 || games < 10_000) return "falhou";
      YAML.parse(text.slice(0, 200_000).split(/\n(?=\S)/).slice(0, -1).join("\n"));
      const tmp = target + ".novo";
      fs.writeFileSync(tmp, text);
      fs.renameSync(tmp, target);
      fs.writeFileSync(stamp, JSON.stringify({ checkedAt: Date.now(), etag: response.headers.get("etag") ?? undefined }));
      return "atualizado";
    } catch {
      return "falhou";
    }
  }

  /**
   * Medusa: jogo personalizado com vários caminhos/padrões (ex.: "E:/Jogo/Save*.rvdata2").
   * null remove a entrada.
   */
  static async setCustomGameFiles(name: string, files: string[] | null) {
    const config = await this.getConfig();
    const others = (config.customGames ?? []).filter((game) => game.name !== name);
    config.customGames = files?.length ? [...others, { name, files, registry: [] }] : others;
    const target = path.join(this.configPath, "config.yaml");
    const tmp = target + ".tmp";
    fs.writeFileSync(tmp, YAML.stringify(config));
    fs.renameSync(tmp, target);
  }

  static async addCustomGame(title: string, savePath: string | null) {
    const config = await this.getConfig();
    const filteredGames = config.customGames.filter(
      (game) => game.name !== title
    );

    if (savePath) {
      filteredGames.push({
        name: title,
        files: [savePath],
        registry: [],
      });
    }

    config.customGames = filteredGames;

    fs.writeFileSync(
      path.join(this.configPath, "config.yaml"),
      YAML.stringify(config)
    );
  }
}
