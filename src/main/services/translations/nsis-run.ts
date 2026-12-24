/**
 * A Medusa — segue o roteiro de um instalador NSIS sem executá-lo e devolve o que ele mudaria no jogo.
 *
 * Nada é escrito na pasta do jogo: cada mudança fica anotada, com o conteúdo novo numa pasta de trabalho. Só entram
 * operações que a Medusa sabe refazer por inteiro. Qualquer outra que possa mexer em arquivos para tudo (`Unsupported`).
 */
import fs from "node:fs";
import path from "node:path";
import { runPlugin } from "./nsis-plugins";
import { isInstallerPart } from "./package";
import type { NsisScript, TextPart } from "./nsis-script";

/** O roteiro faz algo que a Medusa não sabe refazer. */
export class Unsupported extends Error {}
/** O próprio instalador desistiria neste jogo. */
export class Refused extends Error {}

/** Conteúdo de um arquivo: um arquivo real no disco. null = não existe. */
type Content = string | null;

/** Pastas de mentira para onde os caminhos do Windows apontam. */
export const GAME = "g:\\jogo";
const TEMP = "t:\\temp";
export const PLUGINS = "t:\\temp\\plugins";
const ELSEWHERE = "x:";

export interface RunOptions {
  script: NsisScript;
  /** Pasta do jogo que faz o papel de $INSTDIR. */
  game: string;
  /** Onde guardar os arquivos novos. */
  work: string;
  /** Abre um .zip ou .7z que o instalador traz dentro dele. Devolve a pasta com o conteúdo. */
  unpack: (file: string, password?: string) => string;
  /** Arquivo já extraído que está nesta posição do pacote. */
  fileAt: (offset: number) => string | null;
  signal?: AbortSignal;
}

export interface GameChange {
  /** Caminho a partir da pasta do jogo, com "/". */
  name: string;
  /** null = o arquivo sai do jogo. */
  from: string | null;
}

export const normal = (name: string) => {
  const parts: string[] = [];
  for (const part of name.replaceAll("/", "\\").split("\\")) {
    if (part === "..") parts.pop();
    else if (part && part !== ".") parts.push(part);
  }
  return parts.join("\\");
};

const MAX_STEPS = 5_000_000;
const MAX_DEPTH = 200;

const VARIABLES = {
  command: 20,
  install: 21,
  output: 22,
  exeFolder: 23,
  language: 24,
  temp: 25,
  plugins: 26,
  exePath: 27,
  exeFile: 28,
  window: 29,
  outputCopy: 31,
} as const;
const ERROR_FLAG = 2;

interface OpenFile {
  name: string;
  data: Buffer;
  size: number;
  at: number;
  canWrite: boolean;
  isChanged: boolean;
}

export class Runner {
  readonly variables: (string | undefined)[] = [];
  readonly stack: string[] = [];
  /** Mensagens que o instalador mostraria. */
  readonly messages: string[] = [];
  private readonly flags: number[] = new Array(16).fill(0);
  /** Nome em minúsculas → nome como foi escrito e conteúdo. */
  private readonly files = new Map<
    string,
    { name: string; content: Content }
  >();
  private readonly folders = new Set<string>();
  private readonly open = new Map<string, OpenFile>();
  private readonly searches = new Map<string, string[]>();
  private readonly realNames = new Map<string, Map<string, string>>();
  /** Variáveis que vieram do registro do Windows: dizem do PC, e não deste jogo. */
  private readonly outside = new Set<number>();
  /** Algum caminho do roteiro foi decidido sem prova: pelo registro ou por uma escolha de tela que não houve. */
  private hasGuessed = false;
  private readonly visited = new Set<number>();
  /** Já na parte que instala: um aviso de erro encerra. */
  isStrict = false;
  private steps = 0;
  private counter = 0;

  constructor(readonly options: RunOptions) {
    const { variables } = this;
    variables[VARIABLES.install] = GAME;
    variables[VARIABLES.output] = GAME;
    variables[VARIABLES.outputCopy] = GAME;
    variables[VARIABLES.exeFolder] = TEMP;
    variables[VARIABLES.temp] = TEMP;
    variables[VARIABLES.plugins] = PLUGINS;
    variables[VARIABLES.exePath] = `${TEMP}\\instalador.exe`;
    variables[VARIABLES.exeFile] = "instalador.exe";
    variables[VARIABLES.language] = "1046";
    variables[VARIABLES.window] = "1";
    variables[VARIABLES.command] = "";
  }

  // ===== Arquivos =====

  isInGame = (name: string) => /^g:\\jogo(?:\\|$)/i.test(normal(name));

  /** O caminho de verdade no disco do jogo, sem ligar para maiúsculas. */
  private inDisk(name: string): string | null {
    let folder = this.options.game;
    for (const part of normal(name).split("\\").slice(2)) {
      let names = this.realNames.get(folder);
      if (!names) {
        names = new Map();
        try {
          for (const item of fs.readdirSync(folder))
            names.set(item.toLowerCase(), item);
        } catch {
          // Não é uma pasta.
        }
        this.realNames.set(folder, names);
      }
      const real = names.get(part.toLowerCase());
      if (!real) return null;
      folder = path.join(folder, real);
    }
    return folder;
  }

  /** O arquivo com o conteúdo atual deste caminho. null = não existe. */
  contentOf(name: string): Content {
    const key = normal(name).toLowerCase();
    const known = this.files.get(key);
    if (known) return known.content;
    if (!this.isInGame(name)) return null;
    const real = this.inDisk(name);
    return real && fs.statSync(real).isFile() ? real : null;
  }

  isFolder(name: string): boolean {
    const key = normal(name).toLowerCase();
    if (this.folders.has(key)) return true;
    for (const [file, { content }] of this.files)
      if (content && file.startsWith(`${key}\\`)) return true;
    if (!this.isInGame(name)) return false;
    const real = this.inDisk(name);
    return !!real && fs.statSync(real).isDirectory();
  }

  read(name: string): Buffer {
    const content = this.contentOf(name);
    if (!content) throw new Refused(`falta ${name}`);
    return fs.readFileSync(content);
  }

  put(name: string, content: Content) {
    const clean = normal(name);
    this.files.set(clean.toLowerCase(), { name: clean, content });
  }

  write(name: string, data: Buffer) {
    const file = path.join(this.options.work, `f${this.counter++}`);
    fs.writeFileSync(file, data);
    this.put(name, file);
  }

  makeFolder(name: string) {
    this.folders.add(normal(name).toLowerCase());
  }

  /** Arquivos e pastas dentro de uma pasta, com o nome como aparece no disco. */
  childrenOf(folder: string): string[] {
    const base = normal(folder);
    const key = base.toLowerCase();
    const names = new Map<string, string>();
    if (this.isInGame(base)) {
      const real = this.inDisk(base);
      if (real && fs.statSync(real).isDirectory())
        for (const item of fs.readdirSync(real))
          names.set(item.toLowerCase(), item);
    }
    for (const [file, { name, content }] of this.files) {
      if (!file.startsWith(`${key}\\`)) continue;
      const [first, ...rest] = name.slice(key.length + 1).split("\\");
      if (content) names.set(first.toLowerCase(), first);
      else if (!rest.length) names.delete(first.toLowerCase());
    }
    return [...names.values()];
  }

  /** Caminhos que combinam com um nome com * e ?. */
  matches(pattern: string): string[] {
    const clean = normal(pattern);
    const at = clean.lastIndexOf("\\");
    const [folder, last] = [clean.slice(0, at), clean.slice(at + 1)];
    if (!/[*?]/.test(last))
      return this.contentOf(clean) || this.isFolder(clean) ? [clean] : [];
    const source = last
      .replace(/\*\.\*$/, "*")
      .replace(/[.+^${}()|[\]\\]/g, "\\$&")
      .replaceAll("*", ".*")
      .replaceAll("?", ".");
    const test = new RegExp(`^${source}$`, "i");
    return this.childrenOf(folder)
      .filter((name) => test.test(name))
      .map((name) => `${folder}\\${name}`);
  }

  private remove(pattern: string) {
    for (const name of this.matches(pattern))
      if (this.contentOf(name)) this.put(name, null);
  }

  private removeFolder(folder: string, isDeep: boolean) {
    this.folders.delete(normal(folder).toLowerCase());
    if (!isDeep) return;
    if (normal(folder).toLowerCase() === GAME)
      throw new Unsupported("apaga a pasta do jogo");
    for (const name of this.childrenOf(folder)) {
      const full = `${folder}\\${name}`;
      if (this.contentOf(full)) this.put(full, null);
      else this.removeFolder(full, true);
    }
  }

  private copy(from: string, to: string, isRenaming: boolean): boolean {
    const content = this.contentOf(from);
    if (content) {
      this.put(to, content);
      if (isRenaming) this.put(from, null);
      return true;
    }
    if (!this.isFolder(from)) return false;
    this.makeFolder(to);
    for (const name of this.childrenOf(from))
      this.copy(`${from}\\${name}`, `${to}\\${name}`, isRenaming);
    if (isRenaming) this.folders.delete(normal(from).toLowerCase());
    return true;
  }

  // ===== Textos e variáveis =====

  text(offset: number): string {
    if (offset < 0) return `<texto ${-offset - 1}>`;
    return this.join(this.options.script.text(offset));
  }

  private join(parts: TextPart[]): string {
    return parts
      .map((part) => {
        if (typeof part === "string") return part;
        if ("variable" in part) return this.variables[part.variable] ?? "";
        if ("folder" in part) return `${ELSEWHERE}\\${part.folder.join("-")}`;
        return `<texto ${part.language}>`;
      })
      .join("");
  }

  private variablesIn = (offset: number) =>
    (offset < 0 ? [] : this.options.script.text(offset)).flatMap((part) =>
      typeof part === "object" && "variable" in part ? [part.variable] : []
    );

  /** Uma comparação que depende de fora do jogo é um palpite. */
  private noteGuess(...offsets: number[]) {
    this.hasGuessed ||=
      this.isStrict &&
      offsets
        .flatMap(this.variablesIn)
        .some(
          (item) => this.variables[item] === undefined || this.outside.has(item)
        );
  }

  /** Um caminho não pode depender de uma escolha feita na tela do instalador. */
  private assertKnown(offset: number) {
    const unknown = this.variablesIn(offset).find(
      (item) => this.variables[item] === undefined
    );
    if (this.isStrict && unknown !== undefined)
      throw new Unsupported(`depende de uma escolha ($${unknown})`);
  }

  private path(offset: number): string {
    this.assertKnown(offset);
    return this.absolute(this.text(offset));
  }

  get output() {
    return this.variables[VARIABLES.output]!;
  }

  absolute = (name: string) =>
    /^[a-z]:/i.test(name) ? name : `${this.output}\\${name}`;

  private number(offset: number) {
    const text = this.text(offset).trim();
    const value = /^0x/i.test(text) ? parseInt(text, 16) : parseInt(text, 10);
    return Number.isNaN(value) ? 0 : value | 0;
  }

  private set(variable: number, value: string | number) {
    if (variable < 0) return;
    this.variables[variable] = String(value);
    this.outside.delete(variable);
  }

  fail() {
    this.flags[ERROR_FLAG] = 1;
  }

  // ===== Passos =====

  /** Endereços vêm contados a partir de 1; negativos estão numa variável. */
  private address(value: number) {
    return value < 0 ? parseInt(this.variables[-value - 1] ?? "0", 10) : value;
  }

  /** Percorre os passos a partir de `start` até o fim da função. */
  run(start: number, depth = 0) {
    if (depth > MAX_DEPTH) throw new Unsupported("voltas demais");
    const { entries } = this.options.script;
    let at = start;
    while (entries[at] && entries[at].code !== 1) {
      if (this.isStrict) this.visited.add(at);
      if (++this.steps > MAX_STEPS) throw new Unsupported("passos demais");
      if (this.steps % 4096 === 0) this.options.signal?.throwIfAborted();
      const next = this.address(this.step(at, depth) ?? 0);
      at = next ? next - 1 : at + 1;
    }
  }

  private step(at: number, depth: number): number | void {
    const { code, args } = this.options.script.entries[at];
    const [a, b, c, d, e, f] = args;
    switch (code) {
      case 2: // pular
        return a;
      case 3:
        throw new Refused(this.messages.at(-1) ?? this.text(a));
      case 4:
        throw new Refused(this.messages.at(-1) ?? "o instalador para aqui");
      case 5:
        this.run(this.address(a) - 1, depth + 1);
        return;
      case 11: {
        const folder = this.path(a);
        this.makeFolder(folder);
        if (b) this.set(VARIABLES.output, folder);
        return;
      }
      case 12:
        return this.matches(this.path(a)).length ? b : c;
      case 13:
        this.flags[a] = this.number(b);
        return;
      case 14: {
        const flag = this.flags[c];
        this.flags[c] &= d;
        return flag ? a : b;
      }
      case 15:
        return this.set(a, this.flags[b]);
      case 16: {
        const [from, to] = [this.path(a), this.path(b)];
        if (this.contentOf(to) || !this.copy(from, to, true)) this.fail();
        return;
      }
      case 17:
        return this.set(b, this.text(a));
      case 18:
        this.fail();
        return this.set(a, "");
      case 19: {
        const name = `${TEMP}\\ns${this.counter++}.tmp`;
        this.write(name, Buffer.alloc(0));
        return this.set(a, name);
      }
      case 20:
        return this.extract(a, this.path(b), c);
      case 21:
        return this.remove(this.path(a));
      case 22: {
        this.messages.push(this.text(b));
        // Com o ícone de erro ou de atenção, é o instalador dizendo que não dá.
        const icon = a & 0xf0;
        if (this.isStrict && (icon === 0x10 || icon === 0x30))
          throw new Refused(this.text(b));
        const buttons = a & 0xf;
        const answer = buttons === 4 || buttons === 3 ? 6 : 1;
        if (c === answer) return d;
        if (e === answer) return f;
        return;
      }
      case 23:
        return this.removeFolder(this.path(a), !!(b & 1));
      case 24:
        return this.set(a, this.text(b).length);
      case 25: {
        const text = this.text(b);
        const limit = c ? this.text(c) : "";
        const start = this.number(d);
        const from = start < 0 ? Math.max(0, text.length + start) : start;
        const rest = d ? text.slice(from) : text;
        const size = limit === "" ? rest.length : parseInt(limit, 10) || 0;
        const isOutside = this.variablesIn(b).some((item) =>
          this.outside.has(item)
        );
        this.set(a, rest.slice(0, size));
        if (isOutside) this.outside.add(a);
        return;
      }
      case 26: {
        this.noteGuess(a, b);
        const [one, other] = [this.text(a), this.text(b)];
        const isSame = e
          ? one === other
          : one.toLowerCase() === other.toLowerCase();
        return isSame ? c : d;
      }
      case 27:
        this.fail();
        return this.set(a, "");
      case 28: {
        this.noteGuess(a, b);
        const [one, other] = [this.number(a), this.number(b)];
        if (one === other) return c;
        return one < other ? d : e;
      }
      case 29:
        return this.set(a, this.calculate(this.number(b), this.number(c), d));
      case 30:
        return this.set(a, format(this.text(b), this.number(c)));
      case 31:
        return this.stackStep(a, b, c);
      case 32:
      case 35:
      case 38:
        return this.set(a, 0);
      case 33:
        return this.set(a, 0);
      case 34:
        return c;
      case 41:
        return this.execute(this.text(a));
      case 42:
      case 43:
        this.set(a, 0);
        return this.set(b, 0);
      case 44:
        return runPlugin(
          this,
          path.win32.basename(this.text(a)).toLowerCase(),
          this.text(b).toLowerCase(),
          this.lastPushes(at),
          this.nextPops(at)
        );
      case 46:
        return this.copyFiles(this.path(a), this.path(b));
      case 47:
        return;
      case 48:
        return this.writeIni(this.path(d), [a, b, c]);
      case 49:
        return this.set(a, this.readIni(this.path(d), b, c));
      case 51:
        return this.writeRegistry(this.text(b), this.text(c));
      case 52:
        this.fail();
        this.set(a, "");
        this.outside.add(a);
        return;
      case 53:
        this.fail();
        return this.set(a, "");
      case 54:
        return this.closeFile(this.variables[a] ?? "");
      case 55:
        return this.openFile(a, b, c, this.path(d));
      case 56:
        return this.putText(this.variables[a] ?? "", this.text(b), !!c);
      case 57:
        return this.getText(this.variables[a] ?? "", b, this.number(c), !!d);
      case 58:
        return this.seek(this.variables[a] ?? "", b, this.number(c), d);
      case 59:
        this.searches.delete(this.variables[a] ?? "");
        return;
      case 60:
        return this.nextFound(a, this.variables[b] ?? "");
      case 61: {
        const handle = String(1000 + this.counter++);
        this.searches.set(
          handle,
          this.matches(this.path(c)).map((name) => path.win32.basename(name))
        );
        this.set(b, handle);
        return this.nextFound(a, handle);
      }
      default:
        // Tela, registro do Windows, atalhos e desinstalador: nada que mude o jogo.
        return;
    }
  }

  private calculate(one: number, other: number, operation: number): number {
    switch (operation) {
      case 0:
        return (one + other) | 0;
      case 1:
        return (one - other) | 0;
      case 2:
        return Math.imul(one, other);
      case 3:
      case 10:
        if (!other) {
          this.fail();
          return 0;
        }
        return operation === 3 ? Math.trunc(one / other) : one % other;
      case 4:
        return one | other;
      case 5:
        return one & other;
      case 6:
        return one ^ other;
      case 7:
        return one ? 0 : 1;
      case 8:
        return one || other ? 1 : 0;
      case 9:
        return one && other ? 1 : 0;
      case 11:
        return one << other;
      default:
        return one >> other;
    }
  }

  private stackStep(a: number, b: number, c: number) {
    const { stack } = this;
    if (c) {
      if (stack.length <= c) throw new Unsupported("pilha");
      const top = stack.length - 1;
      [stack[top], stack[top - c]] = [stack[top - c], stack[top]];
    } else if (b) {
      const value = stack.pop();
      if (value === undefined) this.fail();
      this.set(a, value ?? "");
    } else stack.push(this.text(a));
  }

  /** Quantos valores foram postos na pilha logo antes: são os argumentos da chamada. */
  private lastPushes(at: number) {
    const { entries } = this.options.script;
    let count = 0;
    for (let item = at - 1; item >= 0; item--) {
      const { code, args } = entries[item];
      if (code === 31 && !args[1] && !args[2]) count++;
      else if (code !== 13 && code !== 20 && code !== 5) break;
    }
    return count;
  }

  /** Quantos valores são tirados da pilha logo depois: são as respostas da chamada. */
  private nextPops(at: number) {
    const { entries } = this.options.script;
    let count = 0;
    for (let item = at + 1; item < entries.length; item++) {
      const { code, args } = entries[item];
      if (code !== 31 || !args[1] || args[2]) break;
      count++;
    }
    return count;
  }

  private extract(mode: number, name: string, offset: number) {
    const overwrite = mode & 7;
    if (overwrite === 1 && this.contentOf(name)) return;
    const content = this.options.fileAt(offset);
    if (!content) {
      // Créditos e notas que o instalador deixa em Arquivos de Programas não fazem falta.
      if (
        !this.isInGame(name) ||
        isInstallerPart(normal(name).replaceAll("\\", "/"), 0)
      )
        return;
      throw new Unsupported(`não saiu do pacote: ${name}`);
    }
    this.put(name, content);
  }

  /** O registro do Windows é quase sempre do instalador; o idioma do jogo é a exceção que não dá para ignorar. */
  private writeRegistry(key: string, name: string) {
    if (
      /lang|locale|idioma/i.test(name) &&
      !/uninstall|gamevicio|tribo/i.test(key)
    )
      throw new Unsupported(`idioma no registro do Windows: ${key} ${name}`);
  }

  execute(command: string) {
    // O desinstalador da tradução anterior e propagandas.
    if (/desinst|https?:/i.test(command)) return;
    throw new Unsupported(`programa ${command.slice(0, 80)}`);
  }

  private copyFiles(from: string, to: string) {
    const names = this.matches(from);
    if (!names.length) return this.fail();
    const isInto = /[*?]/.test(from) || this.isFolder(to) || /\\$/.test(to);
    for (const name of names)
      this.copy(
        name,
        isInto ? `${to}\\${path.win32.basename(name)}` : to,
        false
      );
  }

  // ===== Arquivos .ini =====

  private iniLines(name: string) {
    return this.contentOf(name)
      ? this.read(name).toString("latin1").split(/\r?\n/)
      : [];
  }

  private findIni(lines: string[], section: string, key: string) {
    const start = lines.findIndex(
      (line) => line.trim().toLowerCase() === `[${section.toLowerCase()}]`
    );
    if (start < 0) return { start, end: -1, at: -1 };
    let end = start + 1;
    let at = -1;
    for (; end < lines.length && !/^\s*\[/.test(lines[end]); end++) {
      const name = lines[end].split("=")[0].trim().toLowerCase();
      if (at < 0 && name === key.toLowerCase()) at = end;
    }
    return { start, end, at };
  }

  private writeIni(file: string, offsets: [number, number, number]) {
    const [section, key, value] = offsets.map((offset) => this.text(offset));
    if (!this.isInGame(file)) return;
    if (!key || !offsets[2]) throw new Unsupported("apaga linhas de um .ini");
    const lines = this.iniLines(file);
    const { start, end, at } = this.findIni(lines, section, key);
    const line = `${key}=${value}`;
    if (at >= 0) lines[at] = line;
    else if (start < 0) lines.push(`[${section}]`, line, "");
    else {
      let place = end;
      while (place > start + 1 && !lines[place - 1].trim()) place--;
      lines.splice(place, 0, line);
    }
    this.write(file, Buffer.from(lines.join("\r\n"), "latin1"));
  }

  private readIni(file: string, section: number, key: number) {
    const lines = this.iniLines(file);
    const { at } = this.findIni(lines, this.text(section), this.text(key));
    if (at < 0) {
      this.fail();
      return "";
    }
    return lines[at].slice(lines[at].indexOf("=") + 1).trim();
  }

  // ===== Leitura e escrita aos pedaços =====

  private openFile(
    variable: number,
    access: number,
    mode: number,
    name: string
  ) {
    const canWrite = !!(access & 0x40000000);
    const content = this.contentOf(name);
    // 1 e 2 = cria do zero; 3 = só se existir; 4 = abre ou cria.
    if (!content && mode === 3) {
      this.fail();
      return this.set(variable, "");
    }
    const isNew = !content || mode === 2;
    const data = isNew ? Buffer.alloc(0) : fs.readFileSync(content!);
    const handle = String(500 + this.counter++);
    this.open.set(handle, {
      name,
      data,
      size: data.length,
      at: 0,
      canWrite,
      isChanged: isNew,
    });
    this.set(variable, handle);
  }

  private closeFile(handle: string) {
    const file = this.open.get(handle);
    this.open.delete(handle);
    if (file?.isChanged && file.canWrite)
      this.write(file.name, file.data.subarray(0, file.size));
  }

  private putText(handle: string, text: string, isByte: boolean) {
    const file = this.open.get(handle);
    if (!file) return this.fail();
    if (this.options.script.isUnicode && !isByte && /[^\0-\x7f]/.test(text))
      throw new Unsupported("escreve texto com acento");
    const bytes = isByte
      ? Buffer.from([parseInt(text, 10) & 0xff])
      : encodeAnsi(text);
    const end = file.at + bytes.length;
    if (end > file.data.length) {
      const larger = Buffer.alloc(Math.max(end, file.data.length * 2, 4096));
      file.data.copy(larger, 0, 0, file.size);
      file.data = larger;
    }
    bytes.copy(file.data, file.at);
    file.at = end;
    file.size = Math.max(file.size, end);
    file.isChanged = true;
  }

  private getText(
    handle: string,
    variable: number,
    limit: number,
    isByte: boolean
  ) {
    const file = this.open.get(handle);
    if (!file || file.at >= file.size) {
      this.fail();
      return this.set(variable, "");
    }
    if (isByte) return this.set(variable, file.data[file.at++]);
    const start = file.at;
    const most = Math.min(file.size, start + (limit > 0 ? limit : 1023));
    let end = start;
    while (end < most) {
      const code = file.data[end++];
      if (code === 10 || code === 0) break;
      if (code === 13) {
        if (file.data[end] === 10 && end < file.size) end++;
        break;
      }
    }
    file.at = end;
    this.set(variable, decodeAnsi(file.data.subarray(start, end)));
  }

  private seek(handle: string, variable: number, to: number, mode: number) {
    const file = this.open.get(handle);
    if (!file) return this.fail();
    const base = [0, file.at, file.size][mode] ?? 0;
    file.at = Math.max(0, base + to);
    if (variable >= 0) this.set(variable, file.at);
  }

  private nextFound(variable: number, handle: string) {
    const name = this.searches.get(handle)?.shift();
    if (name === undefined) this.fail();
    this.set(variable, name ?? "");
  }

  /** Põe no jogo tudo o que há numa pasta de verdade. */
  putFolder(folder: string, to: string) {
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
      const full = path.join(folder, entry.name);
      if (entry.isDirectory()) this.putFolder(full, `${to}\\${entry.name}`);
      else if (entry.isFile()) this.put(`${to}\\${entry.name}`, full);
    }
  }

  // ===== Resultado =====

  /**
   * Arquivos que o roteiro tem em mais de uma versão, quando a escolha entre elas foi um palpite. As que ficaram de
   * fora sem ter outra no lugar mostram que o palpite pode ter deixado algo para trás.
   */
  variants(): Map<string, string[]> {
    const variants = new Map<string, string[]>();
    if (!this.hasGuessed) return variants;
    let output = GAME;
    this.options.script.entries.forEach(({ code, args }, at) => {
      const isPath = code === 20 || (code === 11 && args[1]);
      if (!isPath) return;
      const offset = args[code === 20 ? 1 : 0];
      const isUnknown = this.variablesIn(offset).some(
        (item) => item !== VARIABLES.outputCopy && !this.variables[item]
      );
      const text = this.text(offset);
      const name = /^[a-z]:/i.test(text) ? text : `${output}\\${text}`;
      if (code === 11) {
        output = name;
        return;
      }
      if (this.visited.has(at) || isUnknown || !this.isInGame(name)) return;
      const other = this.options.fileAt(args[2]);
      const chosen = this.files.get(normal(name).toLowerCase())?.content;
      if (!other || isInstallerPart(normal(name).replaceAll("\\", "/"), 0))
        return;
      if (!chosen) throw new Unsupported(`depende de uma escolha: ${name}`);
      if (chosen === other) return;
      const key = normal(name);
      variants.set(key, [...(variants.get(key) ?? [chosen]), other]);
    });
    return variants;
  }

  private isFromGame = (file: string) =>
    !path.relative(this.options.game, file).startsWith("..") &&
    !path.isAbsolute(path.relative(this.options.game, file));

  /** O que ficou diferente na pasta do jogo. */
  changes(): GameChange[] {
    const changes: GameChange[] = [];
    for (const [key, { name, content }] of this.files) {
      if (!key.startsWith(`${GAME}\\`)) continue;
      const relative = name.slice(GAME.length + 1).split("\\");
      const real = this.inDisk(name);
      if (!content && !real) continue;
      if (content && content === real) continue;
      // Cópia que o instalador guarda do original: a Medusa tem a dela.
      if (!real && content && this.isFromGame(content) && BACKUP.test(name))
        continue;
      changes.push({
        name: real
          ? path.relative(this.options.game, real).split(path.sep).join("/")
          : relative.join("/"),
        from: content,
      });
    }
    return changes;
  }
}

const BACKUP =
  /\\(?:[^\\]*(?:backup|bkp)[^\\]*\\.*|[^\\]*\.(?:bak|bkp|old|orig\w*|backup|tr|gv)|__[^\\]*)$/i;

const ansi = new TextDecoder("windows-1252");
export const decodeAnsi = (data: Buffer) => ansi.decode(data);
const ANSI_CODES = new Map(
  Array.from({ length: 256 }, (_, code) => [
    ansi.decode(Uint8Array.of(code)),
    code,
  ])
);
export const encodeAnsi = (text: string) =>
  Buffer.from([...text].map((letter) => ANSI_CODES.get(letter) ?? 63));

const format = (pattern: string, value: number) =>
  pattern.replace(/%(0?)(\d*)[l]?([duxX])/g, (_, zero, width, kind) => {
    const digits =
      kind === "d"
        ? String(value)
        : (value >>> 0).toString(kind === "u" ? 10 : 16);
    return (kind === "X" ? digits.toUpperCase() : digits).padStart(
      Number(width) || 0,
      zero ? "0" : " "
    );
  });

/** Segue o instalador do começo ao fim. */
export function simulate(options: RunOptions): Runner {
  const runner = new Runner(options);
  const { script } = options;
  if (script.onInit >= 0) {
    try {
      runner.run(script.onInit);
    } catch (error) {
      // Sem o jogo no registro do Windows, muitos desistem aqui; as variáveis já postas continuam valendo.
      if (!(error instanceof Refused || error instanceof Unsupported))
        throw error;
    }
  }
  runner.stack.length = 0;
  runner.messages.length = 0;
  runner.variables[VARIABLES.install] = GAME;
  runner.variables[VARIABLES.output] = GAME;
  runner.isStrict = true;
  for (const { code, flags } of script.sections)
    if (code >= 0 && flags & 1) runner.run(code);
  return runner;
}
