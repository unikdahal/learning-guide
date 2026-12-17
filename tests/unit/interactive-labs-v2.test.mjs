import test from 'node:test';
import assert from 'node:assert/strict';
import { cyclesPerRow } from '../../src/components/visuals/scans/branchless-curve-model.mjs';
import { filterFootprint } from '../../src/components/visuals/representation/filter-memory-model.mjs';
import { partialShuffleModel } from '../../src/components/visuals/aggregation/partial-shuffle-model.mjs';
import { joinCostModel } from '../../src/components/visuals/joins/index-vs-hash-model.mjs';
import { evaluateLanes } from '../../src/components/visuals/expression/null-bitmap-model.mjs';
import { sweepAt } from '../../src/components/visuals/joins/range-sweep-model.mjs';

test('branchless wins at 50% selectivity, branching wins at 2% and 98%', () => {
  assert.equal(cyclesPerRow({ selectivity: 0.5, mispredictPenalty: 16 }).winner, 'branchless');
  assert.equal(cyclesPerRow({ selectivity: 0.02, mispredictPenalty: 16 }).winner, 'branching');
  assert.equal(cyclesPerRow({ selectivity: 0.98, mispredictPenalty: 16 }).winner, 'branching');
});

test('selection vector beats 1-bit bitmap below 3.125% selectivity', () => {
  assert.equal(filterFootprint({ batchRows: 8192, selectivityPct: 1 }).winner, 'selection-vector');
  assert.equal(filterFootprint({ batchRows: 8192, selectivityPct: 10 }).winner, 'bitmap');
});

test('partial aggregation wins at low cardinality and recommends bypass near unique keys', () => {
  const low = partialShuffleModel({ inputRows: 10_000_000, distinctGroups: 100, workers: 8 });
  assert.equal(low.shouldBypass, false);
  assert.ok(low.reductionFactor > 100);
  const high = partialShuffleModel({ inputRows: 10_000_000, distinctGroups: 10_000_000, workers: 8 });
  assert.equal(high.shouldBypass, true);
});

test('index join beats hash join for tiny outer input and loses at high outer cardinality', () => {
  assert.equal(joinCostModel({ outerRows: 100, innerRows: 1_000_000, randomPenalty: 25 }).winner, 'index');
  assert.equal(joinCostModel({ outerRows: 200_000, innerRows: 1_000_000, randomPenalty: 25 }).winner, 'hash');
});

test('SQL 3VL AND produces valid FALSE even when right operand is NULL', () => {
  const r = evaluateLanes({
    leftVals: [0, 1, 0, 1, 0, 1, 0, 1],
    leftValid: [true, true, false, false, true, true, true, true],
    rightVals: [1, 1, 1, 0, 0, 1, 1, 0],
    rightValid: [false, false, true, true, true, true, false, true],
    op: 'and3vl',
  });
  // Lane 0 is FALSE AND NULL => valid FALSE (bit 0 = 1) even though bitwise AND has bit 0 = 0
  assert.equal(r.outValid[0], true);
  assert.equal(r.outVals[0], 0);
  assert.equal(r.matchesBitwiseAnd, false);
});

test('range sweep distinguishes half-open [1,5) from closed [1,5] at t=5', () => {
  const halfOpen = sweepAt({ t: 5, inclusive: false });
  assert.deepEqual(halfOpen.matches.map((m) => m.id), ['B', 'C', 'D']);
  const closed = sweepAt({ t: 5, inclusive: true });
  assert.deepEqual(closed.matches.map((m) => m.id), ['A', 'B', 'C', 'D']);
});
