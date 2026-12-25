import { app } from "electron";

/** "window": o jogo abriu a janela dele; "dialog": está numa caixa de mensagem (um erro, por exemplo). */
export type WindowKind = "window" | "dialog" | "none";

/** As janelas de um programa aberto, vistas pelo Medusa.exe (tauri/src-tauri/src/native.rs). Só no Windows. */
export async function windowKind(executable: string): Promise<WindowKind> {
  const host = app as unknown as {
    windowKind?: (executable: string) => Promise<WindowKind>;
  };
  return (await host.windowKind?.(executable).catch(() => null)) ?? "none";
}
