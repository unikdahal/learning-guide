// Small p=4 educational HLL. Every supplied 8-bit prefix is followed
// by a one bit and zeros, making the displayed suffix sufficient for rank.
/** @typedef {['A'|'B', string, number] | ['A'|'B', null, null]} InputRow */
/** @typedef {{worker:'A'|'B', key:string|null, byte:number|null, index:number|null, rank:number|null, before:number|null, after:number|null, duplicate:boolean}} Update */
/** @type {{worked: InputRow[], collision: InputRow[], spread: InputRow[], empty: InputRow[]}} */
export const scenarios = {
  worked: [
    ['A','a',0x18], ['A','b',0x22], ['A','c',0x14], ['A','a',0x18],
    ['B','d',0x91], ['B','b',0x22], ['B',null,null], ['B','e',0xf8],
  ],
  collision: [
    ['A','a',0x18], ['A','b',0x14], ['A','c',0x14],
    ['B','d',0x12], ['B','e',0x10], ['B','a',0x18],
  ],
  spread: Array.from({ length: 16 }, (_, i) => [i % 2 === 0 ? 'A' : 'B', 'u' + i, i * 16 + 8]),
  empty: [['A',null,null], ['B',null,null]],
};

/** @param {number} byte */
export function rank(byte) {
  const suffix = byte & 15;
  return suffix === 0 ? 5 : Math.clz32(suffix) - 27;
}

/** Original small-range correction, fixed at 16 registers.
 * @param {number[]} registers
 */
export function estimate(registers) {
  const m = 16;
  const zeros = registers.filter(r => r === 0).length;
  const denominator = registers.reduce((sum, r) => sum + 2 ** (-r), 0);
  const raw = 0.673 * m * m / denominator;
  const linear = zeros > 0 && raw <= 2.5 * m;
  return { zeros, raw, value: linear ? m * Math.log(m / zeros) : raw,
    method: linear ? 'Linear counting' : 'Raw HLL' };
}

/** Replaying a prefix makes stepping backward and resetting deterministic.
 * @param {InputRow[]} rows
 * @param {number} step
 */
export function snapshot(rows, step) {
  const a = Array(16).fill(0);
  const b = Array(16).fill(0);
  const seen = new Set();
  /** @type {Update|null} */
  let event = null;
  for (const [worker, key, byte] of rows.slice(0, step)) {
    if (key === null || byte === null) {
      event = { worker, key, byte, index: null, rank: null, before: null, after: null, duplicate: false };
      continue;
    }
    const registers = worker === 'A' ? a : b;
    const index = byte >>> 4;
    const r = rank(byte);
    const before = registers[index];
    registers[index] = Math.max(before, r);
    event = { worker, key, byte, index, rank: r, before, after: registers[index], duplicate: seen.has(key) };
    seen.add(key);
  }
  const merged = a.map((r, i) => Math.max(r, b[i]));
  return { a, b, merged, exact: seen.size, event, estimate: estimate(merged) };
}
