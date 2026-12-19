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
