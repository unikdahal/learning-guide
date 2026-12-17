import test from 'node:test';
import assert from 'node:assert/strict';
import { simulateParquetPruning } from '../../src/components/visuals/representation/parquet-pruning-model.mjs';

test('worked range 23..27 reads P1, Q1, Q2 (160 of 360 bytes)', () => {
  const r = simulateParquetPruning({ mode: 'range', lo: 23, hi: 27, usePageIndex: true, useBloom: true });
  assert.deepEqual(r.pPages.filter((p) => p.keep).map((p) => p.id), ['P1']);
  assert.deepEqual(r.qPages.filter((q) => q.keep).map((q) => q.id), ['Q1', 'Q2']);
  assert.equal(r.readBytes, 160);
  assert.equal(r.savedBytes, 200);
  assert.deepEqual(r.exactRows.map((x) => x.payload), ['R5', 'R6']);
});

test('bloom filter skips absent equality target 24, but false positive 25 must still decode', () => {
  const absent = simulateParquetPruning({ mode: 'equality', eqTarget: 24, usePageIndex: true, useBloom: true });
  assert.equal(absent.bloomRejected, true);
  assert.equal(absent.readBytes, 0);
  assert.equal(absent.exactRows.length, 0);

  const fp = simulateParquetPruning({ mode: 'equality', eqTarget: 25, usePageIndex: true, useBloom: true });
  assert.equal(fp.bloomRejected, false);
  assert.equal(fp.readBytes, 160);
  assert.equal(fp.exactRows.length, 0);
});
