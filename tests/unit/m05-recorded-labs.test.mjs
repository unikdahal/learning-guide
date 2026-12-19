// Module 05 labs replay recorded engine output and measurements. These tests check that the recorded data is
// complete and that the facts each article relies on are present in it.
import test from 'node:test';
import assert from 'node:assert/strict';
import { physicalEngines, physicalPasses } from '../../src/components/visuals/execution/physical-plan-data.mjs';

const engine = (prefix) => physicalEngines.find((e) => e.engine.startsWith(prefix));
const variant = (e, label) => e.variants.find((v) => v.label === label);

test('physical plan variants: every variant has a plan, settings and notes that point at real lines', () => {
  assert.deepEqual(physicalEngines.map((e) => e.engine.split(' ')[0]), ['DataFusion', 'PostgreSQL', 'DuckDB', 'Spark']);
  for (const e of physicalEngines) {
    for (const v of e.variants) {
      const lines = v.plan.split('\n');
      assert.ok(v.sql && v.settings.length && v.notes.length >= 2, `${e.engine} ${v.label}`);
      const at = v.notes.map((n) => n.line);
      assert.deepEqual(at, [...at].sort((a, b) => a - b), 'notes numbered top to bottom');
      for (const n of v.notes) assert.ok(lines[n.line] && lines[n.line].trim(), `${v.label}: ${n.text}`);
    }
  }
});

test('DataFusion variants show the operators the article describes', () => {
  const df = engine('DataFusion');
  assert.match(variant(df, 'Default').plan, /HashJoinExec: mode=CollectLeft/);
  assert.match(variant(df, 'Partitioned hash join').plan, /HashJoinExec: mode=Partitioned/);
  const smj = variant(df, 'Sort-merge join').plan;
  assert.match(smj, /SortMergeJoinExec/);
  assert.match(smj, /SortExec: expr=\[customer_id@0 ASC\]/);
  assert.match(variant(df, 'One partition').plan, /AggregateExec: mode=Single/);
  const sorted = variant(df, 'Group by: sorted input');
  assert.match(sorted.plan, /group_clustering_mode=Full/);
  assert.doesNotMatch(sorted.plan, /SortExec/);
  assert.match(variant(df, 'Group by: unsorted input').plan, /SortExec: TopK\(fetch=5\)/);
  for (const v of df.variants) assert.match(v.time, /^[\d.]+ ms \(median of 7 runs\)$/);
  const ms = (label) => parseFloat(variant(df, label).time);
  assert.ok(ms('Sort-merge join') > 2 * ms('Default'));
  assert.ok(ms('Group by: sorted input') < ms('Group by: unsorted input'));
});

test('PostgreSQL variants: hash join off picks a nested loop, and the index removes the sort', () => {
  const pg = engine('PostgreSQL');
  assert.match(variant(pg, 'Hash join off').plan, /Nested Loop/);
  assert.match(variant(pg, 'Merge join').plan, /Merge Join/);
  const idx = variant(pg, 'Group by: index order').plan;
  assert.match(idx, /Index Scan using orders_customer/);
  assert.doesNotMatch(idx, /Sort/);
  for (const v of pg.variants) assert.match(v.time, /ms \(one run\)$/);
});

test('physical optimizer passes: each step changes the plan and EnsureRequirements adds the enforcers', () => {
  assert.equal(physicalPasses[0].name, 'initial physical plan');
  for (let i = 1; i < physicalPasses.length; i++) {
    assert.notEqual(physicalPasses[i].plan, physicalPasses[i - 1].plan, physicalPasses[i].name);
    assert.ok(physicalPasses[i].why, physicalPasses[i].name);
  }
  const before = physicalPasses.findIndex((p) => p.name === 'after EnsureRequirements');
  assert.ok(before > 0);
  assert.doesNotMatch(physicalPasses[before - 1].plan, /RepartitionExec/);
  assert.match(physicalPasses[before].plan, /RepartitionExec: partitioning=Hash\(\[region@0\], 4\)/);
  assert.match(physicalPasses[before].plan, /SortPreservingMergeExec/);
});

import { volcanoCases, volcanoPostgres } from '../../src/components/visuals/execution/volcano-data.mjs';

const nextCalls = (c, op) => c.events.filter((e) => e.op === op && e.what === 'next()').length;

test('volcano traces: calls nest, counts match the summary, and results are complete', () => {
  assert.equal(volcanoCases.length, 4);
  for (const c of volcanoCases) {
    let depth = 0;
    for (const e of c.events) {
      if (e.what.endsWith('()')) { assert.equal(e.depth, depth, c.title); depth++; }
      else { depth--; assert.equal(e.depth, depth, c.title); }
    }
    assert.equal(depth, 0, c.title);
    for (const k of c.calls) assert.equal(nextCalls(c, k.op), k.next, `${c.title}: ${k.op}`);
    const out = c.events.filter((e) => e.depth === 0 && e.what.startsWith('returns (')).map((e) => e.what.slice(8));
    assert.deepEqual(out, c.result, c.title);
    assert.equal(c.ops[0].depth, 0);
  }
});

test('volcano traces show laziness and blocking', () => {
  const [plain, limit, agg, join] = volcanoCases;
  assert.equal(nextCalls(plain, 'Scan orders'), 7);
  assert.equal(nextCalls(limit, 'Scan orders'), 3);
  // The aggregate's first call drains the scan before anything is returned.
  const firstOut = agg.events.findIndex((e) => e.depth === 0 && e.what.startsWith('returns ('));
  assert.equal(agg.events.slice(0, firstOut).filter((e) => e.op === 'Scan orders' && e.what === 'next()').length, 7);
  // The join reads its whole build side during open().
  const opened = join.events.findIndex((e) => e.op.startsWith('HashJoin') && e.what === 'opened');
  assert.equal(join.events.slice(0, opened).filter((e) => e.op === 'Scan customers' && e.what === 'next()').length, 4);
});

test('PostgreSQL recordings: LIMIT stops the scan, sort and aggregate do not', () => {
  const [lim, sort, agg] = volcanoPostgres;
  assert.equal(lim.scanRows, 2);
  assert.equal(sort.scanRows, 1600000);
  assert.equal(agg.scanRows, 2000000);
  assert.ok(lim.ms < 1 && agg.ms > 100 * lim.ms);
});

import { tupleCostBars } from '../../src/components/visuals/execution/tuple-cost-data.mjs';

test('tuple cost: each step removes overhead, and the vectorized engines beat PostgreSQL', () => {
  const by = Object.fromEntries(tupleCostBars.map((b) => [b.label, b]));
  const steps = tupleCostBars.filter((b) => b.group === 'steps').map((b) => b.ns);
  assert.equal(steps.length, 5);
  for (let i = 1; i < steps.length; i++) assert.ok(steps[i] < steps[i - 1], `step ${i} should be faster`);
  for (const b of tupleCostBars) {
    assert.ok(b.lo <= b.ns && b.ns <= b.hi, b.label);
    assert.ok(b.why && b.code && b.source, b.label);
  }
  assert.ok(by['Loop, 128-byte rows'].ns > 5 * by['Hand-written loop'].ns);
  assert.ok(by['PostgreSQL 16, JIT off'].ns > by['PostgreSQL 16, JIT on'].ns);
  assert.ok(by['PostgreSQL 16, JIT on'].ns > 10 * by['DataFusion 56'].ns);
});

import { materializeRust, materializeMonet, materializeNumpy } from '../../src/components/visuals/execution/materialize-data.mjs';

test('materialization: column at a time needs memory that grows with the data, the others do not', () => {
  const sizes = materializeRust.filter((r) => r.kind === 'size');
  const col = sizes.filter((r) => r.strategy === 'column at a time');
  for (let i = 1; i < col.length; i++) assert.ok(col[i].peakBytes > col[i - 1].peakBytes);
  for (const r of sizes.filter((r) => r.strategy !== 'column at a time')) assert.ok(r.peakBytes <= 16 * 1024, r.strategy);
  // Slower per row on the largest input than on the smallest.
  assert.ok(col[col.length - 1].ns > 5 * col[0].ns);
  const sel = materializeRust.filter((r) => r.kind === 'selectivity' && r.strategy === 'column at a time');
  assert.ok(sel[0].peakBytes < sel[sel.length - 1].peakBytes / 50, '1% selectivity needs little memory');
});

test('MonetDB trace: four column operations whose outputs scale with selectivity', () => {
  assert.match(materializeMonet.version, /MonetDBe/);
  const t20 = materializeMonet.runs.find((r) => r.threshold === 20);
  assert.deepEqual(t20.steps.map((s) => s.op), ['algebra.thetaselect', 'algebra.projection', 'batcalc.*', 'aggr.sum']);
  assert.equal(t20.steps[0].rows, 8000000);
  assert.equal(t20.steps[2].type, 'hge');
  const all = materializeMonet.runs.find((r) => r.threshold === 0);
  assert.ok(all.steps[1].us < 100, 'projection of a dense candidate list copies nothing');
  assert.ok(materializeNumpy.some((l) => l.startsWith('peak extra memory')));
});

import { vectorTrace, vectorBatches, vectorPrimitives, vectorDataFusionFilter } from '../../src/components/visuals/execution/vectorized-data.mjs';

test('vectorized trace: every scan batch is followed by its filter and projection, and they agree', () => {
  assert.equal(vectorTrace.length % 3, 0);
  for (let b = 0; b < vectorTrace.length; b += 3) {
    const [scan, filter, proj] = vectorTrace.slice(b, b + 3);
    assert.deepEqual([scan.op, filter.op, proj.op], ['scan', 'filter', 'project']);
    const expected = scan.amount.map((a, i) => [a, i]).filter(([a]) => a > 20).map(([, i]) => i);
    assert.deepEqual(filter.sel, expected);
    assert.deepEqual(proj.id, filter.sel.map((i) => scan.id[i]));
    assert.deepEqual(proj['amount*2'], filter.sel.map((i) => scan.amount[i] * 2));
  }
});

test('vectorized whole query: calls fall with batch size and so does time per row', () => {
  const [one, sixteen, big] = vectorBatches;
  assert.deepEqual([one.size, sixteen.size, big.size], [1, 16, 1024]);
  assert.equal(one.calls[0], 10000001);
  assert.equal(big.calls[0], Math.ceil(10000000 / 1024) + 1);
  assert.ok(one.ns > sixteen.ns && sixteen.ns > big.ns);
  const p = Object.fromEntries(vectorPrimitives.map((x) => [`${x.name}|${x.data}`, x.ns]));
  assert.ok(p['with a branch|random order'] > 3 * p['without a branch|random order']);
  assert.ok(p['compute all, mask: AVX2|random order'] < p['compute all, mask: SSE2 (default target)|random order']);
  assert.match(vectorDataFusionFilter, /selectivity=80%/);
});

import { batchLab, batchDataFusion } from '../../src/components/visuals/execution/batch-size-data.mjs';

test('batch size curves: steep at the small end, a flat valley, rising at the large end', () => {
  const best = (xs) => xs.reduce((a, b) => (b.ns < a.ns ? b : a));
  const lab = best(batchLab);
  assert.ok(lab.batch >= 256 && lab.batch <= 16384, `lab best at ${lab.batch}`);
  assert.ok(batchLab[0].ns > 3 * lab.ns);
  assert.ok(batchLab[batchLab.length - 1].ns > 1.5 * lab.ns);
  for (const r of batchLab) assert.equal(r.bytes, r.batch * 20);
  const df = best(batchDataFusion);
  assert.ok(df.batch >= 4096 && df.batch <= 131072, `DataFusion best at ${df.batch}`);
  assert.ok(batchDataFusion[0].ns > 5 * df.ns);
  assert.ok(batchDataFusion[batchDataFusion.length - 1].ns > 1.3 * df.ns);
  assert.equal(batchDataFusion[batchDataFusion.length - 1].batches, '1');
});

import { codegenQueries, codegenTimings, codegenSpark } from '../../src/components/visuals/execution/codegen-data.mjs';

test('codegen: the traced code pieces assemble into the program, one loop per pipeline', () => {
  const loops = (code) => (code.match(/^\s*for \(/gm) ?? []).length;
  const [sum, join] = codegenQueries;
  for (const q of codegenQueries) {
    assert.equal(q.steps.filter((s) => s.code).map((s) => s.code).join('\n'), q.code);
    assert.ok(q.steps.every((s) => s.depth >= 1));
  }
  assert.equal(loops(sum.code), 1);
  assert.match(sum.code, /long sum = 0;/);
  assert.equal(loops(join.code), 3);
  const build = join.code.indexOf('ht_put'), probe = join.code.indexOf('ht_get');
  assert.ok(build > 0 && probe > build, 'the build loop comes before the probe loop');
});

test('codegen timings: optimized generated code beats DataFusion, unoptimized does not on the join', () => {
  const t = codegenTimings;
  assert.ok(t.sumO2 < t.sumDF && t.joinO2 < t.joinDF);
  assert.ok(t.joinO0 > t.joinDF);
  assert.ok(t.compileO2 > t.compileO0);
  const spark = Object.fromEntries(codegenSpark.map((r) => [`${r.mode}|${r.query}`, r.ms]));
  assert.ok(spark['whole-stage codegen on|q_join'] < spark['whole-stage codegen off|q_join']);
});

import { vvcGroups } from '../../src/components/visuals/execution/vec-vs-compiled-data.mjs';

test('vectorized vs compiled: compiled wins arithmetic, vectorized wins large chained probes', () => {
  const g = Object.fromEntries(vvcGroups.map((x) => [x.workload, Object.fromEntries(x.bars.map((b) => [b.style, b]))]));
  assert.ok(g['TPC-H Q1 arithmetic']['compiled (fused loop)'].ns < g['TPC-H Q1 arithmetic']['vectorized (primitives)'].ns);
  const chained = g['chained hash probe, 8,388,608 keys'];
  assert.ok(chained['vectorized (two stages)'].ns < chained['compiled (fused loop)'].ns);
  const open = g['hash probe, 8,388,608 keys'];
  assert.ok(open['compiled, prefetch 16 ahead'].ns < open['compiled (fused loop)'].ns);
  for (const grp of vvcGroups) {
    assert.ok(grp.note, grp.workload);
    for (const b of grp.bars) assert.ok(b.lo <= b.ns && b.ns <= b.hi, `${grp.workload} ${b.style}`);
  }
});

import { pipelineQueries } from '../../src/components/visuals/execution/pipelines-data.mjs';

test('pipelines: breakers delay the first batch, streaming pipelines do not', () => {
  const q = Object.fromEntries(pipelineQueries.map((x) => [x.title, x]));
  assert.equal(pipelineQueries.length, 10);
  // Streaming pipelines deliver early; full breakers deliver after consuming their input.
  assert.ok(q.filter.firstMs < 0.2 * q.filter.totalMs);
  assert.ok(q.sort.firstMs > 0.4 * q.sort.totalMs);
  assert.equal(q['hash aggregate'].firstMs, q['hash aggregate'].totalMs);
  // Sorted input turns the aggregate from a breaker into a streaming operator.
  assert.equal(q['hash aggregate'].pipelines.length, 2);
  assert.equal(q['aggregate on sorted input'].pipelines.length, 1);
  assert.ok(q['aggregate on sorted input'].firstMs < q['hash aggregate'].firstMs / 10);
  assert.ok(q['aggregate on sorted input'].peakMiB < q['hash aggregate'].peakMiB / 5);
  // A top-k keeps k rows; a sort keeps everything.
  assert.ok(q['top 10 by a computed key'].peakMiB < q.sort.peakMiB / 20);
  assert.deepEqual(q['top 10 by a computed key'].scans, [{ file: 'orders', rows: 4000000 }]);
  assert.ok(q['top 10'].scans[0].rows < 4000000);
  assert.ok(q['filter and limit'].scans[0].rows <= 8192);
  // The side the hash table is built on decides when output starts.
  assert.equal(q['hash join'].buildRows, 100000);
  assert.equal(q['hash join after a filter'].buildRows, 80000);
  assert.ok(q['hash join'].firstMs < 0.2 * q['hash join'].totalMs);
  assert.ok(q['hash join after a filter'].firstMs > 0.9 * q['hash join after a filter'].totalMs);
  assert.equal(q['join, aggregate, sort'].pipelines.length, 4);
  for (const x of pipelineQueries) {
    assert.ok(x.note && x.firstMs <= x.totalMs, x.title);
    for (const n of x.nodes) assert.ok(x.pipelines.some((p) => p.id === n.pipeline), x.title);
  }
});

import { pushPullTrace, pushPullStats } from '../../src/components/visuals/execution/push-pull-data.mjs';

test('push vs pull: same work, different control', () => {
  const { pull, push, pushOverPull } = pushPullStats;
  assert.equal(pull.groups, push.groups);
  // Same cost per row: within 5% round by round.
  assert.ok(Math.abs(pushOverPull.median - 1) < 0.05);
  // Pull's first step drains the whole input; push returns after every chunk.
  assert.ok(pull.longestStepMs > 0.9 * pull.longMs);
  assert.ok(push.longestStepMs < 0.1 * push.longMs);
  assert.equal(push.steps, Math.ceil(4000000 / 2048) + 1 + Math.ceil(50000 / 2048) + 1);
  // A short query sharing the thread waits for the long query's first step only under pull.
  assert.ok(pull.shortSharedMs > 0.9 * pull.longMs);
  assert.ok(push.shortSharedMs < 10 * push.shortAloneMs);
  assert.equal(pull.limitScanned, 2048);
  assert.equal(push.limitScanned, 2048);
  // Traces: pull nests five frames deep; push never more than three.
  assert.equal(Math.max(...pushPullTrace.pull.map((e) => e.stack.length)), 5);
  assert.equal(Math.max(...pushPullTrace.push.map((e) => e.stack.length)), 3);
  for (const s of ['pull', 'push']) {
    for (const e of pushPullTrace[s]) assert.equal(e.stack.length, e.depth + 1);
  }
});

import { morselConfigs, morselSizes, morselTimelines, morselDataFusion } from '../../src/components/visuals/execution/morsels-data.mjs';

test('morsels: balance skewed work, size trade-off, elasticity', () => {
  const c = morselConfigs;
  // Static halves leave a thread idle on skewed input; morsels keep both busy.
  assert.ok(c['skewed, static'].utilization < 0.6);
  assert.ok(c['skewed, morsels of 100000'].utilization > 0.98);
  assert.ok(c['skewed, morsels of 100000'].wallMs < 0.8 * c['skewed, static'].wallMs);
  // Uniform input: static is fine.
  assert.ok(c['uniform, static'].utilization > 0.9);
  // Size: tiny morsels cost overhead, huge ones leave a tail.
  const by = Object.fromEntries(morselSizes.map((s) => [s.rows, s]));
  assert.ok(by[256].utilization < by[16384].utilization);
  assert.ok(by[2097152].tailMs > 5 * by[16384].tailMs);
  assert.ok(by[8388608].utilization < 0.6);
  // Elasticity: the second query no longer waits for the first.
  assert.ok(c.elastic.latencyMs < c['finish the long query first'].latencyMs / 2);
  // Timelines cover all the input, once.
  for (const [k, ev] of Object.entries(morselTimelines)) {
    const rows = ev.filter((e) => e.query === 0).reduce((a, e) => a + e.rows, 0);
    assert.equal(rows, 16777216, k);
    for (const e of ev) assert.ok(e.t0 <= e.t1 && (e.thread === 0 || e.thread === 1));
  }
  assert.ok(morselDataFusion.onMs < morselDataFusion.offMs);
});

import { exchangePlans, exchangeScale, exchangeSkew, exchangeCross } from '../../src/components/visuals/execution/exchange-data.mjs';

test('exchange: plans, scaling, what crosses, hot keys', () => {
  const ex = (lines) => lines.filter((l) => /^\s*(RepartitionExec|CoalescePartitionsExec|SortPreservingMergeExec)/.test(l));
  // One partition needs no exchange; more partitions add a hash repartition.
  for (const q of Object.keys(exchangePlans)) {
    assert.equal(ex(exchangePlans[q]['1']).length, 0, q);
    assert.ok(ex(exchangePlans[q]['2']).some((l) => l.includes('Hash(')), q);
  }
  assert.ok(exchangePlans['join, aggregate, sort']['2'].some((l) => l.includes('mode=CollectLeft')));
  // Memory grows with partitions; the join scales on 2 cores.
  const agg = exchangeScale.aggregate;
  assert.ok(agg[3].peakMiB > 3 * agg[0].peakMiB);
  const join = exchangeScale['join, aggregate, sort'];
  assert.ok(join[1].ms < 0.7 * join[0].ms);
  // Forcing partial aggregation shrinks what crosses the exchange to one row per group per partition.
  assert.equal(exchangeCross['partial aggregation always on'].rowsExchanged, 200000);
  assert.ok(exchangeCross['partial aggregation adaptive (default)'].rowsExchanged > 7900000);
  assert.ok(exchangeCross['partial aggregation always on'].ms < exchangeCross['partial aggregation adaptive (default)'].ms);
  // A hot key unbalances hash partitions; a shared table does not.
  const hot = exchangeSkew['window: hot key'].partitions;
  assert.deepEqual(hot.map((p) => p.rows), [2000000, 6000000]);
  assert.ok(hot[1].ms > 2 * hot[0].ms);
  assert.ok(exchangeSkew['window: hot key'].ms > exchangeSkew['window: even keys'].ms);
  assert.deepEqual(exchangeSkew['join: hot key, one shared table'].partitions.map((p) => p.rows), [4000000, 4000000]);
  assert.equal(exchangeSkew['join: hot key, partitioned join'].mode, 'Partitioned');
});

import { asyncWait, asyncWaitTraces, asyncShare, asyncBatchMs } from '../../src/components/visuals/execution/async-data.mjs';

test('async streams: overlapping waits, cancellation, no preemption', () => {
  const by = Object.fromEntries(asyncWait.map((r) => [r.partitions, r]));
  // Awaited waits overlap across partitions; blocking waits are limited to the 2 threads.
  assert.ok(by[50].awaitMs < by[1].awaitMs / 20);
  assert.ok(Math.abs(by[50].blockMs - by[2].blockMs) < 0.05 * by[2].blockMs);
  const overlap = (ev) => {
    const pts = ev.flatMap((e) => [[e.t0, 1], [e.t1, -1]]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    let c = 0, best = 0;
    for (const [, d] of pts) { c += d; best = Math.max(best, c); }
    return best;
  };
  assert.equal(overlap(asyncWaitTraces.await), 8);
  assert.ok(overlap(asyncWaitTraces.block) <= 2);
  // Cancellation is prompt when batches are cheap; a slow batch delays yields by Tokio's budget of 128.
  const s = asyncShare;
  assert.ok(s['GROUP BY, same runtime'].abortMs < 5);
  assert.equal(s['slow UDF, same runtime'].batchesAfter, 128);
  const expected = 128 * asyncBatchMs['slow UDF'];
  assert.ok(Math.abs(s['slow UDF, same runtime'].gapMs - expected) < 0.1 * expected);
  assert.ok(s['slow UDF, on its own 1-thread runtime'].gapMs < 10);
  assert.ok(s['slow UDF, on its own 1-thread runtime'].abortMs > 500);
});

import { lateMem, lateParquet } from '../../src/components/visuals/execution/late-data.mjs';

test('late materialization: wins when whole units can be skipped', () => {
  const m = Object.fromEntries(lateMem.map((r) => [r.selectivity, r]));
  assert.ok(m[0.001].lateNs < m[0.001].earlyNs / 3);
  // A cache line holds 8 values: at 1/8 selectivity most lines are touched.
  assert.ok(m[0.125].linesTouchedPct > 70 && m[0.125].linesTouchedPct < 85);
  assert.ok(m[0.125].lateNs > 0.8 * m[0.125].earlyNs);
  // Lines touched never fall below the share of rows passing, and grow faster than it.
  for (const r of lateMem) assert.ok(r.linesTouchedPct >= 100 * r.selectivity - 0.1, String(r.selectivity));
  const pq = (layout, s) => lateParquet.find((r) => r.layout === layout && r.selectivity === s);
  // Scattered: the same bytes are read either way.
  assert.equal(pq('scattered', 0.001).mibAfter, pq('scattered', 0.001).mibWhile);
  // Clustered: pushdown skips pages of the other columns.
  assert.ok(pq('clustered', 0.001).mibWhile < 0.2 * pq('clustered', 0.001).mibAfter);
  assert.ok(pq('clustered', 0.01).whileMs < pq('clustered', 0.01).afterMs / 4);
  for (const r of lateParquet) assert.equal(r.rows, r.matched || r.rows);
});

import { fusionGroups, fusionCodeSize } from '../../src/components/visuals/execution/fusion-data.mjs';

test('fusion and specialization: fewer intermediates, fewer decisions, more code', () => {
  const g = Object.fromEntries(fusionGroups.map((x) => [x.id, Object.fromEntries(x.bars.map((b) => [b.label, b.ns]))]));
  const cache = g['fusion-cache'];
  assert.ok(cache['one loop'] < cache['1 expression primitive + 2'] && cache['1 expression primitive + 2'] < cache['5 primitives per vector']);
  const mem = g['fusion-memory'];
  assert.ok(mem['one loop'] < mem['5 primitives per vector']);
  assert.ok(g.spec['a + b, operator chosen per value'] > 3 * g.spec['a + b, operator chosen per vector']);
  assert.ok(g.spec['a + 5, 5 kept as a scalar'] < g.spec['a + 5, 5 broadcast into a vector']);
  assert.ok(g.nulls['no nulls: branch per value'] > 10 * g.nulls['no nulls: AND the bitmaps']);
  // 120 combinations requested; identical machine code is merged.
  assert.equal(fusionCodeSize.requested, 120);
  assert.ok(fusionCodeSize.inBinary < 120 && fusionCodeSize.inBinary >= 60);
  const perType = Object.values(fusionCodeSize.perType);
  assert.equal(perType.reduce((a, t) => a + t.instances, 0), fusionCodeSize.inBinary);
});

import { tinyEngine } from '../../src/components/visuals/execution/tiny-engine-data.mjs';

test('tiny engine: batches amortize, small batches lose, limits over-scan', () => {
  const full = Object.fromEntries(tinyEngine['no limit'].map((r) => [r.engine, r]));
  const lim = Object.fromEntries(tinyEngine['LIMIT 10'].map((r) => [r.engine, r]));
  for (const r of tinyEngine['no limit']) assert.equal(r.rowsOut, 1382400, r.engine);
  assert.ok(full['batches of 8192'].nsPerRow < full['tuple at a time'].nsPerRow / 4);
  assert.ok(full['batches of 16'].nsPerRow > 2 * full['tuple at a time'].nsPerRow);
  // Per-row cost falls as batches grow, up to 8,192.
  const sizes = [16, 64, 256, 1024, 8192].map((n) => full[`batches of ${n}`].nsPerRow);
  for (let i = 1; i < sizes.length; i++) assert.ok(sizes[i] < sizes[i - 1]);
  // LIMIT scans at least one whole batch.
  for (const n of [64, 256, 1024, 8192, 65536]) assert.equal(lim[`batches of ${n}`].scanned, n);
  assert.ok(lim['tuple at a time'].scanned < 100);
  for (const r of tinyEngine['LIMIT 10']) assert.equal(r.rowsOut, 10);
});
