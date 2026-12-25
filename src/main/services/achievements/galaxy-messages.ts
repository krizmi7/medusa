/**
 * Medusa — as mensagens que a DLL da GOG (Galaxy) troca com o programa GOG Galaxy, na porta 9977 do próprio PC.
 *
 * Só o necessário para as conquistas. Contas puras: sem rede, disco nem banco. Escrito a partir das definições de
 * domínio público (CC0) de Yepoleb/gog_protocols e conferido com a DLL original da GOG.
 * Testado em scripts/medusa/test-conquistas.mjs.
 */

/** Cada mensagem: 2 bytes com o tamanho do cabeçalho, o cabeçalho e o conteúdo. */
export interface GalaxyMessage {
  group: number;
  type: number;
  /** Número do pedido, repetido na resposta. */
  request?: number;
  body: Buffer;
}

type Fields = Map<number, number | bigint | Buffer>;

/** Uma mensagem de conquistas tem dezenas de bytes; muito acima disso não é a DLL da GOG. */
const MAX_BODY = 1024 * 1024;

const GROUP = { service: 1, notices: 2 };
const NOT_IMPLEMENTED = 501;
const UNAVAILABLE = 503;

/** Usuário local, sem conta. É sempre o mesmo: alguns jogos usam o número no nome da pasta de saves. */
const USER_NUMBER = 46899977000000001n;
const LOCAL_USER = (2n << 56n) | USER_NUMBER;
/** Como esse número pode aparecer no nome de uma pasta: com ou sem o tipo, em decimal ou hexadecimal. */
export const LOCAL_USER_NAMES = [USER_NUMBER, LOCAL_USER].flatMap((value) => [
  value.toString(),
  value.toString(16),
]);
/** Os números das conquistas são só desta conversa. */
const FIRST_ID = 1000;

function readFields(data: Buffer): Fields {
  const fields: Fields = new Map();
  let at = 0;
  const varint = () => {
    let value = 0n;
    for (let shift = 0n; shift < 70n; shift += 7n) {
      const byte = data.readUInt8(at++);
      value |= BigInt(byte & 127) << shift;
      if (byte < 128) return value;
    }
    throw RangeError("varint");
  };
  while (at < data.length) {
    const tag = Number(varint());
    const kind = tag & 7;
    let value: number | bigint | Buffer;
    if (kind === 0) value = varint();
    else if (kind === 1) {
      value = data.readBigUInt64LE(at);
      at += 8;
    } else if (kind === 5) {
      value = data.readUInt32LE(at);
      at += 4;
    } else if (kind === 2) {
      const size = Number(varint());
      if (at + size > data.length) throw RangeError("texto");
      value = data.subarray(at, at + size);
      at += size;
    } else throw RangeError("campo");
    fields.set(tag >>> 3, value);
  }
  return fields;
}

const numberIn = (fields: Fields, id: number) => {
  const value = fields.get(id);
  return value === undefined || Buffer.isBuffer(value) ? 0 : Number(value);
};

function varint(value: number | bigint) {
  const bytes: number[] = [];
  let left = BigInt(value);
  do {
    const byte = Number(left & 127n);
    left >>= 7n;
    bytes.push(left ? byte | 128 : byte);
  } while (left);
  return Buffer.from(bytes);
}

const number = (id: number, value: number) =>
  Buffer.concat([varint(id << 3), varint(value)]);

const text = (id: number, value: string | Buffer) => {
  const data = Buffer.from(value as string);
  return Buffer.concat([varint((id << 3) | 2), varint(data.length), data]);
};

const long = (id: number, value: number | bigint) => {
  const data = Buffer.alloc(8);
  data.writeBigUInt64LE(BigInt(value));
  return Buffer.concat([varint((id << 3) | 1), data]);
};

const seconds = (id: number, value: number) => {
  const data = Buffer.alloc(4);
  data.writeUInt32LE(value);
  return Buffer.concat([varint((id << 3) | 5), data]);
};

/** Junta o que chega pela rede e devolve as mensagens completas. */
export class GalaxyReader {
  private pending = Buffer.alloc(0);

  public push(data: Buffer): GalaxyMessage[] {
    this.pending = Buffer.concat([this.pending, data]);
    const messages: GalaxyMessage[] = [];
    while (this.pending.length >= 2) {
      const start = 2 + this.pending.readUInt16BE(0);
      if (this.pending.length < start) break;
      const header = readFields(this.pending.subarray(2, start));
      const size = numberIn(header, 3);
      if (size > MAX_BODY) throw RangeError("mensagem grande demais");
      if (this.pending.length < start + size) break;
      messages.push({
        group: numberIn(header, 1),
        type: numberIn(header, 2),
        request: header.has(4) ? numberIn(header, 4) : undefined,
        body: this.pending.subarray(start, start + size),
      });
      this.pending = this.pending.subarray(start + size);
    }
    return messages;
  }
}

function reply(to: GalaxyMessage, body: Buffer | null, code = NOT_IMPLEMENTED) {
  const content = body ?? Buffer.alloc(0);
  const header = Buffer.concat([
    number(1, to.group),
    // A resposta é sempre o número seguinte ao do pedido.
    number(2, to.type + 1),
    number(3, content.length),
    ...(to.request === undefined ? [] : [number(100, to.request)]),
    ...(body ? [] : [number(101, code)]),
  ]);
  const size = Buffer.alloc(2);
  size.writeUInt16BE(header.length);
  return Buffer.concat([size, header, content]);
}

export interface GalaxyAchievement {
  name: string;
  displayName: string;
  description: string;
  /** Em ms; null = ainda bloqueada. */
  unlockTime: number | null;
}

export interface GalaxyGame {
  userName: string;
  achievements: () => Promise<GalaxyAchievement[]>;
  /** O jogo avisou: esta conquista foi liberada agora. */
  unlock: (name: string, time: number) => void;
}

/**
 * "waiting" = ainda não se viu; "taken" = o GOG Galaxy está com a porta; "silent" = jogou e não procurou;
 * "protected" = a Medusa parou de atender, porque o jogo trocava de pasta de saves.
 */
export type GalaxyState =
  | "linked"
  | "silent"
  | "waiting"
  | "taken"
  | "protected";

/** A conversa com um jogo, uma mensagem por vez. `find`: que jogo é, pelo número que ele tem na GOG. */
export function galaxyTalk(
  find: (clientId: string) => Promise<GalaxyGame | null>
) {
  let game: GalaxyGame | null = null;
  let names: string[] = [];

  const signIn = async (message: GalaxyMessage) => {
    const clientId = String(readFields(message.body).get(1) ?? "");
    game ??= await find(clientId);
    if (!game) return reply(message, null, UNAVAILABLE);
    // Sem o código de uma conta (campo 1), a DLL segue no modo sem internet e nem procura a GOG.
    const answer = [
      number(2, 0),
      long(3, LOCAL_USER),
      text(4, game.userName),
      number(5, 0),
    ];
    return reply(message, Buffer.concat(answer));
  };

  const listAchievements = async (message: GalaxyMessage) => {
    const list = (await game?.achievements()) ?? [];
    names = list.map(({ name }) => name);
    const items = list.map((item, index) =>
      text(
        1,
        Buffer.concat([
          long(1, FIRST_ID + index),
          text(2, item.name),
          text(3, item.displayName),
          text(4, item.description),
          text(5, ""),
          text(6, ""),
          number(7, 1),
          ...(item.unlockTime === null
            ? []
            : [seconds(8, Math.max(1, Math.trunc(item.unlockTime / 1000)))]),
        ])
      )
    );
    const answer = [...items, text(2, "en-US"), text(3, "all_visible")];
    return reply(message, Buffer.concat(answer));
  };

  const unlock = (message: GalaxyMessage) => {
    const fields = readFields(message.body);
    const name = names[numberIn(fields, 1) - FIRST_ID];
    if (!game || !name) return reply(message, null);
    game.unlock(name, numberIn(fields, 2) * 1000);
    return reply(message, Buffer.alloc(0));
  };

  return async (message: GalaxyMessage): Promise<Buffer> => {
    const done = () => reply(message, Buffer.alloc(0));
    if (message.group === GROUP.notices) {
      if (message.type === 1) return done();
      if (message.type === 3) return reply(message, message.body);
      return reply(message, null);
    }
    if (message.group !== GROUP.service) return reply(message, null);
    switch (message.type) {
      case 3:
        return signIn(message);
      // Contadores do jogo: a Medusa não sabe os nomes deles, então a lista vai vazia.
      case 15:
      case 17:
      case 19:
      // Tirar conquistas: o jogo pode pedir, mas a Medusa guarda o que já foi ganho.
      case 27:
      case 29:
      case 49:
        return done();
      case 23:
        return listAchievements(message);
      case 25:
        return unlock(message);
      case 43:
        return reply(message, number(1, 0));
      default:
        return reply(message, null);
    }
  };
}

/** Só um jogo pode ser o dono do número: o que o declara ou, sem declaração, o único que está aberto. */
export function ownerOf<T extends { clientId: string | null }>(
  list: T[],
  clientId: string
): T | null {
  const exact = list.find((item) => item.clientId === clientId);
  if (exact) return exact;
  const undeclared = list.filter((item) => item.clientId === null);
  return undeclared.length === 1 ? undeclared[0] : null;
}
