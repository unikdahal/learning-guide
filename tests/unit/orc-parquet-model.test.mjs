import test from 'node:test';
import assert from 'node:assert/strict';
import { simulateComparison } from '../../src/components/visuals/representation/orc-parquet-model.mjs';

test('article fixture [5,6] matches worked table candidate counts', () => {
  const r = simulateComparison({ lo: 5, hi: 6, orcStride: 2, parquetLayout: 'article', bloomEnabled: false });
  assert.equal(r.orcCandidates.length, 2);
  assert.equal(r.parquetCandidates.length, 3);
  assert.deepEqual(r.exactMatches.map((x) => x.amount), [50, 60]);
});

test('bloom filter rejects absent equality value inside min/max range', () => {
  // Using stride 4 with uniform layout where id=5 is present and id=9 is absent
  const absent = simulateComparison({ lo: 9, hi: 9, orcStride: 2, parquetLayout: 'article', bloomEnabled: true });
  assert.equal(absent.orcCandidates.length, 0);
  assert.equal(absent.parquetCandidates.length, 0);
  assert.equal(absent.exactMatches.length, 0);
});

test('both formats always preserve exact query matches across all valid ranges', () => {
  for (let lo = 1; lo <= 8; lo++) {
    for (let hi = lo; hi <= 8; hi++) {
      for (const layout of ['article', 'uniform', 'coarse']) {
        const r = simulateComparison({ lo, hi, orcStride: 2, parquetLayout: layout, bloomEnabled: true });
        const orcExact = r.orcCandidates.filter((x) => x.id >= lo && x.id <= hi);
        const pqExact = r.parquetCandidates.filter((x) => x.id >= lo && x.id <= hi);
        assert.deepEqual(orcExact, r.exactMatches);
        assert.deepEqual(pqExact, r.exactMatches);
      }
    }
  }
});
