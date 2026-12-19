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
