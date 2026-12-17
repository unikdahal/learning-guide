import test from 'node:test';
import assert from 'node:assert/strict';

import {
  runtimeAdaptCaseSim,
  sparkAqeStageSim,
  coalescePartitionsSim,
  skewJoinSplitSim,
  runtimeJoinSwitchSim,
  runtimeFilterImpactSim,
  runtimeFilterTypeSim,
  storagePushdownRfSim,
  dynamicPartitionPruningSim,
  adaptiveAggregationSim,
  midQueryReoptSim,
  evalAdaptiveHonestSim,
} from '../../src/components/visuals/adaptive/m14-adaptive-models.mjs';

import {
  distributeQuerySim,
  storageArchCompareSim,
  partitioningSchemeSim,
  stagesExchangeSim,
  shuffleCoreSim,
  hashVsSortShuffleSim,
  shuffleFileLayoutSim,
  pushBasedShuffleSim,
} from '../../src/components/visuals/shuffle/m15-shuffle-models.mjs';

test('M14 adaptive models produce monotonic and bounded metrics', () => {
  const r1 = runtimeAdaptCaseSim({ estMB: 10, actualMB: 1000, adaptEnabled: true });
  assert.ok(r1.errX >= 100);

  const r2 = sparkAqeStageSim({ stageOutMB: 18, broadcastThresholdMB: 32, skewRatio: 8 });
  assert.ok(r2.actionsCount >= 1);

  const r3 = coalescePartitionsSim({ initialParts: 200, avgPartMB: 2, targetMB: 64 });
  assert.ok(r3.finalParts < r3.initialParts);
  assert.ok(r3.savedTasks > 0);

  const r4 = skewJoinSplitSim({ medianMB: 32, maxMB: 1024, splitTargetMB: 64 });
  assert.ok(r4.splits >= 2);
  assert.ok(r4.maxTaskMB < 1024);

  const r5a = runtimeJoinSwitchSim({ actualBuildMB: 8, thresholdMB: 10, aqeEnabled: true });
  const r5b = runtimeJoinSwitchSim({ actualBuildMB: 50, thresholdMB: 10, aqeEnabled: true });
  assert.equal(r5a.switched, true);
  assert.equal(r5b.switched, false);

  const r6On = runtimeFilterImpactSim({ probeRowsM: 100, selectivityPct: 5, rfEnabled: true });
  const r6Off = runtimeFilterImpactSim({ probeRowsM: 100, selectivityPct: 5, rfEnabled: false });
  assert.ok(r6On.rowsIntoJoinM < r6Off.rowsIntoJoinM);

  const r7 = runtimeFilterTypeSim({ distinctKeys: 50000, type: 'bloom' });
  assert.ok(r7.bytes > 0);

  const r8Rg = storagePushdownRfSim({ totalGB: 100, survivingPct: 10, level: 'row-group' });
  const r8Post = storagePushdownRfSim({ totalGB: 100, survivingPct: 10, level: 'post-scan' });
  assert.ok(r8Rg.ioGB < r8Post.ioGB);

  const r9 = dynamicPartitionPruningSim({ totalPartitions: 365, matchedPartitions: 14, mbPerPart: 256, dppEnabled: true });
  assert.equal(r9.scannedParts, 14);
  assert.ok(r9.savedPct > 90);

  const r10High = adaptiveAggregationSim({ inputRowsK: 1000, distinctGroupsK: 950 });
  const r10Low = adaptiveAggregationSim({ inputRowsK: 1000, distinctGroupsK: 5 });
  assert.notEqual(r10High.mode, r10Low.mode);

  const r11 = midQueryReoptSim({ checkpoint: 'stage-barrier', errorX: 50 });
  assert.equal(r11.errorX, 50);

  const r12 = evalAdaptiveHonestSim({ workload: 'skewed-join', adaptiveOn: true });
  assert.ok(r12.speedup > 1);
});

test('M15 shuffle and exchange models produce valid scaling behaviors', () => {
  const s1 = distributeQuerySim({ dataGB: 500, nodes: 16, networkOverheadPct: 20 });
  assert.ok(s1.speedup > 1);

  const s2 = storageArchCompareSim({ arch: 'disaggregated' });
  assert.equal(s2.arch, 'disaggregated');

  const s3 = partitioningSchemeSim({ scheme: 'hash', partitions: 64 });
  assert.equal(s3.partitions, 64);

  const s4 = stagesExchangeSim({ joins: 2, hasGlobalAgg: true });
  assert.ok(s4.stages >= 3);
  assert.ok(s4.exchanges >= 2);

  const s5 = shuffleCoreSim({ mappers: 100, reducers: 200, shuffleGB: 100 });
  assert.equal(s5.networkFetches, 20000);

  const s6Hash = hashVsSortShuffleSim({ mappers: 200, reducers: 200, mode: 'hash' });
  const s6Sort = hashVsSortShuffleSim({ mappers: 200, reducers: 200, mode: 'sort' });
  assert.ok(s6Hash.files > s6Sort.files);

  const s7 = shuffleFileLayoutSim({ mappers: 200, reducers: 200, avgBlockKB: 32 });
  assert.equal(s7.indexBytesPerMapper, (200 + 1) * 8);

  const s8Push = pushBasedShuffleSim({ mappers: 1000, reducers: 200, pushEnabled: true });
  const s8Pull = pushBasedShuffleSim({ mappers: 1000, reducers: 200, pushEnabled: false });
  assert.ok(s8Push.fetches < s8Pull.fetches);
});
