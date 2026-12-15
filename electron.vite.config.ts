import react from "@vitejs/plugin-react";
import {
  defineConfig,
  externalizeDepsPlugin,
  loadEnv,
  swcPlugin,
} from "electron-vite";
import { resolve } from "path";
import svgr from "vite-plugin-svgr";
import { scopeBigPictureCss } from "./src/big-picture/vite-scope-big-picture-css";

/**
 * A Medusa: src/main/bootstrap-paths.ts precisa rodar ANTES de qualquer módulo que calcule caminhos
 * a partir de userData (banco, constantes). Se um módulo for carregado só por import(), o Rollup
 * cria um pedaço compartilhado que o index.js importa — e ele roda antes de bootstrap-paths: a
 * Medusa abriria %APPDATA%\Medusa (vazia) em vez da pasta de dados do usuário. Esta verificação
 * interrompe a compilação nesse caso.
 */
function bootstrapOrderGuard() {
  return {
    name: "medusa-bootstrap-order",
    generateBundle(_options: unknown, bundle: Record<string, { type: string; isEntry?: boolean; imports?: string[]; modules?: Record<string, unknown> }>) {
      const entry = bundle["index.js"];
      if (!entry || entry.type !== "chunk") return;
      for (const name of entry.imports ?? []) {
        const chunk = bundle[name];
        const ids = chunk?.type === "chunk" ? Object.keys(chunk.modules ?? {}) : [];
        if (ids.some((id) => /src[\\/]main[\\/](constants\.ts|level[\\/])/.test(id))) {
          (this as unknown as { error: (message: string) => never }).error(
            "A Medusa: o pedaço " + name + " (banco/constantes) rodaria antes de bootstrap-paths e a pasta de dados ficaria errada. " +
              "Importe de forma estática (import ... from) o módulo que hoje só é carregado por import()."
          );
        }
      }
    },
  };
}

export default defineConfig(({ mode }) => {
  loadEnv(mode);

  return {
    main: {
      build: {
        sourcemap: true,
        rollupOptions: {
          // hls.js é só da interface (devDependencies): externo aqui para nunca ser embutido no
          // processo principal; a regra abaixo descarta a importação que sobra de src/shared.
          external: ["hls.js"],
          treeshake: {
            // A Medusa: src/shared (usado também pela interface) traz o player de vídeo (hls.js) e
            // todos os idiomas do date-fns. O processo principal não usa nenhum dos dois, mas o
            // Rollup mantinha "import 'hls.js'" e "import 'date-fns/locale'" e eles eram carregados
            // na abertura do app. Marcados como sem efeito colateral, somem quando não são usados.
            moduleSideEffects: (id: string, external: boolean) =>
              !(external && (id === "hls.js" || id === "date-fns/locale")),
          },
        },
      },
      resolve: {
        alias: {
          "@main": resolve("src/main"),
          "@locales": resolve("src/locales"),
          "@resources": resolve("resources"),
          "@shared": resolve("src/shared"),
        },
      },
      plugins: [externalizeDepsPlugin(), swcPlugin(), bootstrapOrderGuard()],
    },
    preload: {
      plugins: [externalizeDepsPlugin()],
    },
    bigPicture: {
      root: "src/big-picture",
      build: {
        outDir: "out/big-picture",
        rollupOptions: {
          input: resolve("src/big-picture/index.html"),
        },
      },
      css: {
        postcss: {
          plugins: [scopeBigPictureCss()],
        },
      },
      resolve: {
        alias: {
          "@locales": resolve("src/locales"),
          "@shared": resolve("src/shared"),
        },
      },
      plugins: [react()],
    },
    renderer: {
      build: {
        sourcemap: true,
        // Hydra Livre: "lite" é a janela do Modo leve (sem React, poucos KB de JS).
        rollupOptions: {
          input: {
            index: resolve("src/renderer/index.html"),
            lite: resolve("src/renderer/lite.html"),
            // Janelinhas (conquista, abertura do jogo, escolha de save), sem a interface inteira.
            aviso: resolve("src/renderer/aviso.html"),
          },
        },
      },
      css: {
        postcss: {
          plugins: [scopeBigPictureCss()],
        },
        preprocessorOptions: {
          scss: {
            api: "modern",
          },
        },
      },
      resolve: {
        alias: {
          "@renderer": resolve("src/renderer/src"),
          "@locales": resolve("src/locales"),
          "@shared": resolve("src/shared"),
        },
      },
      plugins: [svgr(), react()],
    },
  };
});
