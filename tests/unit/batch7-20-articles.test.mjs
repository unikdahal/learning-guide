import test from 'node:test';
import assert from 'node:assert/strict';

import {
  limitPushdownSim,
  eagerAggregationSim,
  ruleFixpointSim,
  datafusionRuleSim,
} from '../../src/components/visuals/optimizer/m12-logical-opt-models-ext.mjs';

import {
  whyCostsMatterSim,
  statsHistogramSim,
  filterSelectivitySim,
  joinCardinalitySim,
  correlationTrapSim,
  sketchesStatsSim,
  costModelWeightsSim,
  systemRDpSim,
  dpccpDphypSim,
  greedyJoinOrderSim,
  cascadesMemoSim,
  physicalPropsSim,
  joinAlgoDistSim,
  jobErrorBenchSim,
  feedbackOptSim,
  dpJoinRustLabSim,
} from '../../src/components/visuals/cbo/m13-cbo-models.mjs';

test('Module 12 extended models (4 articles)', () => {
  const lim = limitPushdownSim({ operator: 'UNION ALL', limitK: 20 });
  assert.equal(lim.canPush, true);

  const eager = eagerAggregationSim({ factRowsM: 20, distinctGroupsK: 10, dimRowsK: 50, enabled: true });
  assert.ok(eager.speedup > 100);

  const fp = ruleFixpointSim({ scenario: 'oscillate', maxPasses: 8 });
  assert.equal(fp.converged, false);
  assert.equal(fp.passesUsed, 8);

  const df = datafusionRuleSim({ rule: 'eliminate-redundant-filter' });
  assert.equal(df.transformed, true);
});

test('Module 13 CBO models (all 16 articles)', () => {
  const cSmall = whyCostsMatterSim({ plan: 'hash-small-build' });
  const cBig = whyCostsMatterSim({ plan: 'hash-large-build' });
  assert.ok(cSmall.cost < cBig.cost);

  const hMcv = statsHistogramSim({ histType: 'mcv-plus-equi-depth', skew: 'skewed', buckets: 8 });
  const hNo = statsHistogramSim({ histType: 'no-stats', skew: 'skewed', buckets: 8 });
  assert.ok(hMcv.estErrorPct < hNo.estErrorPct);

  const fs = filterSelectivitySim({ predType: 'equality', ndv: 100 });
  assert.equal(fs.selPct, 1);

  const jc = joinCardinalitySim({ leftRowsK: 1000, rightRowsK: 200, ndvLeft: 10000, ndvRight: 50000, joinsDepth: 3 });
  assert.equal(jc.singleEstK, 4000);

  const corr = correlationTrapSim({ tableRowsK: 1000, citySelPct: 2, zipSelPct: 2, useMultiColStats: false });
  assert.equal(corr.underEstX, 50);

  const hll = sketchesStatsSim({ sketch: 'hll', precisionBits: 12 });
  assert.equal(hll.memKB, 4);

  const cm = costModelWeightsSim({ rowsM: 10, plan: 'broadcast' });
  const cmShuf = costModelWeightsSim({ rowsM: 10, plan: 'shuffle' });
  assert.ok(cm.total < cmShuf.total);

  const dp = systemRDpSim({ tables: 5, shape: 'left-deep' });
  assert.equal(dp.subsets, 31);

  const dpccp = dpccpDphypSim({ graphType: 'chain', tables: 8 });
  assert.ok(dpccp.reductionX > 10);

  const greedy = greedyJoinOrderSim({ tables: 16, threshold: 12 });
  assert.ok(greedy.algo.includes('Greedy'));

  const casc = cascadesMemoSim({ groups: 6, enableBranchAndBound: true });
  assert.ok(casc.prunedExprs > 0);

  const pp = physicalPropsSim({ joinAlgo: 'sort-merge', inputAlreadySorted: true });
  assert.equal(pp.enforcersAdded, 0);

  const jd = joinAlgoDistSim({ smallSideMB: 32, largeSideMB: 4096, broadcastCapMB: 64, clusterNodes: 8 });
  assert.ok(jd.choice.includes('Broadcast'));

  const job = jobErrorBenchSim({ joins: 5, estQuality: 'postgres-default' });
  assert.ok(job.qError > 100);

  const fb = feedbackOptSim({ approach: 'aqe-runtime', estErrorX: 50 });
  assert.ok(fb.finalSlowdownX < 2);

  const lab = dpJoinRustLabSim({ topology: 'chain-4' });
  assert.ok(lab.dpCost < lab.greedyCost);
});
