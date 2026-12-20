import test from 'node:test';
import assert from 'node:assert/strict';

import {
  decomposableVsHolistic,
  ungroupedParallelAgg,
  sortBasedAggCost,
  aggHashTableLayout,
  cardinalityAdaptiveAgg,
  spillingAggSim,
  distinctAggRewrite,
  groupingSetsExpand,
} from '../../src/components/visuals/aggregation/m09-agg-models.mjs';

test('M09 models: decomposable/holistic, ungrouped, sort agg, hash layout, adaptive, spill, distinct, grouping sets', () => {
  const avg = decomposableVsHolistic({ fn: 'AVG', partitions: 8, rowsPerPart: 100_000 });
  const med = decomposableVsHolistic({ fn: 'MEDIAN', partitions: 8, rowsPerPart: 100_000 });
  assert.ok(avg.reductionRatio > med.reductionRatio);

  const ug = ungroupedParallelAgg({ rows: 10_000_000, threads: 8, simdWidth: 4 });
  assert.ok(ug.speedup > 10);

  const sa = sortBasedAggCost({ rows: 2_000_000, groups: 200_000, preSorted: true });
  assert.equal(sa.winner, 'Sort-based aggregation');

  const ht = aggHashTableLayout({ groups: 250_000, keyWidth: 16, accumBytes: 24, loadFactor: 0.5 });
  assert.equal(ht.fitsL3, true);

  const adLow = cardinalityAdaptiveAgg({ rows: 5_000_000, distinctGroups: 64, domainSpan: 100 });
  assert.equal(adLow.perfectHashEligible, true);

  const sp = spillingAggSim({ groups: 4_000_000, bytesPerGroup: 48, memBudgetMB: 64, partitions: 16 });
  assert.equal(sp.spills, true);
  assert.equal(sp.fitsPerPart, true);

  const da = distinctAggRewrite({ rows: 2_000_000, groups: 1_000, distinctCols: 3, ndvPerGroup: 500 });
  assert.ok(da.twoLevelPeakMB < da.singleLevelMemMB);

  const gsCube = groupingSetsExpand({ mode: 'CUBE', cols: 3, inputRows: 100_000 });
  assert.equal(gsCube.numSets, 8);
  const gsRoll = groupingSetsExpand({ mode: 'ROLLUP', cols: 3, inputRows: 100_000 });
  assert.equal(gsRoll.numSets, 4);
});
