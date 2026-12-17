import test from 'node:test';
import assert from 'node:assert/strict';
import { simulateLimit } from '../../src/components/visuals/scans/limit-pushdown-model.mjs';

test('serial LIMIT 3 inspects 6 rows and emits IDs 3, 5, 6', () => {
  const r = simulateLimit({ mode: 'serial', limit: 3, offset: 0 });
  assert.equal(r.inspectedCount, 6);
  assert.deepEqual(r.emitted.map((x) => x.id), [3, 5, 6]);
  assert.equal(r.correct, true);
});

test('parallel LIMIT 3 collects 4 candidates across P0/P1 and trims to 3', () => {
  const r = simulateLimit({ mode: 'parallel', limit: 3, offset: 0 });
  assert.deepEqual(r.emitted.map((x) => x.id), [3, 5, 6]);
  assert.deepEqual(r.discarded.map((x) => x.id), [7]);
  assert.equal(r.correct, true);
});

test('Top-K ORDER BY amount DESC returns 7, 5, 6 after inspecting all 8 rows', () => {
  const r = simulateLimit({ mode: 'topk', limit: 3, offset: 0 });
  assert.equal(r.inspectedCount, 8);
  assert.deepEqual(r.emitted.map((x) => x.id), [7, 5, 6]);
});

test('unsafe pre-filter cap detects missing rows bug', () => {
  const r = simulateLimit({ mode: 'unsafe-prefilter', limit: 3, offset: 0 });
  assert.equal(r.emitted.length, 1);
  assert.equal(r.correct, false);
});
