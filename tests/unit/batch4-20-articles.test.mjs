import test from 'node:test';
import assert from 'node:assert/strict';

import {
  hashFunctionBench,
  vectorizedProbePipeline,
  hashOuterSemiAnti,
  nullAwareAntiJoin,
  skewAndDuplicateJoin,
  graceHashJoinPlan,
  hybridHashJoinPlan,
  radixPartitionPlan,
  spillHashJoinSim,
  joinOrderCost,
  asOfJoinMatch,
  wcojTriangleCompare,
} from '../../src/components/visuals/joins/m08-join-models-ext.mjs';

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

test('M08 ext models: hash funcs, vec probe, outer/semi/anti, null-aware, skew, grace/hybrid/radix/spill, order, as-of, WCOJ', () => {
  const wy = hashFunctionBench({ algo: 'wyhash', keyBytes: 16, rows: 1_000_000 });
  const sip = hashFunctionBench({ algo: 'siphash', keyBytes: 16, rows: 1_000_000 });
  assert.ok(wy.timeMs < sip.timeMs);

  const vp = vectorizedProbePipeline({ batchSize: 2048, matchRate: 0.1, prefetchDist: 8 });
  assert.ok(vp.speedup > 2);

  const semi = hashOuterSemiAnti({ joinType: 'LEFT_SEMI' });
  assert.equal(semi.count, 2);
  assert.equal(semi.earlyStops, 1);
  const full = hashOuterSemiAnti({ joinType: 'FULL_OUTER' });
  assert.equal(full.needsMatchBitset, true);
  assert.equal(full.count, 5);

  const na = nullAwareAntiJoin({ probeKeys: [1, 2, null], buildKeys: [2, null], mode: 'NOT_IN' });
  assert.equal(na.shortCircuited, true);
  assert.equal(na.output.length, 0);
  const ne = nullAwareAntiJoin({ probeKeys: [1, 2, null], buildKeys: [2, null], mode: 'NOT_EXISTS' });
  assert.deepEqual(ne.output, [1, null]);

  const sk = skewAndDuplicateJoin({ buildRows: 100_000, hotKeyShare: 0.25, probeRows: 100_000, batchCap: 2048 });
  assert.equal(sk.needsResumeState, true);
  assert.ok(sk.amplification > 100);

  const gr = graceHashJoinPlan({ buildMB: 4096, probeMB: 16384, memBudgetMB: 512 });
  assert.equal(gr.fitsPerPart, true);

  const hy = hybridHashJoinPlan({ buildMB: 1024, probeMB: 4096, memBudgetMB: 512 });
  assert.ok(hy.savedDiskMB > 0);
  assert.ok(hy.residentFraction > 0 && hy.residentFraction < 1);

  const rx = radixPartitionPlan({ rows: 16_000_000, radixBits: 10, l2CacheKB: 512, tlbEntries: 64 });
  assert.equal(rx.tlbThrash, true);
  assert.equal(rx.passes, 2);

  const sp = spillHashJoinSim({ buildMB: 2048, memBudgetMB: 512, partitions: 16, skewFactor: 5.0 });
  assert.equal(sp.needsRecursiveSpill, true);

  const jo = joinOrderCost({ aRows: 1_000_000, bRows: 100_000, cRows: 1_000, selAB: 0.05, selBC: 0.01 });
  assert.equal(jo.winner, '(C ⋈ B) ⋈ A');

  const asof = asOfJoinMatch({ direction: 'backward', tolerance: 5 });
  assert.equal(asof.matches[0].quote, 'Q1@8 ($100)');
  assert.equal(asof.matches[2].quote, 'Q3@21 ($105)');

  const wcoj = wcojTriangleCompare({ n: 1000 });
  assert.ok(wcoj.agmBound < wcoj.binaryIntermediate);
});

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
