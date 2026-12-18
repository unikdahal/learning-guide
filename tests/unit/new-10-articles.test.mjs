import test from 'node:test';
import assert from 'node:assert/strict';
import { encodeFixture } from '../../src/components/visuals/representation/dremel-levels-model.mjs';
import { transferModel } from '../../src/components/visuals/representation/arrow-flight-model.mjs';
import { zeroCopyTrace } from '../../src/components/visuals/representation/zero-copy-model.mjs';
import { evaluateSubquery } from '../../src/components/visuals/frontend/subquery-rep-model.mjs';

test('Dremel encoder produces exact (R,D) triples for [7,8], NULL, []', () => {
  const res = encodeFixture('links');
  assert.deepEqual(
    res.triples.map((t) => [t.r, t.d, t.val]),
    [[0, 2, 7], [1, 2, 8], [0, 0, null], [0, 1, null]],
  );
});

test('Arrow Flight outperforms row-oriented JDBC significantly', () => {
  const r = transferModel({ datasetMB: 500, endpoints: 4, linkGbps: 10 });
  assert.ok(r.flightTotalMs < r.ipcTotalMs);
  assert.ok(r.ipcTotalMs < r.jdbcTotalMs);
});

test('zero-copy holds only when uncompressed, mmap, aligned, and in-process', () => {
  assert.equal(zeroCopyTrace({ compressed: false, useMmap: true, aligned: true, crossProcess: false }).trulyZeroCopy, true);
  assert.equal(zeroCopyTrace({ compressed: true, useMmap: true, aligned: true, crossProcess: false }).trulyZeroCopy, false);
});

test('NOT IN with NULL in inner returns zero rows while EXISTS ignores inner NULL', () => {
  const notInNull = evaluateSubquery({ kind: 'not_in', innerHasNull: true, innerEmpty: false });
  assert.equal(notInNull.rows.filter((r) => r.kept).length, 0);

  const notInClean = evaluateSubquery({ kind: 'not_in', innerHasNull: false, innerEmpty: false });
  assert.deepEqual(notInClean.rows.filter((r) => r.kept).map((r) => r.id), ['c2']);

  const existsNull = evaluateSubquery({ kind: 'exists', innerHasNull: true, innerEmpty: false });
  assert.deepEqual(existsNull.rows.filter((r) => r.kept).map((r) => r.id), ['c1']);
});
