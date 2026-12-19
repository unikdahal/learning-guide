import test from 'node:test';
import assert from 'node:assert/strict';

import {
  choosePhysicalPlan,
  tupleVsVectorOverhead,
  materializationMemory,
  vectorBatchSweep,
  produceConsumeStages,
  vectorVsCompileScore,
  classifyPipelineBreakers,
  pushVsPullCompare,
  simulateMorselVsStatic,
  exchangeOverheadModel,
  asyncStreamBehavior,
  earlyVsLateMat,
  fusionSpecializationModel,
  runTinyVectorEngine,
} from '../../src/components/visuals/execution/m05-execution-models.mjs';
import { evalExprTreePerRow } from '../../src/components/visuals/expressions/expr-tree-interp-model.mjs';

test('M05 models: physical planning, Volcano vs Vectorized vs Materialization, and cache sweep', () => {
  assert.equal(choosePhysicalPlan({ preSorted: true }).algorithm, 'SortMergeJoinExec');
  assert.equal(choosePhysicalPlan({ preSorted: false }).algorithm, 'HashJoinExec');
  const ov = tupleVsVectorOverhead({ rows: 1_000_000, operators: 5, batchSize: 2048 });
  assert.ok(ov.callReduction > 2000);
  const mem = materializationMemory({ rows: 10_000_000, cols: 4, bytesPerCol: 8, batchSize: 2048 });
  assert.ok(mem.fullColMB > 250 && mem.fitsL2);
  assert.ok(vectorBatchSweep(2048).cacheTier.includes('L2'));
  assert.ok(vectorBatchSweep(65536).cacheTier.includes('L3'));
});

test('M05 models: produce/consume, breakers, morsels, late mat, fusion, and Rust vector engine', () => {
  assert.equal(produceConsumeStages.length, 4);
  assert.ok(vectorVsCompileScore('short_query').winner.includes('Vectorization'));
  const pb = classifyPipelineBreakers(['Scan', 'Filter', 'HashAggregate', 'Sort', 'Limit']);
  assert.equal(pb.totalPipelines, 3);
  assert.ok(pushVsPullCompare('push').direction.includes('Source'));
  const m = simulateMorselVsStatic({ threads: 4, skewFactor: 8 });
  assert.ok(m.morselMax < m.staticMax);
  assert.equal(exchangeOverheadModel({ partitions: 8, stages: 3 }).queueHops, 24);
  assert.ok(asyncStreamBehavior('cpu_bound').verdict.includes('starvation'));
  const lm = earlyVsLateMat({ rows: 1_000_000, selectivityPct: 2, payloadCols: 8 });
  assert.equal(lm.winner, 'Late Materialization');
  assert.ok(lm.savingsPct > 70);
  assert.equal(fusionSpecializationModel({ fused: true, nonNullSpec: true }).memPasses, 1);
  const eng = runTinyVectorEngine(50, 2);
  assert.deepEqual(eng.out, [{ id: 2, doubled: 160 }, { id: 4, doubled: 240 }]);
});

test('M06 model: expression tree interpreter counts recursive dispatches per row', () => {
  const r = evalExprTreePerRow({ rows: 100_000, nodes: 7 });
  assert.equal(r.recursiveCalls, 700_000);
  assert.ok(r.dispatchRatio > 4000);
});
