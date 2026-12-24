/**
 * A Medusa — aplica um remendo VPatch (.pat), usado por instaladores NSIS. O remendo traz a assinatura do arquivo
 * original e a do resultado: só serve para a versão certa, e o resultado é conferido.
 */
import { createHash } from "node:crypto";
import { crc32 } from "node:zlib";

/** "atual" = o arquivo já está remendado; "outra" = é de outra versão. */
export function applyVPatch(
  patch: Buffer,
  source: Buffer
): Buffer | "atual" | "outra" {
  if (patch.toString("latin1", 0, 4) !== "VPAT") throw new Error("VPAT");
  let at = 8;
  const word = patch.readUInt32LE(4);
  const hasHash = word >= 0x80000000;
  const size = hasHash ? 16 : 4;
  const signature = (data: Buffer) => {
    if (hasHash) return [createHash("md5").update(data).digest("hex")];
    const sum = Buffer.alloc(8);
    sum.writeUInt32LE(crc32(data), 0);
    sum.writeUInt32LE(~crc32(data) >>> 0, 4);
    return [sum.toString("hex", 0, 4), sum.toString("hex", 4)];
  };
  const own = signature(source);
  let isDone = false;
  for (let left = word & 0xffffff; left > 0; left--) {
    const blocks = patch.readUInt32LE(at);
    const before = patch.toString("hex", at + 4, at + 4 + size);
    const after = patch.toString("hex", at + 4 + size, at + 4 + size * 2);
    const body = patch.readUInt32LE(at + 4 + size * 2);
    at += 8 + size * 2;
    if (own.includes(before)) {
      const result = build(patch, at, blocks, source);
      if (!signature(result).includes(after)) throw new Error("VPAT");
      return result;
    }
    isDone ||= own.includes(after);
    at += body;
  }
  return isDone ? "atual" : "outra";
}

function build(patch: Buffer, start: number, blocks: number, source: Buffer) {
  const parts: Buffer[] = [];
  let at = start;
  const length = (kind: number) => {
    const width = [1, 2, 4][kind];
    const value = patch.readUIntLE(at, width);
    at += width;
    return value;
  };
  for (let left = blocks; left > 0; left--) {
    const type = patch[at++];
    if (type >= 1 && type <= 3) {
      const size = length(type - 1);
      const from = patch.readUInt32LE(at);
      at += 4;
      parts.push(source.subarray(from, from + size));
    } else if (type >= 5 && type <= 7) {
      const size = length(type - 5);
      parts.push(patch.subarray(at, at + size));
      at += size;
    } else if (type === 255) at += 8;
    else throw new Error("VPAT");
  }
  return Buffer.concat(parts);
}
