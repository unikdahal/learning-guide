import test from 'node:test';
import assert from 'node:assert/strict';
import {
  execModelCycleBreakdown,
  produceConsumeFlowModel,
  pipelinePushPullModel,
  morselExchangeModel,
  lateMatFusionModel,
} from '../../src/components/visuals/execution/m05-execution-upgrade-models.mjs';

test('M05 upgrade models compute accurate execution engine diagnostics', () => {
  const cyc = execModelCycleBreakdown({ selectivityPct: 30, numOps: 4 });
  assert.ok(cyc.bars[0].total > cyc.bars[2].total);
  assert.ok(cyc.bars[2].total >= cyc.bars[3].total);

  assert.equal(produceConsumeFlowModel({ mode: 'compiled' }).regResident, true);
  assert.equal(produceConsumeFlowModel({ mode: 'volcano' }).regResident, false);

  assert.equal(pipelinePushPullModel({ direction: 'push' }).pipelines.length, 3);
  assert.equal(pipelinePushPullModel({ direction: 'pull' }).isPush, false);

  const par = morselExchangeModel({ skewFactor: 6, cores: 8 });
  assert.ok(par.exchangeWallMs > par.morselWallMs);
  assert.ok(par.exchangeIdlePct > par.morselIdlePct);

  const mat = lateMatFusionModel({ selectivityPct: 5, payloadCols: 12, fused: true });
  assert.ok(mat.lateMB < mat.earlyMB);
  assert.equal(mat.winner, 'Late Materialization');
});
