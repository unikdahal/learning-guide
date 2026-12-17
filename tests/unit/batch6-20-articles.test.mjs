import test from 'node:test';
import assert from 'node:assert/strict';

import {
  accountingVsEnforcement,
  memoryAdaptiveOperator,
  spillIoThroughput,
  spillPolicySim,
  allocatorFragmentation,
  bufferPoolEviction,
  jvmOffHeapBoundary,
  oomFailureDiagnoser,
  concurrentMemorySharing,
  spillingHashJoinLab,
} from '../../src/components/visuals/memory/m11-memory-models-ext.mjs';

import {
  optimizerPlanGap,
  ruleRewritePass,
  predicatePushdownJoin,
  projectionPruningImpact,
  expressionSimplifier,
  outerJoinSimplifier,
  joinEliminationCheck,
  subqueryUnnestingSim,
  cteStrategySim,
  transitiveFilterSim,
} from '../../src/components/visuals/optimizer/m12-logical-opt-models.mjs';

test('Module 11 extended models (10 articles)', () => {
  const acct = accountingVsEnforcement({ trackedMB: 400, heapOverheadPct: 20, untrackedBufferMB: 96, limitMB: 512 });
  assert.equal(acct.actualRssMB, 576);
  assert.equal(acct.oomKilled, true);

  const adapt = memoryAdaptiveOperator({ inputMB: 800, budgetMB: 256, strategy: 'adaptive' });
  assert.equal(adapt.succeeded, true);
  assert.ok(adapt.spilledMB > 0);
  const fixed = memoryAdaptiveOperator({ inputMB: 800, budgetMB: 256, strategy: 'fixed-in-memory' });
  assert.equal(fixed.succeeded, false);

  const ioLz4 = spillIoThroughput({ spillGB: 8, codec: 'lz4', diskMBps: 1500, cpuCores: 4 });
  const ioRaw = spillIoThroughput({ spillGB: 8, codec: 'none', diskMBps: 1500, cpuCores: 4 });
  assert.ok(ioLz4.onDiskMB < ioRaw.onDiskMB);
  assert.ok(ioLz4.totalSec < ioRaw.totalSec);

  const pol = spillPolicySim({ poolMB: 512, opAMB: 340, opBMB: 260, policy: 'fair-share' });
  assert.equal(pol.spillAMB, 84);
  assert.equal(pol.spillBMB, 4);

  const jem = allocatorFragmentation({ liveMB: 512, allocPattern: 'mixed-strings', allocator: 'jemalloc' });
  const glibc = allocatorFragmentation({ liveMB: 512, allocPattern: 'mixed-strings', allocator: 'glibc' });
  assert.ok(jem.rssMB < glibc.rssMB);

  const bufLru = bufferPoolEviction({ frames: 64, workload: 'hot-index-plus-scan', policy: 'lru' });
  const bufLruk = bufferPoolEviction({ frames: 64, workload: 'hot-index-plus-scan', policy: 'lru-k' });
  assert.equal(bufLru.polluted, true);
  assert.ok(bufLruk.hitRatePct > bufLru.hitRatePct);

  const jvm = jvmOffHeapBoundary({ containerGB: 16, heapRatio: 0.5, nativeEngine: 'spark-comet' });
  assert.equal(jvm.heapGB, 7.2);
  assert.equal(jvm.offHeapGB, 7.2);

  const oom = oomFailureDiagnoser({ cause: 'key-skew', budgetGB: 4, skewFactor: 8 });
  assert.equal(oom.overBudget, true);

  const conc = concurrentMemorySharing({ clusterGB: 64, activeQueries: 8, heavyQueryGB: 24, policy: 'admission-plus-fair' });
  assert.equal(conc.thrashing, false);
  assert.ok(conc.queued > 0);

  const hj = spillingHashJoinLab({ buildRowsK: 400, probeRowsK: 1200, memLimitMB: 16, partitions: 8 });
  assert.equal(hj.fitsWhole, false);
  assert.equal(hj.partFitsOnReplay, true);
  assert.ok(hj.spilledPartitions > 0);
});

test('Module 12 logical optimization models (10 articles)', () => {
  const opt = optimizerPlanGap({ tableAMRows: 10, tableBMRows: 5, selectivityPct: 2, planChoice: 'optimized' });
  assert.ok(opt.speedup > 20);

  const rw = ruleRewritePass({ order: 'bottom-up', enableConstFold: true, enablePredPush: true, enableProjPrune: true });
  assert.equal(rw.remainingOps, 4);

  const pdBad = predicatePushdownJoin({ joinType: 'LEFT', predicateSide: 'right', predicateLocation: 'WHERE' });
  assert.equal(pdBad.canPush, false);
  const pdOk = predicatePushdownJoin({ joinType: 'LEFT', predicateSide: 'left', predicateLocation: 'WHERE' });
  assert.equal(pdOk.canPush, true);

  const pp = projectionPruningImpact({ totalCols: 40, usedCols: 4, rowsM: 10, avgColBytes: 16 });
  assert.equal(pp.savedPct, 90);

  const es = expressionSimplifier({ exprCase: 'null-and-trap' });
  assert.equal(es.safe, false);

  const oj1 = outerJoinSimplifier({ joinType: 'LEFT', wherePred: 'r.amount > 100' });
  assert.equal(oj1.resultJoin, 'INNER');
  const oj2 = outerJoinSimplifier({ joinType: 'LEFT', wherePred: 'r.id IS NULL' });
  assert.equal(oj2.resultJoin, 'LEFT');

  const je1 = joinEliminationCheck({ joinType: 'LEFT', rightUnique: true, rightColsReferenced: false, fkNotNull: false });
  assert.equal(je1.eliminated, true);
  const je2 = joinEliminationCheck({ joinType: 'INNER', rightUnique: true, rightColsReferenced: false, fkNotNull: false });
  assert.equal(je2.eliminated, false);

  const sq = subqueryUnnestingSim({ subqKind: 'EXISTS', outerRowsK: 100, innerRowsK: 50 });
  assert.ok(sq.speedup > 1000);

  const cte = cteStrategySim({ refCount: 3, cteCostUnits: 100, pushdownGainPct: 70, strategy: 'auto' });
  assert.equal(cte.chosen, 'inline');

  const tf = transitiveFilterSim({ tablesCount: 3, rowsPerTableM: 5, selectivityPct: 5, enabled: true });
  assert.equal(tf.inferredPredicates, 2);
  assert.ok(tf.savedPct > 90);
});
