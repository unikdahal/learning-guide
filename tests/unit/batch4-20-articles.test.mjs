import test from 'node:test';
import assert from 'node:assert/strict';

import {
  groupingSetsExpand,
} from '../../src/components/visuals/aggregation/m09-agg-models.mjs';

test('M09 models: grouping sets', () => {
  const gsCube = groupingSetsExpand({ mode: 'CUBE', cols: 3, inputRows: 100_000 });
  assert.equal(gsCube.numSets, 8);
  const gsRoll = groupingSetsExpand({ mode: 'ROLLUP', cols: 3, inputRows: 100_000 });
  assert.equal(gsRoll.numSets, 4);
});
