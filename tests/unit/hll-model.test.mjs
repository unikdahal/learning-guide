import test from 'node:test';
import assert from 'node:assert/strict';
import { rank, estimate, snapshot, scenarios } from '../../src/components/visuals/aggregation/hll-model.mjs';

test('all teaching hash prefixes use rank of suffix only', () => {
  for (let prefix = 0; prefix < 256; prefix++) {
    const firstOne = (prefix & 15).toString(2).padStart(4, '0').indexOf('1');
    assert.equal(rank(prefix), firstOne === -1 ? 5 : firstOne + 1);
  }
});

test('worked example preserves duplicate and null semantics and union maxima', () => {
  const state = snapshot(scenarios.worked, 8);
  assert.equal(state.exact, 5);
  assert.deepEqual(state.merged, [0,2,3,0,0,0,0,0,0,4,0,0,0,0,0,1]);
  assert.equal(state.estimate.zeros, 12);
  assert.ok(Math.abs(state.estimate.value - 4.6029131592284935) < 1e-12);
  assert.deepEqual(snapshot(scenarios.worked, 3).merged, snapshot(scenarios.worked, 4).merged);
  assert.deepEqual(snapshot(scenarios.worked, 6).merged, snapshot(scenarios.worked, 7).merged);
});

test('every prefix of each scenario merges exactly like serial insertion', () => {
  for (const rows of Object.values(scenarios)) {
    for (let step = 0; step <= rows.length; step++) {
      const split = snapshot(rows, step);
      const serial = snapshot(rows.map(([_, key, hash]) => ['A', key, hash]), step);
      assert.deepEqual(split.merged, serial.a);
      assert.equal(split.exact, serial.exact);
      assert.ok(Number.isFinite(split.estimate.value));
    }
  }
});

test('empty, same-bucket and fully occupied cases', () => {
  assert.equal(estimate(Array(16).fill(0)).value, 0);
  const collision = snapshot(scenarios.collision, scenarios.collision.length);
  assert.equal(collision.exact, 5);
  assert.equal(collision.merged[1], 5);
  assert.equal(collision.estimate.zeros, 15);
  const spread = snapshot(scenarios.spread, scenarios.spread.length);
  assert.equal(spread.estimate.zeros, 0);
  assert.equal(spread.estimate.method, 'Raw HLL');
});
