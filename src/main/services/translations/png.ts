/** A Medusa — lê e grava as imagens PNG das páginas de letras dos jogos. Só RGBA de 8 bits, sem entrelaçamento. */
import zlib from "node:zlib";

export interface Picture {
  width: number;
  height: number;
  /** 4 bytes por ponto. */
  pixels: Buffer;
}

const SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
export const isPng = (data: Buffer, at = 0) =>
  data.subarray(at, at + 8).equals(SIGNATURE);

const paeth = (a: number, b: number, c: number) => {
  const [pa, pb, pc] = [
    Math.abs(b - c),
    Math.abs(a - c),
    Math.abs(a + b - 2 * c),
  ];
  if (pa <= pb && pa <= pc) return a;
  return pb <= pc ? b : c;
};

export function readPng(data: Buffer): Picture | null {
  if (!isPng(data)) return null;
  const width = data.readUInt32BE(16);
  const height = data.readUInt32BE(20);
  // 8 bits, RGBA, sem entrelaçamento.
  if (data[24] !== 8 || data[25] !== 6 || data[28] !== 0) return null;
  const parts: Buffer[] = [];
  for (let at = 8; at + 12 <= data.length; ) {
    const size = data.readUInt32BE(at);
    const name = data.toString("latin1", at + 4, at + 8);
    if (name === "IDAT") parts.push(data.subarray(at + 8, at + 8 + size));
    if (name === "IEND") break;
    at += size + 12;
  }
  const raw = zlib.inflateSync(Buffer.concat(parts));
  const stride = width * 4;
  if (raw.length < (stride + 1) * height) return null;
  const pixels = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const from = y * (stride + 1) + 1;
    const to = y * stride;
    for (let x = 0; x < stride; x++) {
      const left = x >= 4 ? pixels[to + x - 4] : 0;
      const up = y ? pixels[to + x - stride] : 0;
      const corner = x >= 4 && y ? pixels[to + x - stride - 4] : 0;
      const guess = [0, left, up, (left + up) >> 1, 0][filter] ?? 0;
      pixels[to + x] =
        raw[from + x] + (filter === 4 ? paeth(left, up, corner) : guess);
    }
  }
  return { width, height, pixels };
}

const block = (name: string, data: Buffer) => {
  const body = Buffer.concat([Buffer.from(name, "latin1"), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(zlib.crc32(body) >>> 0, body.length + 4);
  return out;
};

export function writePng({ width, height, pixels }: Picture): Buffer {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 6, 0, 0, 0], 8);
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++)
    pixels.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  return Buffer.concat([
    SIGNATURE,
    block("IHDR", header),
    block("IDAT", zlib.deflateSync(raw, { level: 9 })),
    block("IEND", Buffer.alloc(0)),
  ]);
}

export function copyArea(
  from: Picture,
  area: { x: number; y: number; width: number; height: number },
  to: Picture,
  x: number,
  y: number
) {
  for (let row = 0; row < area.height; row++) {
    const start = ((area.y + row) * from.width + area.x) * 4;
    from.pixels.copy(
      to.pixels,
      ((y + row) * to.width + x) * 4,
      start,
      start + area.width * 4
    );
  }
}
