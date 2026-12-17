import test from 'node:test';
import assert from 'node:assert/strict';

import {
  aggPushdownCost,
  adaptiveSkipPartial,
  rustVecAggBench,
} from '../../src/components/visuals/aggregation/m09-agg-models-ext.mjs';

import {
  sortNullOrder,
  comparisonVsRadix,
  normalizedKeyEncode,
  externalMergeSortPlan,
  tournamentTreeMerge,
  topKHeapCompare,
  dynamicTopKFilter,
  parallelSortSplitters,
  windowSortSharing,
  windowFrameCompare,
  segmentTreeWindow,
  rankingFunctionsDemo,
  navigationFrameDemo,
  streamingVsBatchWindow,
  externalSortLabBench,
} from '../../src/components/visuals/sorting/m10-sort-window-models.mjs';

import {
  memoryManagementCompare,
  memoryPoolReservation,
} from '../../src/components/visuals/memory/m11-memory-models.mjs';

test('M09 ext models: agg pushdown, adaptive skip partial, Rust vec agg lab', () => {
  const pd = aggPushdownCost({ factRows: 10_000_000, groups: 50_000, dimRows: 100_000 });
  assert.equal(pd.paysOff, true);
  assert.ok(pd.speedup > 1.5);

  const sk = adaptiveSkipPartial({ rows: 5_000_000, distinctGroups: 4_000_000, threshold: 0.75 });
  assert.equal(sk.skipped, true);
  assert.ok(sk.savedOps > 0);

  const rb = rustVecAggBench({ rows: 2_000_000, groups: 10_000, vectorized: true });
  const rbSlow = rustVecAggBench({ rows: 2_000_000, groups: 10_000, vectorized: false });
  assert.ok(rb.totalMs < rbSlow.totalMs);
});

test('M10 models: sort NULLs, radix vs cmp, normalized keys, external merge, loser tree, Top-K, windows, frames, segtree, rank, nav', () => {
  const sn = sortNullOrder({ nullsFirst: true, desc: false });
  assert.deepEqual(sn.ordered, [null, null, 10, 20, 30]);

  const cr = comparisonVsRadix({ rows: 4_000_000, keyBytes: 8 });
  assert.equal(cr.winner, 'LSB/MSB Radix Sort');

  const neg = normalizedKeyEncode({ value: -42, desc: false });
  const pos = normalizedKeyEncode({ value: 42, desc: false });
  assert.ok(neg.hex < pos.hex);

  const ext = externalMergeSortPlan({ inputMB: 4096, memBudgetMB: 256, mergeFanIn: 16 });
  assert.equal(ext.runs, 16);
  assert.equal(ext.mergePasses, 1);

  const tt = tournamentTreeMerge({ k: 32, totalRows: 1_000_000 });
  assert.ok(tt.loserCmpsPerRow < tt.heapCmpsPerRow);

  const tk = topKHeapCompare({ rows: 10_000_000, k: 100 });
  assert.ok(tk.speedup > 5);

  const dyn = dynamicTopKFilter({ rowGroups: 100, k: 50, orderedness: 0.8 });
  assert.ok(dyn.skippedGroups > 50);

  const ps = parallelSortSplitters({ rows: 16_000_000, threads: 8 });
  assert.equal(ps.splitters, 7);

  const ws = windowSortSharing({ windows: 3, sharedPrefix: true });
  assert.equal(ws.savedSorts, 2);

  const wfRows = windowFrameCompare({ mode: 'ROWS', currentIdx: 1 });
  const wfRange = windowFrameCompare({ mode: 'RANGE', currentIdx: 1 });
  assert.deepEqual(wfRows.included, [10, 20]);
  assert.deepEqual(wfRange.included, [10, 20, 20]);

  const st = segmentTreeWindow({ n: 100_000, avgFrame: 20_000 });
  assert.ok(st.speedup > 100);

  const rk = rankingFunctionsDemo({ scores: [100, 90, 90, 80] });
  assert.equal(rk.rows[3].rank, 4);
  assert.equal(rk.rows[3].denseRank, 3);

  const nvDef = navigationFrameDemo({ defaultFrame: true });
  const nvFull = navigationFrameDemo({ defaultFrame: false });
  assert.equal(nvDef.lastVal, 20);
  assert.equal(nvFull.lastVal, 30);

  const sb = streamingVsBatchWindow({ rows: 1_000_000, frameWidth: 100, boundedAhead: false });
  assert.equal(sb.memRows, 100);

  const lb = externalSortLabBench({ rows: 5_000_000, normalized: true, memMB: 64 });
  assert.ok(lb.runs > 1);
});

test('M11 models: memory isolation and FairSpillPool vs Greedy reservations', () => {
  const mm = memoryManagementCompare({ queries: 8, peakPerQueryMB: 1536, nodeRamGB: 8 });
  assert.equal(mm.unmanagedOom, true);

  const fair = memoryPoolReservation({ poolCapMB: 512, opAMb: 300, opBMb: 260, policy: 'fair' });
  assert.equal(fair.grantedA, 256);
  assert.equal(fair.grantedB, 256);
});
