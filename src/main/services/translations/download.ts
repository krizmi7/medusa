/** A Medusa — baixa um pacote de tradução do endereço oficial e confere se chegou inteiro. */
import { createHash } from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";

const ATTEMPTS = 4;
/** Sem nenhum dado por este tempo, a conexão é refeita de onde parou. */
const STALLED_AFTER = 45_000;

export interface PackageInfo {
  size: number;
  /** SHA-256 publicado pelo Hugging Face, quando existe. */
  sha256: string | null;
}

export async function packageInfo(
  url: string,
  signal: AbortSignal
): Promise<PackageInfo> {
  const response = await fetch(url, {
    method: "HEAD",
    redirect: "manual",
    signal,
  });
  if (response.status === 404)
    throw new Error("O arquivo desta tradução não está mais disponível");
  if (response.status >= 400) {
    throw new Error(
      `O servidor das traduções respondeu ${response.status}. Tente mais tarde.`
    );
  }
  const { headers } = response;
  const hash = headers.get("x-linked-etag")?.replace(/^W\/|"/g, "") ?? "";
  return {
    size: Number(headers.get("x-linked-size") ?? 0),
    sha256: /^[\da-f]{64}$/i.test(hash) ? hash.toLowerCase() : null,
  };
}

export const hashFile = async (file: string) => {
  const hash = createHash("sha256");
  const handle = await fs.open(file, "r");
  try {
    for await (const chunk of handle.createReadStream({ autoClose: false }))
      hash.update(chunk);
  } finally {
    await handle.close();
  }
  return hash.digest("hex");
};

async function isComplete(file: string, info: PackageInfo) {
  const stat = await fs.stat(file).catch(() => null);
  if (!stat || (info.size && stat.size !== info.size)) return false;
  return info.sha256 ? (await hashFile(file)) === info.sha256 : !!info.size;
}

/** Uma tentativa, a partir do que já está no disco. */
async function transfer(
  url: string,
  partial: string,
  onProgress: (received: number) => void,
  signal: AbortSignal
) {
  const start = (await fs.stat(partial).catch(() => null))?.size ?? 0;
  const stalled = new AbortController();
  let timer = setTimeout(() => stalled.abort(), STALLED_AFTER);
  try {
    const response = await fetch(url, {
      headers: start ? { Range: `bytes=${start}-` } : {},
      signal: AbortSignal.any([signal, stalled.signal]),
    });
    if (response.status === 416) return;
    if (!response.ok || !response.body) {
      throw new Error(
        `O servidor das traduções respondeu ${response.status}. Tente mais tarde.`
      );
    }
    const resumed = response.status === 206;
    let received = resumed ? start : 0;
    const handle = await fs.open(partial, resumed ? "a" : "w");
    try {
      for await (const chunk of response.body) {
        clearTimeout(timer);
        timer = setTimeout(() => stalled.abort(), STALLED_AFTER);
        await handle.write(chunk);
        received += chunk.length;
        onProgress(received);
      }
    } finally {
      await handle.close();
    }
  } finally {
    clearTimeout(timer);
  }
}

export async function downloadPackage(
  url: string,
  file: string,
  info: PackageInfo,
  onProgress: (received: number) => void,
  signal: AbortSignal
) {
  if (await isComplete(file, info)) return;
  await fs.mkdir(path.dirname(file), { recursive: true });
  const partial = `${file}.parcial`;
  let failure: unknown = null;

  for (let attempt = 0; attempt < ATTEMPTS; attempt++) {
    if (attempt)
      await new Promise((resolve) => setTimeout(resolve, 2_000 * attempt));
    signal.throwIfAborted();
    try {
      await transfer(url, partial, onProgress, signal);
      const { size } = await fs.stat(partial);
      if (info.size && size < info.size)
        throw new Error("O download foi interrompido");
      if (
        info.sha256
          ? (await hashFile(partial)) === info.sha256
          : size === info.size || !info.size
      ) {
        await fs.rename(partial, file);
        return;
      }
      await fs.rm(partial, { force: true });
      throw new Error("O arquivo baixado chegou com defeito");
    } catch (error) {
      signal.throwIfAborted();
      failure = error;
    }
  }
  throw failure;
}
