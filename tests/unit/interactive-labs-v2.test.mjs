import test from 'node:test';
import assert from 'node:assert/strict';
import { partialShuffleModel } from '../../src/components/visuals/aggregation/partial-shuffle-model.mjs';

test('partial aggregation wins at low cardinality and recommends bypass near unique keys', () => {
  const low = partialShuffleModel({ inputRows: 10_000_000, distinctGroups: 100, workers: 8 });
  assert.equal(low.shouldBypass, false);
  assert.ok(low.reductionFactor > 100);
  const high = partialShuffleModel({ inputRows: 10_000_000, distinctGroups: 10_000_000, workers: 8 });
  assert.equal(high.shouldBypass, true);
});
