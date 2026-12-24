/**
 * A Medusa — descompacta só o começo de um instalador NSIS, onde fica o roteiro dele. Os arquivos em si saem pelo
 * 7-Zip, que não mostra o roteiro. O formato LZMA e o BZip2 são públicos; o do NSIS é o BZip2 sem as assinaturas.
 */

/** Descompacta LZMA (com os 5 bytes de propriedades no começo) até ter `wanted` bytes. */
export function inflateLzma(input: Buffer, wanted: number): Buffer {
  const properties = input[0];
  if (properties >= 225) throw new Error("LZMA");
  const lc = properties % 9;
  const lp = Math.floor(properties / 9) % 5;
  const pb = Math.floor(properties / 45);
  const output = Buffer.alloc(wanted);
  let size = 0;
  let at = 5;
  let range = 0xffffffff;
  let code = 0;
  at++;
  for (let i = 0; i < 4; i++) code = ((code << 8) | input[at++]) >>> 0;

  const probabilities = (count: number) => new Uint16Array(count).fill(1024);
  const bit = (probs: Uint16Array, index: number) => {
    const bound = (range >>> 11) * probs[index];
    let result = 0;
    if (code < bound) {
      range = bound;
      probs[index] += (2048 - probs[index]) >> 5;
    } else {
      range -= bound;
      code -= bound;
      probs[index] -= probs[index] >> 5;
      result = 1;
    }
    if (range < 0x1000000) {
      if (at > input.length + 8) throw new Error("LZMA");
      range = (range << 8) >>> 0;
      code = ((code << 8) | (input[at++] ?? 0)) >>> 0;
    }
    return result;
  };
  const tree = (probs: Uint16Array, bits: number, base = 0) => {
    let node = 1;
    for (let i = 0; i < bits; i++) node = (node << 1) | bit(probs, base + node);
    return node - (1 << bits);
  };
  const reverseTree = (probs: Uint16Array, bits: number, base = 0) => {
    let node = 1;
    let value = 0;
    for (let i = 0; i < bits; i++) {
      const next = bit(probs, base + node);
      node = (node << 1) | next;
      value |= next << i;
    }
    return value;
  };
  const direct = (bits: number) => {
    let value = 0;
    for (let i = 0; i < bits; i++) {
      range >>>= 1;
      const isOne = code >= range;
      if (isOne) code -= range;
      value = value * 2 + (isOne ? 1 : 0);
      if (range < 0x1000000) {
        range = (range << 8) >>> 0;
        code = ((code << 8) | (input[at++] ?? 0)) >>> 0;
      }
    }
    return value;
  };
  const lengths = () => ({
    choice: probabilities(2),
    low: probabilities(16 << 3),
    middle: probabilities(16 << 3),
    high: probabilities(256),
  });
  const readLength = (coder: ReturnType<typeof lengths>, state: number) => {
    if (!bit(coder.choice, 0)) return tree(coder.low, 3, state << 3);
    if (!bit(coder.choice, 1)) return 8 + tree(coder.middle, 3, state << 3);
    return 16 + tree(coder.high, 8);
  };

  const literals = probabilities(0x300 << (lc + lp));
  const isMatch = probabilities(12 << 4);
  const isRep = probabilities(12);
  const isRepG0 = probabilities(12);
  const isRepG1 = probabilities(12);
  const isRepG2 = probabilities(12);
  const isRep0Long = probabilities(12 << 4);
  const slots = probabilities(4 << 6);
  const special = probabilities(128);
  const align = probabilities(16);
  const matchLength = lengths();
  const repLength = lengths();
  const reps = [0, 0, 0, 0];
  let state = 0;

  while (size < wanted) {
    const position = size & ((1 << pb) - 1);
    if (!bit(isMatch, (state << 4) + position)) {
      const previous = size ? output[size - 1] : 0;
      const base =
        0x300 * (((size & ((1 << lp) - 1)) << lc) + (previous >> (8 - lc)));
      let symbol = 1;
      if (state >= 7) {
        let match = output[size - reps[0] - 1];
        while (symbol < 0x100) {
          const expected = (match >> 7) & 1;
          match <<= 1;
          const next = bit(literals, base + ((1 + expected) << 8) + symbol);
          symbol = (symbol << 1) | next;
          if (expected !== next) break;
        }
      }
      while (symbol < 0x100)
        symbol = (symbol << 1) | bit(literals, base + symbol);
      output[size++] = symbol & 0xff;
      if (state < 4) state = 0;
      else state -= state < 10 ? 3 : 6;
      continue;
    }
    let length: number;
    if (bit(isRep, state)) {
      if (!bit(isRepG0, state)) {
        if (!bit(isRep0Long, (state << 4) + position)) {
          state = state < 7 ? 9 : 11;
          output[size] = output[size - reps[0] - 1];
          size++;
          continue;
        }
      } else {
        const item = !bit(isRepG1, state) ? 1 : 2 + bit(isRepG2, state);
        reps.unshift(...reps.splice(item, 1));
      }
      length = readLength(repLength, position);
      state = state < 7 ? 8 : 11;
    } else {
      reps.pop();
      length = readLength(matchLength, position);
      state = state < 7 ? 7 : 10;
      const slot = tree(slots, 6, Math.min(length, 3) << 6);
      let distance = slot;
      if (slot >= 4) {
        const bits = (slot >> 1) - 1;
        distance = (2 | (slot & 1)) * 2 ** bits;
        if (slot < 14) distance += reverseTree(special, bits, distance - slot);
        else distance += direct(bits - 4) * 16 + reverseTree(align, 4);
      }
      if (distance === 0xffffffff) break;
      reps.unshift(distance);
    }
    if (reps[0] >= size) throw new Error("LZMA");
    for (let left = length + 2; left > 0 && size < wanted; left--) {
      output[size] = output[size - reps[0] - 1];
      size++;
    }
  }
  return output.subarray(0, size);
}

/** Descompacta o BZip2 do NSIS até ter `wanted` bytes. */
export function inflateBzip2(input: Buffer, wanted: number): Buffer {
  let at = 0;
  let held = 0;
  let count = 0;
  const bits = (amount: number) => {
    while (count < amount) {
      if (at > input.length + 8) throw new Error("BZip2");
      held = ((held << 8) | (input[at++] ?? 0)) & 0xffffffff;
      count += 8;
    }
    count -= amount;
    const value = (held >>> count) & (2 ** amount - 1);
    held &= 2 ** count - 1;
    return value;
  };
  const chunks: Buffer[] = [];
  let size = 0;
  while (size < wanted && bits(8) === 0x31) {
    const block = readBlock(bits);
    chunks.push(block);
    size += block.length;
  }
  return Buffer.concat(chunks).subarray(0, wanted);
}

const BLOCK = 900_000;

function readBlock(bits: (amount: number) => number): Buffer {
  const origin = bits(24);
  const groups = bits(16);
  const symbols: number[] = [];
  for (let high = 0; high < 16; high++) {
    if (!(groups & (0x8000 >> high))) continue;
    const used = bits(16);
    for (let low = 0; low < 16; low++)
      if (used & (0x8000 >> low)) symbols.push(high * 16 + low);
  }
  const alphabet = symbols.length + 2;
  const tableCount = bits(3);
  const selectorCount = bits(15);
  if (tableCount < 2 || tableCount > 6 || !selectorCount)
    throw new Error("BZip2");
  const order = Array.from({ length: tableCount }, (_, item) => item);
  const selectors: number[] = [];
  for (let i = 0; i < selectorCount; i++) {
    let place = 0;
    while (bits(1)) if (++place >= tableCount) throw new Error("BZip2");
    order.unshift(...order.splice(place, 1));
    selectors.push(order[0]);
  }
  const tables = Array.from({ length: tableCount }, () => {
    const sizes: number[] = [];
    let length = bits(5);
    for (let i = 0; i < alphabet; i++) {
      while (bits(1)) length += bits(1) ? -1 : 1;
      if (length < 1 || length > 20) throw new Error("BZip2");
      sizes.push(length);
    }
    // Código canônico: para cada tamanho, o primeiro código e os símbolos em ordem.
    const byLength: { first: number; items: number[] }[] = [];
    let code = 0;
    for (let size = 1; size <= 20; size++) {
      const items = sizes.flatMap((value, item) =>
        value === size ? [item] : []
      );
      byLength[size] = { first: code, items };
      code = (code + items.length) << 1;
    }
    return byLength;
  });

  const block = new Uint32Array(BLOCK);
  const totals = new Uint32Array(257);
  let length = 0;
  let group = -1;
  let left = 0;
  const next = () => {
    if (!left) {
      group++;
      left = 50;
    }
    left--;
    const table = tables[selectors[group]];
    if (!table) throw new Error("BZip2");
    let code = 0;
    for (let size = 1; size <= 20; size++) {
      code = (code << 1) | bits(1);
      const { first, items } = table[size];
      if (code - first < items.length && code >= first)
        return items[code - first];
    }
    throw new Error("BZip2");
  };
  const recent = [...symbols];
  const put = (value: number, times: number) => {
    if (length + times > BLOCK) throw new Error("BZip2");
    block.fill(value, length, length + times);
    totals[value + 1] += times;
    length += times;
  };
  let run = 0;
  let weight = 1;
  for (;;) {
    const symbol = next();
    if (symbol < 2) {
      run += weight << symbol;
      weight <<= 1;
      if (run > BLOCK) throw new Error("BZip2");
      continue;
    }
    if (run) put(recent[0], run);
    run = 0;
    weight = 1;
    if (symbol === alphabet - 1) break;
    recent.unshift(...recent.splice(symbol - 1, 1));
    put(recent[0], 1);
  }
  if (origin >= length) throw new Error("BZip2");

  for (let i = 0; i < 256; i++) totals[i + 1] += totals[i];
  for (let i = 0; i < length; i++) block[totals[block[i] & 0xff]++] |= i << 8;
  const output: number[] = [];
  let pointer = block[origin] >>> 8;
  let repeated = 0;
  let last = -1;
  for (let i = 0; i < length; i++) {
    const value = block[pointer] & 0xff;
    pointer = block[pointer] >>> 8;
    if (repeated === 4) {
      for (let times = 0; times < value; times++) output.push(last);
      repeated = 0;
      last = -1;
      continue;
    }
    repeated = value === last ? repeated + 1 : 1;
    last = value;
    output.push(value);
  }
  return Buffer.from(output);
}
