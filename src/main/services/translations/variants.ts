/**
 * A Medusa — de várias versões do mesmo arquivo traduzido, qual é a deste jogo? Cada versão do jogo tem frases e
 * identificadores próprios: vence a tradução que cobre mais dos que estão no jogo e, no empate, a que traz menos
 * coisas que ele não tem. Sem um vencedor claro, nenhuma serve.
 */
import fs from "node:fs";
import path from "node:path";
import { listArchive } from "./package";
import { decodeText, readPhrases } from "./phrases";

interface Tools {
  sevenZip: string;
  unpack: (file: string) => string;
}

const IMAGE = /\.(?:bmp|jpe?g|png|tga|dds|ico|gif)$/i;
const MAX_ARCHIVES = 60;

const isZip = (file: string) => {
  const head = Buffer.alloc(4);
  const handle = fs.openSync(file, "r");
  try {
    fs.readSync(handle, head, 0, 4, 0);
  } finally {
    fs.closeSync(handle);
  }
  return head.readUInt32LE(0) === 0x04034b50;
};

const filesIn = (folder: string): string[] =>
  fs.existsSync(folder)
    ? fs.readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
        const full = path.join(folder, entry.name);
        if (entry.isDirectory()) return filesIn(full);
        return entry.isFile() ? [full] : [];
      })
    : [];

/** Tudo o que identifica o conteúdo de um texto: nomes das frases e as próprias frases. */
function contentsOf(data: Buffer): Set<string> | null {
  const decoded = decodeText(data);
  if (!decoded) return null;
  const { entries } = readPhrases(decoded.text);
  return new Set(
    entries.flatMap(({ key, start, end }) => [
      `#${key}`,
      decoded.text.slice(start, end).trim(),
    ])
  );
}

/** Os textos do jogo que uma das opções também traz: nome → conteúdo. */
async function gameTexts(
  target: string,
  wanted: Set<string>,
  { sevenZip, unpack }: Tools
): Promise<Map<string, Buffer>> {
  const texts = new Map<string, Buffer>();
  const extension = path.extname(target).toLowerCase();
  // O arquivo mais novo do jogo é o que vale: atualizações põem outro ao lado do original.
  const archives = filesIn(path.dirname(target))
    .filter(
      (file) =>
        file.toLowerCase() !== target.toLowerCase() &&
        path.extname(file).toLowerCase() === extension &&
        isZip(file)
    )
    .map((file) => ({ file, date: fs.statSync(file).mtimeMs }))
    .sort((a, b) => b.date - a.date)
    .slice(0, MAX_ARCHIVES);
  for (const { file } of archives) {
    const names = (await listArchive(sevenZip, file)).map(({ path: name }) =>
      name.toLowerCase()
    );
    const isUseful = names.some((name) => wanted.has(name) && !texts.has(name));
    // Só os que são de textos: os de sons e cenários têm centenas de megas.
    if (!isUseful || fs.statSync(file).size > 64 * 1024 * 1024) continue;
    const folder = unpack(file);
    for (const full of filesIn(folder)) {
      const name = nameIn(folder, full);
      if (wanted.has(name) && !texts.has(name))
        texts.set(name, fs.readFileSync(full));
    }
  }
  return texts;
}

const nameIn = (folder: string, file: string) =>
  path.relative(folder, file).split(path.sep).join("/").toLowerCase();

/** null = não dá para saber. */
export async function pickVariant(
  target: string,
  options: string[],
  tools: Tools
): Promise<string | null> {
  // Uma imagem diferente não faz mal ao jogo: fica a que o instalador escolheria.
  if (IMAGE.test(target)) return options[0];

  const contents = options.map((option) => {
    if (!isZip(option)) return new Map([["", fs.readFileSync(option)]]);
    const folder = tools.unpack(option);
    return new Map(
      filesIn(folder).map((file) => [
        nameIn(folder, file),
        fs.readFileSync(file),
      ])
    );
  });
  const names = new Set(contents.flatMap((files) => [...files.keys()]));
  const own = names.has("")
    ? new Map(fs.existsSync(target) ? [["", fs.readFileSync(target)]] : [])
    : await gameTexts(target, names, tools);

  const scores = contents.map((files) => {
    let covered = 0;
    let extra = 0;
    for (const [name, data] of own) {
      const wanted = contentsOf(data);
      const given = files.has(name) ? contentsOf(files.get(name)!) : null;
      if (!wanted || !given) continue;
      const shared = [...given].filter((item) => wanted.has(item)).length;
      covered += shared;
      extra += given.size - shared;
    }
    return { covered, extra };
  });
  const order = options
    .map((option, at) => ({ option, ...scores[at] }))
    .sort((a, b) => b.covered - a.covered || a.extra - b.extra);
  const [best, second] = order;
  const isClear =
    best.covered > 0 &&
    (best.covered !== second.covered || best.extra !== second.extra);
  return isClear ? best.option : null;
}
