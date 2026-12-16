import { test } from 'node:test';
import assert from 'node:assert/strict';
import { projectionScan } from '../../src/components/visuals/projection-model.ts';

test('projection preserves the nullable duplicate-bearing output', () => {
  const narrow = projectionScan('filtered', true, 3);
  const wide = projectionScan('filtered', false, 3);
  assert.deepEqual(narrow.output, [[90], [null], [90]]);
  assert.deepEqual(wide.output, narrow.output);
  assert.equal(narrow.bytes, 24);
  assert.equal(wide.bytes, 120);
  assert.deepEqual(narrow.chunks[0].map(c => [c.start,c.end,c.read]),
    [[4,12,false],[12,20,true],[20,24,true],[24,64,false]]);
  assert.deepEqual(narrow.chunks[1].map(c => [c.start,c.end]), [[64,72],[72,80],[80,84],[84,124]]);
});

test('steps expose only processed groups', () => {
  assert.deepEqual(projectionScan('filtered', true, 0).output, []);
  assert.equal(projectionScan('filtered', true, 0).bytes, 0);
  assert.deepEqual(projectionScan('filtered', true, 1).output, [[90]]);
  assert.equal(projectionScan('filtered', true, 1).bytes, 12);
  assert.deepEqual(projectionScan('filtered', true, 2).output, [[90],[null],[90]]);
});

test('output order and repeated fields are independent of read set', () => {
  const result = projectionScan('reordered', true, 3);
  assert.deepEqual(result.output, [[90,11,90],[90,12,90],[null,13,null],[90,14,90]]);
  assert.equal(result.bytes, 32);
  assert.deepEqual(projectionScan('reordered', false, 3).output, result.output);
});

test('empty projection retains cardinality; count emits only at finish', () => {
  assert.equal(projectionScan('count', true, 1).count, 2);
  assert.deepEqual(projectionScan('count', true, 2).output, []);
  assert.deepEqual(projectionScan('count', true, 3).output, [[4]]);
  assert.equal(projectionScan('count', true, 3).bytes, 0);
  assert.equal(projectionScan('count', false, 3).bytes, 120);
  assert.deepEqual(projectionScan('count', false, 3).output, [[4]]);
});
