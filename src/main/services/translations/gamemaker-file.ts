/**
 * A Medusa — o arquivo de dados de um jogo feito no GameMaker (data.win): frases, código e letras.
 *
 * Lê só o necessário para trocar textos. Ao gravar, o que já existe fica no lugar: o que é novo entra no fim do
 * bloco de frases, e só as páginas de imagem e os sons, que vêm depois, mudam de posição.
 */
import { copyArea, isPng, readPng, writePng, type Picture } from "./png";

interface Chunk {
  start: number;
  size: number;
}

/** Uma instrução, já com os nomes no lugar dos números que mudam de uma versão para outra. */
export interface Instruction {
  /** O que ela faz, com variável, função ou número. */
  token: string;
  /** Frase empurrada por ela: posição na lista de frases. */
  text: number | null;
  /** Função chamada e quantos valores ela recebe. */
  call: { name: string; count: number } | null;
}

export interface Glyph {
  char: number;
  bytes: Buffer;
}
export interface Font {
  index: number;
  /** Nome da letra, sem os recados que alguns estúdios põem nele. */
  face: string;
  size: number;
  at: number;
  /** Onde fica a quantidade de caracteres. */
  countAt: number;
  glyphs: Glyph[];
  /** Posição da área dela na lista de imagens. */
  areaAt: number;
}

const PUSH = new Set([0xc0, 0xc1, 0xc2, 0xc3]);
/** Bytes a mais de cada tipo de valor empurrado. */
const VALUE_SIZE: Record<number, number> = {
  0: 8,
  1: 4,
  2: 4,
  3: 8,
  4: 4,
  5: 4,
  6: 4,
};
const TYPE_TEXT = 6;
const TYPE_VARIABLE = 5;
const TYPE_SHORT = 15;
/** Alinhamento das imagens e dos sons. */
const ALIGN = 128;
/** Primeira versão do código com a posição relativa e os nomes em corrente. */
const MIN_FORMAT = 15;

export class GameMakerFile {
  readonly texts: string[];
  readonly code = new Map<string, { start: number; size: number }>();
  private readonly chunks = new Map<string, Chunk>();
  private readonly order: string[] = [];
  private readonly names = new Map<number, string>();

  /** null = não é do GameMaker ou é de uma versão que ainda não sabemos ler. */
  static open(data: Buffer): GameMakerFile | null {
    try {
      const file = new GameMakerFile(data);
      return file.texts.length && file.code.size ? file : null;
    } catch {
      return null;
    }
  }

  private constructor(readonly data: Buffer) {
    if (data.toString("latin1", 0, 4) !== "FORM") throw new Error("FORM");
    for (let at = 8; at + 8 <= data.length; ) {
      const name = data.toString("latin1", at, at + 4);
      const size = this.int(at + 4);
      this.chunks.set(name, { start: at + 8, size });
      this.order.push(name);
      at += 8 + size;
    }
    if (data[this.chunk("GEN8").start + 1] < MIN_FORMAT)
      throw new Error("GEN8");
    this.texts = this.list("STRG").map((at) => this.textAt(at + 4));
    this.readNames("FUNC", 4, 12, 4);
    this.readNames("VARI", 12, 20, 12);
    for (const at of this.list("CODE")) {
      const start = at + 12 + data.readInt32LE(at + 12);
      this.code.set(this.textAt(this.int(at)), {
        start,
        size: this.int(at + 4),
      });
    }
  }

  private int(at: number) {
    return this.data.readUInt32LE(at);
  }
  private chunk(name: string) {
    const chunk = this.chunks.get(name);
    if (!chunk) throw new Error(name);
    return chunk;
  }
  private list(name: string) {
    const { start } = this.chunk(name);
    return Array.from({ length: this.int(start) }, (_, at) =>
      this.int(start + 4 + at * 4)
    );
  }
  /** Vai até o zero do fim, como o jogo lê: ferramentas de tradução erram o tamanho das frases com acento. */
  private textAt(at: number) {
    const end = this.data.indexOf(0, at);
    if (!at || end < 0) throw new Error("STRG");
    return this.data.toString("utf8", at, end);
  }

  /** Cada uso de uma função ou variável aponta para o uso seguinte. */
  private readNames(name: string, header: number, step: number, count: number) {
    const { start, size } = this.chunk(name);
    const total =
      name === "FUNC" ? this.int(start) : Math.floor((size - header) / step);
    for (let item = 0; item < total; item++) {
      const at = start + header + item * step;
      const label = this.textAt(this.int(at));
      let use = this.int(at + count + 4);
      for (let left = this.int(at + count); left > 0; left--) {
        if (use + 8 > this.data.length) throw new Error("FUNC");
        // A partir de certa versão, a corrente aponta para o nome e não para a instrução.
        this.names.set(use, label);
        use += this.int(use + 4) & 0x7ffffff;
      }
    }
  }

  instructions(name: string): Instruction[] {
    const entry = this.code.get(name);
    if (!entry) return [];
    const list: Instruction[] = [];
    const end = entry.start + entry.size;
    for (let at = entry.start; at < end; ) {
      const word = this.int(at);
      const kind = word >>> 24;
      const type = (word >> 16) & 15;
      const label = () => this.names.get(at) ?? this.names.get(at + 4) ?? "?";
      let size = 4;
      let token = kind.toString(16);
      let text: number | null = null;
      let call: Instruction["call"] = null;
      if (PUSH.has(kind)) {
        const extra = VALUE_SIZE[type] ?? 0;
        size += extra;
        if (type === TYPE_TEXT) text = this.int(at + 4);
        else if (type === TYPE_VARIABLE) token = `v:${label()}`;
        else if (type === TYPE_SHORT) token = `n:${(word << 16) >> 16}`;
        else token = `n:${this.data.toString("hex", at + 4, at + 4 + extra)}`;
      } else if (kind === 0x84) {
        token = `n:${(word << 16) >> 16}`;
      } else if (kind === 0x45) {
        if (type !== TYPE_SHORT) {
          size += 4;
          token = `=:${label()}`;
        }
      } else if (kind === 0xd9) {
        size += 4;
        call = { name: label(), count: word & 0xffff };
        token = `f:${call.name}`;
      } else if (kind === 0xff && type === 2) {
        size += 4;
      }
      list.push({ token, text, call });
      at += size;
    }
    return list;
  }

  // ===== Letras =====

  fonts(): Font[] {
    return this.list("FONT").flatMap((at, index) => {
      // O cabeçalho cresceu com as versões: a lista de caracteres é a que aponta para logo depois dela.
      const countAt = [40, 44, 48, 52, 56, 60]
        .map((offset) => at + offset)
        .find((place) => {
          const count = this.int(place);
          return (
            count > 0 &&
            count < 70_000 &&
            this.int(place + 4) === place + 4 + count * 4
          );
        });
      if (!countAt) return [];
      const places = Array.from({ length: this.int(countAt) }, (_, item) =>
        this.int(countAt + 4 + item * 4)
      );
      const glyphs = places.map((place) => ({
        char: this.data.readUInt16LE(place),
        bytes: this.data.subarray(
          place,
          place + 16 + this.data.readUInt16LE(place + 14) * 4
        ),
      }));
      const raw = this.int(at + 8);
      return [
        {
          index,
          at,
          countAt,
          glyphs,
          face: this.textAt(this.int(at + 4)).split(/ *[(]| +-+ +/)[0],
          // Virou número com vírgula nas versões novas.
          size: Math.round(raw > 10_000 ? this.data.readFloatLE(at + 8) : raw),
          areaAt: this.int(at + 28),
        },
      ];
    });
  }

  private pages: { entries: number[]; step: number; pointer: number } | null =
    null;
  /** Lista das páginas de imagem, e em que campo de cada uma está a posição do conteúdo. */
  private readPages() {
    if (this.pages) return this.pages;
    const entries = this.list("TXTR");
    const { start, size } = this.chunk("TXTR");
    const step = entries.length > 1 ? entries[1] - entries[0] : 0;
    if (
      step < 8 ||
      step > 64 ||
      entries.some((at, i) => at !== entries[0] + i * step)
    )
      throw new Error("TXTR");
    const isContent = (at: number) =>
      at > start &&
      at < start + size &&
      (isPng(this.data, at) ||
        /^(?:2zoq|fioq|DDS )/.test(this.data.toString("latin1", at, at + 4)));
    const fields = Array.from({ length: step / 4 }, (_, at) => at * 4).filter(
      (field) => entries.every((at) => isContent(this.int(at + field)))
    );
    if (fields.length !== 1) throw new Error("TXTR");
    this.pages = { entries, step, pointer: fields[0] };
    return this.pages;
  }

  private readonly pictures = new Map<number, Picture | null>();
  /**
   * Onde as letras de uma fonte podem estar desenhadas. Ferramentas de tradução às vezes erram a página por uma:
   * quem chama confere pelo desenho qual é a certa.
   */
  drawings(font: Font): Drawing[] {
    const at = font.areaAt;
    const read = (field: number) => this.data.readUInt16LE(at + field * 2);
    const area = { x: read(0), y: read(1), width: read(2), height: read(3) };
    // Recorte com bordas cortadas ou reduzido: as posições das letras não seriam as do recorte.
    const isWhole =
      !read(4) && !read(5) && read(6) === area.width && read(7) === area.height;
    if (!isWhole) return [];
    return [read(10), read(10) - 1, read(10) + 1].flatMap((page) => {
      const picture = this.page(page);
      const fits =
        picture &&
        area.x + area.width <= picture.width &&
        area.y + area.height <= picture.height;
      return fits ? [{ picture, area }] : [];
    });
  }

  private page(index: number) {
    if (!this.pictures.has(index)) {
      const { entries, pointer } = this.readPages();
      const content = entries[index] && this.int(entries[index] + pointer);
      this.pictures.set(
        index,
        content ? readPng(this.data.subarray(content)) : null
      );
    }
    return this.pictures.get(index);
  }

  // ===== Gravar =====

  /**
   * O mesmo arquivo com outras frases e letras a mais. Quem guarda a posição antiga de uma frase (nomes de
   * objetos, salas e variáveis) continua lendo a antiga; só o código passa a ver a nova.
   */
  write(changes: Map<number, string>, fonts: ExtendedFont[]): Buffer {
    const strings = this.chunk("STRG");
    const place = this.order.indexOf("STRG");
    if (this.order.slice(place + 1).join() !== "TXTR,AUDO")
      throw new Error("STRG");
    const end = strings.start + strings.size;
    const head = Buffer.from(this.data.subarray(0, end));
    const added: Buffer[] = [];
    let size = 0;
    const append = (bytes: Buffer) => {
      const at = end + size;
      const padded = Buffer.alloc(Math.ceil(bytes.length / 4) * 4);
      bytes.copy(padded);
      added.push(padded);
      size += padded.length;
      return at;
    };
    if (end % 4) added.push(Buffer.alloc((size = 4 - (end % 4))));

    for (const [index, text] of changes) {
      const body = Buffer.from(text, "utf8");
      const bytes = Buffer.alloc(body.length + 5);
      bytes.writeUInt32LE(body.length, 0);
      body.copy(bytes, 4);
      head.writeUInt32LE(append(bytes), strings.start + 4 + index * 4);
    }

    const { entries, step, pointer } = this.readPages();
    const sheet = fonts.length ? drawSheet(fonts) : null;
    for (const [item, { font, glyphs, spots }] of (
      sheet?.fonts ?? []
    ).entries()) {
      const { x, y, width, height } = sheet!.places[item];
      [x, y, width, height, 0, 0, width, height, width, height].forEach(
        (value, field) => head.writeUInt16LE(value, font.areaAt + field * 2)
      );
      head.writeUInt16LE(entries.length, font.areaAt + 20);

      const header = Buffer.from(this.data.subarray(font.at, font.countAt));
      header.writeUInt32LE(
        Math.max(header.readUInt32LE(24), glyphs.at(-1)!.char),
        24
      );
      const base = end + size;
      const table = Buffer.alloc(4 + glyphs.length * 4);
      table.writeUInt32LE(glyphs.length, 0);
      let next = base + header.length + table.length;
      const bodies = glyphs.map((glyph, at) => {
        table.writeUInt32LE(next, 4 + at * 4);
        const bytes = Buffer.from(glyph.bytes);
        const spot = spots.get(glyph.char);
        if (spot) {
          bytes.writeUInt16LE(spot.x, 2);
          bytes.writeUInt16LE(spot.y, 4);
        }
        next += bytes.length;
        return bytes;
      });
      append(Buffer.concat([header, table, ...bodies]));
      head.writeUInt32LE(base, this.chunk("FONT").start + 4 + font.index * 4);
    }

    // Imagens e sons vêm depois: andam um múltiplo do alinhamento e continuam alinhados.
    const extraPage = sheet ? writePng(sheet.picture) : null;
    const textures = this.chunk("TXTR");
    const sounds = this.chunk("AUDO");
    const moveBy = Math.ceil(size / ALIGN) * ALIGN;
    added.push(Buffer.alloc(moveBy - size));
    head.writeUInt32LE(strings.size + moveBy, strings.start - 4);

    const oldEntries = entries[0] - textures.start;
    // Um ponteiro e uma ficha a mais, em múltiplos do alinhamento para o conteúdo não desalinhar.
    const grow = extraPage ? Math.ceil((step + 4) / ALIGN) * ALIGN : 0;
    const textureStart = textures.start + moveBy;
    const count = entries.length + (extraPage ? 1 : 0);
    const firstContent = Math.min(
      ...entries.map((at) => this.int(at + pointer))
    );
    const index = Buffer.alloc(firstContent - textures.start + grow);
    index.writeUInt32LE(count, 0);
    const listEnd = extraPage ? 4 + count * 4 : oldEntries;
    const contents = this.data.subarray(
      firstContent,
      textures.start + textures.size
    );
    const newContentAt = firstContent + moveBy + grow + contents.length;
    const padding = extraPage ? (ALIGN - (newContentAt % ALIGN)) % ALIGN : 0;
    for (let at = 0; at < count; at++) {
      const entryAt = listEnd + at * step;
      index.writeUInt32LE(textureStart + entryAt, 4 + at * 4);
      const source = entries[Math.min(at, entries.length - 1)];
      this.data.copy(index, entryAt, source, source + step);
      index.writeUInt32LE(
        at < entries.length
          ? this.int(source + pointer) + moveBy + grow
          : newContentAt + padding,
        entryAt + pointer
      );
    }
    const page = extraPage
      ? Buffer.concat([Buffer.alloc(padding), extraPage])
      : Buffer.alloc(0);
    const before = textureStart + index.length + contents.length + page.length;
    const soundsBy = Math.ceil((before + 8 - sounds.start) / ALIGN) * ALIGN;
    const texturesSize = sounds.start + soundsBy - 8 - textureStart;

    const soundData = Buffer.from(
      this.data.subarray(sounds.start, sounds.start + sounds.size)
    );
    for (let at = 0; at < this.int(sounds.start); at++)
      soundData.writeUInt32LE(
        this.int(sounds.start + 4 + at * 4) + soundsBy,
        4 + at * 4
      );
    const title = (name: string, length: number) => {
      const bytes = Buffer.alloc(8);
      bytes.write(name, "latin1");
      bytes.writeUInt32LE(length, 4);
      return bytes;
    };
    const out = Buffer.concat([
      head,
      ...added,
      title("TXTR", texturesSize),
      index,
      contents,
      page,
      Buffer.alloc(sounds.start + soundsBy - 8 - before),
      title("AUDO", sounds.size),
      soundData,
    ]);
    out.writeUInt32LE(out.length - 8, 4);
    return out;
  }
}

export interface ExtendedFont {
  font: Font;
  /** Onde a fonte está desenhada hoje. */
  own: Drawing;
  /** Caracteres a mais, com o desenho de cada um. */
  extra: ({ glyph: Glyph } & Drawing)[];
}
export interface Drawing {
  picture: Picture;
  area: Area;
}
interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

const SHEET_WIDTH = 2048;

/** Uma página nova com as fontes inteiras e, embaixo de cada uma, os caracteres a mais. */
function drawSheet(fonts: ExtendedFont[]) {
  const drawn = fonts.map(({ font, own, extra }) => {
    const width = Math.max(own.area.width, 256);
    const spots = new Map<number, { x: number; y: number }>();
    let [x, y, line] = [1, own.area.height + 1, 0];
    for (const { glyph, area } of extra) {
      if (x + area.width + 1 > width) [x, y, line] = [1, y + line + 1, 0];
      spots.set(glyph.char, { x, y });
      x += area.width + 1;
      line = Math.max(line, area.height);
    }
    const glyphs = [...font.glyphs, ...extra.map(({ glyph }) => glyph)].sort(
      (a, b) => a.char - b.char
    );
    return { font, own, extra, spots, glyphs, width, height: y + line + 1 };
  });

  let [x, y, line] = [0, 0, 0];
  const places = drawn.map(({ width, height }) => {
    if (x + width > SHEET_WIDTH) [x, y, line] = [0, y + line, 0];
    const place = { x, y, width, height };
    x += width;
    line = Math.max(line, height);
    return place;
  });
  const height = 2 ** Math.ceil(Math.log2(y + line));
  if (height > 4096) throw new Error("FONT");
  const picture: Picture = {
    width: SHEET_WIDTH,
    height,
    pixels: Buffer.alloc(SHEET_WIDTH * height * 4),
  };
  drawn.forEach(({ own, extra, spots }, at) => {
    const place = places[at];
    copyArea(own.picture, own.area, picture, place.x, place.y);
    for (const { glyph, picture: from, area } of extra) {
      const spot = spots.get(glyph.char)!;
      copyArea(from, area, picture, place.x + spot.x, place.y + spot.y);
    }
  });
  return { fonts: drawn, places, picture };
}
