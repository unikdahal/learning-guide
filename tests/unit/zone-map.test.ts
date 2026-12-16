import { test } from 'node:test';
import assert from 'node:assert/strict';
import { zoneScan } from '../../src/components/visuals/zoneMap.ts';

test('sorted and striped layouts have identical result identities but different pruning', () => {
  const a = zoneScan('sorted', 6, 7, false, false);
  const b = zoneScan('striped', 6, 7, false, false);
  assert.equal(a.filter(x => x.read).length, 1);
  assert.equal(b.filter(x => x.read).length, 4);
  assert.deepEqual(a.flatMap(x => x.matches.map(r => r.id)), [6, 7]);
  assert.deepEqual(b.flatMap(x => x.matches.map(r => r.id)), [6, 7]);
});
test('every explorer scenario agrees with unpruned filtering', () => {
  for (const layout of ['sorted', 'striped'] as const)
    for (const nullable of [false, true])
      for (const missing of [false, true])
        for (let lo = 0; lo <= 17; lo++)
          for (let width = 0; width <= 4; width++) {
            const hi = lo + width;
            const blocks = zoneScan(layout, lo, hi, nullable, missing);
            const expected = blocks.flatMap(b => b.rows).filter(r => r.value !== null && r.value >= lo && r.value <= hi);
            assert.deepEqual(blocks.flatMap(b => b.matches), expected);
            assert.equal(new Set(blocks.flatMap(b => b.rows.map(r => r.id))).size, 16);
          }
});
test('NULLs, duplicates, missing bounds and invalid ranges', () => {
  const blocks = zoneScan('sorted', 7, 7, true, true);
  assert.equal(blocks[0].read, true);
  assert.equal(blocks[3].read, false);
  assert.deepEqual(blocks.flatMap(b => b.matches.map(r => r.id)), [7, 8]);
  assert.throws(() => zoneScan('sorted', 8, 7, false, false));
});
