/**
 * A Medusa — abre os instaladores feitos com o Inno Setup sem executá-los, com o innoextract.
 *
 * O innoextract 1.9 conhece as versões do Inno Setup até a 6.1. As mais novas ele recusa, e aí vale o caminho de
 * sempre: o instalador original. Sem Electron nem banco: testado em scripts/medusa/test-traducoes.mjs.
 */
import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import fs from "node:fs/promises";
import path from "node:path";

/** Vai no pacote da Medusa ao lado do 7-Zip. */
export const innoBinary = (sevenZip: string) =>
  process.platform === "win32"
    ? path.join(path.dirname(sevenZip), "innoextract.exe")
    : "innoextract";

export async function extractInno(
  binary: string,
  file: string,
  destination: string,
  signal?: AbortSignal
): Promise<void> {
  await fs.mkdir(destination, { recursive: true });
  // Com -t, um arquivo que não saiu inteiro é erro; com -n, também uma versão que o programa não conhece.
  const args = ["-e", "-t", "-s", "-n", "--collisions", "rename"];
  await new Promise<void>((resolve, reject) => {
    execFile(
      binary,
      [...args, "-d", destination, "--", file],
      { windowsHide: true, signal },
      (error, _stdout, stderr) => {
        if (error)
          reject(new Error(`Inno: ${(stderr || error.message).slice(0, 300)}`));
        else resolve();
      }
    );
  });
}

/** Telas, ícones e bibliotecas do próprio instalador, que ele põe na pasta temporária. */
const DECORATION =
  /^tmp\/[^/]+\.(?:bmp|ico|vsf|cjstyles|rtf)$|^tmp\/[^/]*(?:splash|imagem|logo|wizard|banner|fundo)[^/]*\.(?:png|jpe?g)$|^tmp\/(?:innocallback|isgsg|isutilshb|vclstylesinno|isskin|crc32c|isproc|wintb|botva2|bass|b2p|unarc|isdone|callbackctrl)\.dll$/i;
/** O que este modelo de instalador deixa na pasta do jogo e não é do jogo. */
const LEFTOVERS = /^(?:icone\d?\.ico|logo-ct\.ico|\d-(?:notes|credits)\.rtf)$/i;

const walk = async (folder: string, prefix = ""): Promise<string[]> => {
  const entries = await fs.readdir(folder, { withFileTypes: true });
  const lists = await Promise.all(
    entries.map((entry) =>
      entry.isDirectory()
        ? walk(path.join(folder, entry.name), `${prefix}${entry.name}/`)
        : [prefix + entry.name]
    )
  );
  return lists.flat();
};

export interface InnoContents {
  /** Onde ficaram os arquivos que vão para a pasta do jogo. */
  source: string;
  files: { path: string; size: number; folder: boolean }[];
  /** Fora trocar arquivos, o instalador não traz nada: nem programas, nem remendos, nem opções. */
  simple: boolean;
}

/**
 * Separa, do que foi extraído, o que vai para o jogo. O mesmo arquivo em opções diferentes sai com um nome
 * terminado em "#opção": igual ao outro, tanto faz; diferente, só o instalador sabe qual usar.
 */
export async function readInno(extracted: string): Promise<InnoContents> {
  const source = path.join(extracted, "app");
  const names = await walk(extracted);
  let simple = names.every(
    (name) => name.startsWith("app/") || DECORATION.test(name)
  );
  const files: InnoContents["files"] = [];
  for (const name of existsSync(source) ? await walk(source) : []) {
    if (LEFTOVERS.test(name)) continue;
    const full = path.join(source, name);
    const base = full.replace(/(?:#[^/\\]*|@[^/\\]*|\$\d+)$/, "");
    if (base !== full && existsSync(base)) {
      const [one, other] = await Promise.all([
        fs.readFile(base),
        fs.readFile(full),
      ]);
      if (!one.equals(other)) simple = false;
      continue;
    }
    files.push({
      path: name,
      size: (await fs.stat(full)).size,
      folder: false,
    });
  }
  return { source, files, simple };
}
