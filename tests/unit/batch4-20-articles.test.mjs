import test from 'node:test';
import assert from 'node:assert/strict';

import {
  distinctAggRewrite,
  groupingSetsExpand,
} from '../../src/components/visuals/aggregation/m09-agg-models.mjs';

test('M09 models: distinct, grouping sets', () => {
  const da = distinctAggRewrite({ rows: 2_000_000, groups: 1_000, distinctCols: 3, ndvPerGroup: 500 });
  assert.ok(da.twoLevelPeakMB < da.singleLevelMemMB);

  const gsCube = groupingSetsExpand({ mode: 'CUBE', cols: 3, inputRows: 100_000 });
  assert.equal(gsCube.numSets, 8);
  const gsRoll = groupingSetsExpand({ mode: 'ROLLUP', cols: 3, inputRows: 100_000 });
  assert.equal(gsRoll.numSets, 4);
});
