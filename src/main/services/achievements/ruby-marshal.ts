/**
 * Medusa — leitor do formato Marshal 4.8 do Ruby (arquivos .rvdata2 do RPG Maker VX Ace).
 *
 * Só LÊ: monta objetos simples ({ __class, ...variáveis }) e nunca executa nada do arquivo.
 * Tipos com serialização própria do RGSS (Table, Color, Tone, Rect via _dump; Game_Interpreter
 * via marshal_dump) viram { __class, __user: bytes } / { __class, __dump: valor }.
 * Sem dependências: testado por scripts/medusa/test-black-souls.mjs.
 */

export interface RubyObject {
  __class: string;
  [ivar: string]: unknown;
}

export class RubySymbol {
  constructor(public readonly name: string) {}
  toString() {
    return `:${this.name}`;
  }
}

/** Hash do Ruby: as chaves podem ser arrays/objetos, então guarda os pares em ordem. */
export class RubyHash {
  entries: [unknown, unknown][] = [];
  default: unknown = null;
  get(key: unknown) {
    return this.entries.find(([k]) => sameKey(k, key))?.[1];
  }
}

function sameKey(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (a instanceof RubySymbol && b instanceof RubySymbol) return a.name === b.name;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((item, i) => sameKey(item, b[i]));
  return false;
}

class Reader {
  private pos = 0;
  private symbols: string[] = [];
  private objects: unknown[] = [];
  /** raw = textos voltam como bytes (os scripts do RPG Maker são textos binários, compactados com zlib). */
  constructor(private readonly buf: Uint8Array, private readonly raw = false) {}

  get offset() {
    return this.pos;
  }

  private byte() {
    if (this.pos >= this.buf.length) throw new Error("Marshal: fim inesperado do arquivo");
    return this.buf[this.pos++];
  }

  private bytes(length: number) {
    if (length < 0 || this.pos + length > this.buf.length) throw new Error("Marshal: tamanho inválido");
    const out = this.buf.subarray(this.pos, this.pos + length);
    this.pos += length;
    return out;
  }

  private long(): number {
    const c = (this.byte() << 24) >> 24; // com sinal
    if (c === 0) return 0;
    if (c >= 5) return c - 5;
    if (c <= -5) return c + 5;
    if (c > 0) {
      let x = 0;
      for (let i = 0; i < c; i++) x |= this.byte() << (8 * i);
      return x >>> 0 === x ? x : x >>> 0;
    }
    let x = -1;
    for (let i = 0; i < -c; i++) {
      x &= ~(0xff << (8 * i));
      x |= this.byte() << (8 * i);
    }
    return x;
  }

  private text(raw: Uint8Array) {
    return new TextDecoder("utf-8").decode(raw);
  }

  private symbolName(): string {
    const type = this.byte();
    if (type === 0x3a) {
      const name = this.text(this.bytes(this.long()));
      this.symbols.push(name);
      return name;
    }
    if (type === 0x3b) return this.symbols[this.long()];
    if (type === 0x49) {
      // símbolo com codificação: lê e descarta as variáveis (E/encoding)
      const name = this.symbolName();
      const count = this.long();
      for (let i = 0; i < count; i++) {
        this.symbolName();
        this.value();
      }
      return name;
    }
    throw new Error(`Marshal: símbolo esperado (0x${type.toString(16)})`);
  }

  private keep<T>(value: T): T {
    this.objects.push(value);
    return value;
  }

  start() {
    const major = this.byte();
    const minor = this.byte();
    if (major !== 4 || minor !== 8) throw new Error(`Marshal: versão ${major}.${minor} não suportada`);
    return this.value();
  }

  value(): unknown {
    const type = this.byte();
    switch (type) {
      case 0x30: // 0
        return null;
      case 0x54: // T
        return true;
      case 0x46: // F
        return false;
      case 0x69: // i
        return this.long();
      case 0x3a: // :
        this.pos--;
        return new RubySymbol(this.symbolName());
      case 0x3b: // ;
        return new RubySymbol(this.symbols[this.long()]);
      case 0x40: // @ (referência a objeto já lido)
        return this.objects[this.long()];
      case 0x49: {
        // I: objeto com variáveis de instância (strings com codificação)
        const inner = this.value();
        const count = this.long();
        for (let i = 0; i < count; i++) {
          const name = this.symbolName();
          const ivar = this.value();
          if (inner && typeof inner === "object" && !(inner instanceof Uint8Array)) (inner as Record<string, unknown>)[name] = ivar;
        }
        return inner;
      }
      case 0x22: // " string
        return this.keep(this.raw ? Uint8Array.from(this.bytes(this.long())) : this.text(this.bytes(this.long())));
      case 0x66: // f float
        return this.keep(Number.parseFloat(this.text(this.bytes(this.long()))) || 0);
      case 0x6c: {
        // l bignum
        const sign = this.byte();
        const words = this.long();
        const raw = this.bytes(words * 2);
        let n = 0n;
        for (let i = raw.length - 1; i >= 0; i--) n = (n << 8n) | BigInt(raw[i]);
        return this.keep(Number(sign === 0x2d ? -n : n));
      }
      case 0x5b: {
        // [ array
        const out: unknown[] = this.keep([]);
        const length = this.long();
        for (let i = 0; i < length; i++) out.push(this.value());
        return out;
      }
      case 0x7b: // { hash
      case 0x7d: {
        // } hash com default
        const hash = this.keep(new RubyHash());
        const length = this.long();
        for (let i = 0; i < length; i++) hash.entries.push([this.value(), this.value()]);
        if (type === 0x7d) hash.default = this.value();
        return hash;
      }
      case 0x6f: {
        // o objeto
        const object: RubyObject = { __class: "" };
        this.keep(object);
        object.__class = this.symbolName();
        const count = this.long();
        for (let i = 0; i < count; i++) {
          const name = this.symbolName();
          object[name.replace(/^@/, "")] = this.value();
        }
        return object;
      }
      case 0x75: {
        // u: _dump (Table, Color, Tone, Rect…)
        const name = this.symbolName();
        return this.keep({ __class: name, __user: this.bytes(this.long()) } as RubyObject);
      }
      case 0x55: {
        // U: marshal_dump (ex.: Game_Interpreter)
        const object: RubyObject = { __class: "" };
        this.keep(object);
        object.__class = this.symbolName();
        object.__dump = this.value();
        return object;
      }
      case 0x53: {
        // S struct
        const object: RubyObject = { __class: "" };
        this.keep(object);
        object.__class = this.symbolName();
        const count = this.long();
        for (let i = 0; i < count; i++) object[this.symbolName()] = this.value();
        return object;
      }
      case 0x43: {
        // C: subclasse de String/Array/Hash
        this.symbolName();
        return this.value();
      }
      case 0x65: {
        // e: objeto estendido por módulo
        this.symbolName();
        return this.value();
      }
      case 0x63: // c classe
      case 0x6d: // m módulo
      case 0x4d: // M classe/módulo antigo
        return this.keep({ __class: "Class", name: this.text(this.bytes(this.long())) } as RubyObject);
      case 0x2f: {
        // / regexp
        const source = this.text(this.bytes(this.long()));
        this.byte();
        return this.keep(source);
      }
      case 0x64: // d data
        throw new Error("Marshal: tipo Data não suportado");
      default:
        throw new Error(`Marshal: tipo desconhecido 0x${type.toString(16)} na posição ${this.pos - 1}`);
    }
  }
}

/** Lê um ou mais valores Marshal gravados em sequência (o save do VX Ace tem dois: cabeçalho e conteúdo). */
export function readMarshalSequence(data: Uint8Array, max = 8): unknown[] {
  const values: unknown[] = [];
  let rest = data;
  while (rest.length >= 2 && values.length < max) {
    const reader = new Reader(rest);
    values.push(reader.start());
    rest = rest.subarray(reader.offset);
  }
  return values;
}

export function readMarshal(data: Uint8Array): unknown {
  return new Reader(data).start();
}

/** Como readMarshal, mas os textos voltam como bytes (Scripts.rvdata2: código compactado com zlib). */
export function readMarshalRaw(data: Uint8Array): unknown {
  return new Reader(data, true).start();
}

/** Atalho: valor de um Hash do Ruby cuja chave é um símbolo. */
export function symbolKey(hash: unknown, name: string): unknown {
  if (!(hash instanceof RubyHash)) return undefined;
  return hash.entries.find(([key]) => key instanceof RubySymbol && key.name === name)?.[1];
}
