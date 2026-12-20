import test from 'node:test';
import assert from 'node:assert/strict';
import { cyclesPerRow } from '../../src/components/visuals/scans/branchless-curve-model.mjs';
import { filterFootprint } from '../../src/components/visuals/representation/filter-memory-model.mjs';
import { partialShuffleModel } from '../../src/components/visuals/aggregation/partial-shuffle-model.mjs';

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
