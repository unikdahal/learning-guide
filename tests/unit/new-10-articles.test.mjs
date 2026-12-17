import test from 'node:test';
import assert from 'node:assert/strict';
import { encodeFixture } from '../../src/components/visuals/representation/dremel-levels-model.mjs';
import { transferModel } from '../../src/components/visuals/representation/arrow-flight-model.mjs';
import { zeroCopyTrace } from '../../src/components/visuals/representation/zero-copy-model.mjs';
import { parseExprToSExpr } from '../../src/components/visuals/frontend/sql-parser-model.mjs';
import { coerceTypes } from '../../src/components/visuals/frontend/type-coercion-model.mjs';
import { transformSchema } from '../../src/components/visuals/frontend/logical-plan-schema-model.mjs';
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

test('SQL parser respects multiplication and AND precedence', () => {
  assert.equal(parseExprToSExpr('a + b * c').sExpr, '(+ a (* b c))');
  assert.equal(parseExprToSExpr('x = 1 OR y = 2 AND z = 3').sExpr, '(OR (= x 1) (AND (= y 2) (= z 3)))');
});

test('type coercion flags INT64 + FLOAT64 precision loss', () => {
  const r = coerceTypes('INT64', '=', 'FLOAT64');
  assert.ok(r.hazard && r.hazard.includes('53 bits'));
});

test('LEFT JOIN flips right columns to nullable and Aggregate replaces input schema', () => {
  const s = transformSchema({ leftJoin: true, aggregate: true, project: false });
  assert.equal(s.steps[1].cols.find((c) => c.name === 'c.tier').nullable, true);
  assert.deepEqual(s.finalCols.map((c) => c.name), ['o.region', 'sum_amount', 'cnt_rows']);
});

test('NOT IN with NULL in inner returns zero rows while EXISTS ignores inner NULL', () => {
  const notInNull = evaluateSubquery({ kind: 'not_in', innerHasNull: true, innerEmpty: false });
  assert.equal(notInNull.rows.filter((r) => r.kept).length, 0);

  const notInClean = evaluateSubquery({ kind: 'not_in', innerHasNull: false, innerEmpty: false });
  assert.deepEqual(notInClean.rows.filter((r) => r.kept).map((r) => r.id), ['c2']);

  const existsNull = evaluateSubquery({ kind: 'exists', innerHasNull: true, innerEmpty: false });
  assert.deepEqual(existsNull.rows.filter((r) => r.kept).map((r) => r.id), ['c1']);
});
