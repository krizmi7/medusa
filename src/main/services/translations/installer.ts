/** A Medusa — abre o instalador original da tradução e espera ele terminar. */
import { spawn } from "node:child_process";
import path from "node:path";
import type { Installer } from "./package";

const quote = (text: string) => `'${text.replace(/['‘’‚‛]/g, "$&$&")}'`;

/** Já sugere a pasta do jogo aos instaladores que aceitam isso. */
const folderArgument = ({ kind }: Installer, folder: string) => {
  // O /D do NSIS vem por último e sem aspas, mesmo com espaços.
  if (kind === "nsis") return `/D=${folder}`;
  return kind === "inno" ? `/DIR="${folder}"` : null;
};

/** true = abriu e foi fechado; false = a permissão do Windows foi recusada. */
export function runInstaller(
  installer: Installer,
  folder: string
): Promise<boolean> {
  const argument = folderArgument(installer, folder);
  const name = path.basename(installer.file, path.extname(installer.file));
  // Alguns instaladores se abrem de novo como administrador: espera também pela segunda cópia.
  const script = [
    "$ErrorActionPreference='Stop'",
    `try { $p = Start-Process -FilePath ${quote(installer.file)} -WorkingDirectory ${quote(path.dirname(installer.file))} -Verb RunAs -PassThru${argument ? ` -ArgumentList ${quote(argument)}` : ""} } catch { exit 5 }`,
    "$p.WaitForExit()",
    "Start-Sleep -Milliseconds 1500",
    `while (Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq ${quote(name)} }) { Start-Sleep -Seconds 1 }`,
    "exit 0",
  ].join("; ");
  const powershell = path.join(
    process.env.SystemRoot ?? String.raw`C:\Windows`,
    "System32",
    "WindowsPowerShell",
    "v1.0",
    "powershell.exe"
  );
  return new Promise((resolve, reject) => {
    const child = spawn(
      powershell,
      [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        Buffer.from(script, "utf16le").toString("base64"),
      ],
      { windowsHide: true, stdio: "ignore" }
    );
    child.once("error", reject);
    child.once("exit", (code) => resolve(code === 0));
  });
}
