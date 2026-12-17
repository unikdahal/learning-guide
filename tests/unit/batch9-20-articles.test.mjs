import test from 'node:test';
import assert from 'node:assert/strict';

import {
  remoteShuffleSim,
  exchangeModeSim,
  backpressureSim,
  broadcastExchangeSim,
  wireSerdeSim,
  shuffleCompressionSim,
  shuffleCostModelSim,
  exchangeStrategySim,
  mppExchangeSim,
  arrowFlightLabSim,
} from '../../src/components/visuals/shuffle/m15-shuffle-ext-models.mjs';

import {
  broadcastHashJoinSim,
  shuffleHashJoinSim,
  shuffleSortMergeJoinSim,
  bucketedJoinSim,
  storagePartitionedJoinSim,
  skewMetricsSim,
  saltingSkewSim,
  distAggregationSim,
  distDistinctSim,
  distSortSim,
} from '../../src/components/visuals/distributed/m16-dist-ops-models.mjs';

test('M15 extended shuffle and exchange models behave deterministically', () => {
  const r1 = remoteShuffleSim({ mode: 'celeborn', spotPreemptionPct: 20 });
  const r1Local = remoteShuffleSim({ mode: 'local-disk', spotPreemptionPct: 20 });
  assert.equal(r1.localDiskPerExecGB, 0);
  assert.ok(r1Local.recomputePct > r1.recomputePct);

  const r2Pipe = exchangeModeSim({ mode: 'pipelined', stages: 4 });
  const r2Mat = exchangeModeSim({ mode: 'materialized', stages: 4 });
  assert.ok(r2Pipe.firstRowMs < r2Mat.firstRowMs);

  const r3On = backpressureSim({ producerMBs: 800, consumerMBs: 200, bufferCapMB: 64, creditFlowControl: true });
  const r3Off = backpressureSim({ producerMBs: 800, consumerMBs: 200, bufferCapMB: 64, creditFlowControl: false });
  assert.equal(r3On.peakMemMB, 64);
  assert.ok(r3Off.peakMemMB > r3On.peakMemMB);

  const r4Torrent = broadcastExchangeSim({ tableMB: 40, executors: 64, topology: 'torrent' });
  const r4Star = broadcastExchangeSim({ tableMB: 40, executors: 64, topology: 'driver-star' });
  assert.ok(r4Torrent.driverBottleneckMB < r4Star.driverBottleneckMB);

  const r5Arrow = wireSerdeSim({ format: 'arrow-ipc', dataGB: 10 });
  const r5Java = wireSerdeSim({ format: 'java-row', dataGB: 10 });
  assert.ok(r5Arrow.cpuSec < r5Java.cpuSec);

  const r6Lz4 = shuffleCompressionSim({ codec: 'lz4', rawGB: 100, linkGbps: 10 });
  const r6None = shuffleCompressionSim({ codec: 'none', rawGB: 100, linkGbps: 10 });
  assert.ok(r6Lz4.wireGB < r6None.wireGB);

  const r7 = shuffleCostModelSim({ dataGB: 200, mappers: 500, reducers: 400, nicGbps: 25 });
  assert.equal(r7.blocks, 200000);

  const r8Bkt = exchangeStrategySim({ leftGB: 500, rightGB: 50, alreadyBucketed: true });
  assert.equal(r8Bkt.shuffleGB, 0);

  const r9 = mppExchangeSim({ workers: 16, skewed: false });
  assert.equal(r9.activeStreams, 256);

  const r10 = arrowFlightLabSim({ rowsM: 10, batchRows: 8192, partitions: 2 });
  assert.ok(r10.throughputMBs > 0);
});

test('M16 distributed joins, aggregation, distinct, and sort models behave deterministically', () => {
  const d1Fit = broadcastHashJoinSim({ buildMB: 20, probeGB: 200, thresholdMB: 64 });
  const d1Big = broadcastHashJoinSim({ buildMB: 120, probeGB: 200, thresholdMB: 64 });
  assert.equal(d1Fit.probeShuffled, false);
  assert.equal(d1Big.probeShuffled, true);

  const d2 = shuffleHashJoinSim({ buildGB: 8, probeGB: 120, partitions: 64, memPerTaskMB: 512 });
  assert.equal(d2.fitsInMem, true);

  const d3 = shuffleSortMergeJoinSim({ leftGB: 150, rightGB: 120, partitions: 200 });
  assert.equal(d3.spillFriendly, true);

  const d4Match = bucketedJoinSim({ leftBuckets: 64, rightBuckets: 32, dataGB: 300 });
  const d4Bad = bucketedJoinSim({ leftBuckets: 64, rightBuckets: 48, dataGB: 300 });
  assert.equal(d4Match.shuffleGB, 0);
  assert.equal(d4Bad.shuffleGB, 300);

  const d5 = storagePartitionedJoinSim({ leftPartitions: 32, rightPartitions: 28, spjEnabled: true, dataGB: 250 });
  assert.equal(d5.shuffleGB, 0);

  const d6 = skewMetricsSim({ medianTaskSec: 8, maxTaskSec: 240 });
  assert.equal(d6.skewRatio, 30);

  const d7 = saltingSkewSim({ hotKeyMB: 2048, dimMatchMB: 12, saltFactor: 16 });
  assert.equal(d7.maxSplitMB, 128);
  assert.equal(d7.replicatedDimMB, 192);

  const d8Two = distAggregationSim({ rawRowsM: 500, distinctGroups: 5000, twoPhase: true, mappers: 100 });
  const d8One = distAggregationSim({ rawRowsM: 500, distinctGroups: 5000, twoPhase: false, mappers: 100 });
  assert.ok(d8Two.shuffledRowsM < d8One.shuffledRowsM);

  const d9Hll = distDistinctSim({ distinctCols: 4, rawRowsM: 100, method: 'hll' });
  const d9Exact = distDistinctSim({ distinctCols: 4, rawRowsM: 100, method: 'exact-expand' });
  assert.ok(d9Hll.shuffledRowsM < d9Exact.shuffledRowsM);

  const d10 = distSortSim({ dataGB: 200, partitions: 100, sampleRatePct: 1 });
  assert.equal(d10.boundaries, 99);
});
