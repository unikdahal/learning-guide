import test from 'node:test';
import assert from 'node:assert/strict';

import {
  vectorizedKernelTrace,
  conditionalCaseEval,
  cseSavings,
  castKernelSim,
  stringAccelPath,
  timestampArithmetic,
  jitBreakeven,
  udfBoundaryCost,
} from '../../src/components/visuals/expressions/m06-expr-models.mjs';
import {
  fileReadStages,
  predicatePushdownClassify,
  bloomFalsePositiveRate,
  partitionPruningSim,
  scanLateMatSim,
  asyncIoPrefetchSim,
  coalesceRanges,
  parquetScannerLab,
} from '../../src/components/visuals/scans/m07-scan-models.mjs';
import {
  joinTypesDemo,
  sortMergeJoinCost,
  hashJoinBuildProbe,
  hashTableCompare,
} from '../../src/components/visuals/joins/m08-join-models.mjs';

test('M06 models: vectorized kernels, safe CASE, CSE, casts, strings, timestamps, JIT, UDF', () => {
  assert.deepEqual(vectorizedKernelTrace().out, [25, 61, 122, 200]);
  assert.equal(conditionalCaseEval({ safeBranching: false }).ok, false);
  assert.deepEqual(conditionalCaseEval({ safeBranching: true }).results, [0, 20, 0, 10]);
  assert.equal(cseSavings({ rows: 100_000, repeatedOps: 4 }).reductionPct, 75);
  assert.equal(castKernelSim({ input: 'abc', target: 'INT32', mode: 'strict' }).ok, false);
  assert.equal(castKernelSim({ input: 'abc', target: 'INT32', mode: 'safe' }).out, 'NULL (TRY_CAST)');
  assert.ok(stringAccelPath('foo%').fastPath.includes('Prefix'));
  assert.equal(timestampArithmetic({ epochSecs: 1767225600, addDays: 1 }).added, 1767225600 + 86400);
  assert.equal(jitBreakeven({ rows: 10_000_000 }).winner, 'JIT Compiled');
  assert.ok(udfBoundaryCost({ mode: 'arrow_vec' }).ms < udfBoundaryCost({ mode: 'python_row' }).ms);
});

test('M07 models: file read, pushdown, Bloom FPR, partitions, late mat, async IO, coalescing, scanner', () => {
  assert.equal(fileReadStages.length, 4);
  assert.ok(predicatePushdownClassify('CAST(ts_str AS DATE) >= 2026-01-01').pushable.includes('Blocked'));
  assert.ok(bloomFalsePositiveRate({ bitsPerKey: 10, hashes: 7 }).fprPct < 1.0);
  assert.ok(partitionPruningSim({ overPartitioned: true }).warning.includes('OVER-PARTITIONING'));
  assert.ok(scanLateMatSim({ selectivityPct: 2 }).savedPct > 90);
  assert.equal(asyncIoPrefetchSim({ requests: 32, rttMs: 40, concurrency: 8 }).speedup, 8);
  const cr = coalesceRanges([[0, 100], [120, 200], [500, 600]], 64);
  assert.equal(cr.coalescedCount, 2);
  assert.equal(cr.wastedKB, 20);
  assert.equal(parquetScannerLab({ projection: true, rowGroupPrune: true, pagePrune: true }).reductionX, 16);
});

test('M08 models: join types, sort-merge, hash build/probe, chaining vs open addressing', () => {
  assert.equal(joinTypesDemo('semi').rows.length, 1);
  assert.equal(joinTypesDemo('inner').rows.length, 2);
  assert.equal(sortMergeJoinCost({ preSorted: true }).sortWork, 0);
  assert.equal(hashJoinBuildProbe({ leftRows: 5000, rightRows: 500000 }).buildSide, 'Left');
  assert.ok(hashTableCompare({ loadFactor: 0.9, strategy: 'open_linear' }).avgProbes > 5);
});
