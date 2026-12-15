import { app, dialog } from "electron";

// O logger é carregado só quando precisa: logger → constants → system-path
// formaria um ciclo, e conforme a ordem de carregamento o constants.ts rodava
// antes de SystemPath existir ("reading 'getPath'" ao abrir a Medusa).
const logError = (...args: unknown[]) => {
  import("./logger")
    .then(({ logger }) => logger.error(...args))
    .catch(() => console.error(...args));
};

export class SystemPath {
  static readonly paths = {
    userData: "userData",
    downloads: "downloads",
    documents: "documents",
    desktop: "desktop",
    home: "home",
    appData: "appData",
    temp: "temp",
  };

  static checkIfPathsAreAvailable() {
    const paths = Object.keys(
      SystemPath.paths
    ) as (keyof typeof SystemPath.paths)[];

    paths.forEach((pathName) => {
      try {
        app.getPath(pathName);
      } catch (error) {
        logError(`Error getting path ${pathName}`);
        if (error instanceof Error) {
          logError(error.message, error.stack);
        }

        dialog.showErrorBox(
          `Medusa was not able to find path for '${pathName}' system folder`,
          `Some functionalities may not work as expected.\nPlease check your system settings.`
        );
      }
    });
  }

  static getPath(pathName: keyof typeof SystemPath.paths): string {
    try {
      return app.getPath(pathName);
    } catch (error) {
      console.error(`Error getting path: ${error}`);
      return "";
    }
  }
}
