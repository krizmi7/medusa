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
