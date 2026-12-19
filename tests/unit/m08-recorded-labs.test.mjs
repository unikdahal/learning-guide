import test from 'node:test';
import assert from 'node:assert/strict';

import { joinCases, joinCustomers, joinOrders } from '../../src/components/visuals/joins/join-types-data.mjs';
import {
  nestedLoopTrace, nestedLoopScaling, nestedLoopBlocking, nestedLoopCache, nestedLoopBand, nestedLoopEngines, nestedLoopChoices,
} from '../../src/components/visuals/joins/nested-loop-data.mjs';
import {
  indexTrace, indexCrossover, indexParquet, indexPostgres, indexPostgresDup, indexPostgresClustered, indexDuckdb,
} from '../../src/components/visuals/joins/index-join-data.mjs';

test('join types: recorded results follow the definitions', () => {
  const c = Object.fromEntries(joinCases.map((x) => [x.name, x]));
  const names = (k) => c[k].rows.map((r) => r[0]);
  assert.equal(joinCustomers.length, 4);
  assert.equal(joinOrders.length, 5);
  // Ana has two orders: twice in an inner join, once in a semi join.
  assert.deepEqual(names('inner'), ['Ana', 'Ana', 'Bo']);
  assert.deepEqual(names('left semi'), ['Ana', 'Bo']);
  assert.deepEqual(names('EXISTS'), names('left semi'));
  assert.deepEqual(names('NOT EXISTS'), ['Cy', 'Dee']);
  // NULL keys never match; outer joins keep them.
  assert.ok(c['left outer'].rows.some((r) => r[0] === 'Dee' && r[1] === 'NULL'));
  assert.equal(c['full outer'].rows.length, 7);
  // NOT IN with a NULL in the subquery is empty; the mark is true or NULL, never false here.
  assert.equal(c['NOT IN'].rows.length, 0);
  assert.deepEqual(c.mark.rows.map((r) => r[1]), ['true', 'true', 'NULL', 'NULL']);
  assert.deepEqual(names('IN inside OR'), ['Ana', 'Bo', 'Cy']);
  // Plans: DataFusion's null-aware anti join and mark joins; PostgreSQL's subplans.
  assert.match(c['NOT IN'].datafusion, /Anti.*null_aware/);
  assert.match(c['IN inside OR'].datafusion, /Mark/);
  assert.match(c['NOT IN'].duckdb, /MARK/);
  assert.match(c['NOT IN'].postgres, /SubPlan/);
});

test('nested loop: the trace visits every pair once and blocking changes passes, not comparisons', () => {
  const { left, right, blocks } = nestedLoopTrace;
  assert.deepEqual(Object.keys(blocks), ['1', '2']);
  for (const [b, steps] of Object.entries(blocks)) {
    assert.equal(steps.length, left.length * right.length);
    assert.equal(new Set(steps.map((s) => s.l + s.r)).size, 9);
    assert.deepEqual(steps.filter((s) => s.result === 'TRUE').map((s) => s.l + s.r).sort(), ['AX', 'AY']);
    assert.deepEqual(steps.filter((s) => s.result === 'UNKNOWN').map((s) => s.l), ['C', 'C', 'C']);
    assert.equal(Math.max(...steps.map((s) => s.pass)), Math.ceil(left.length / Number(b)));
  }
  // Tuple at a time fills the grid row by row; blocks of two go column by column inside the block.
  assert.deepEqual(blocks['1'].slice(0, 4).map((s) => s.l + s.r), ['AX', 'AY', 'AZ', 'BX']);
  assert.deepEqual(blocks['2'].slice(0, 4).map((s) => s.l + s.r), ['AX', 'BX', 'AY', 'BY']);
});

test('nested loop: recorded costs', () => {
  // Quadratic: the output is the same for both algorithms, and the gap widens with n.
  const first = nestedLoopScaling[0];
  const last = nestedLoopScaling.at(-1);
  assert.equal(last.n, 32 * first.n);
  assert.ok(last.nlMs / first.nlMs > 300, 'nested loop time should grow about n squared');
  assert.ok(last.nlMs / last.hashMs > first.nlMs / first.hashMs);
  // Blocking: same matches, passes = 64 / block, and big blocks are much faster per comparison.
  for (const b of nestedLoopBlocking) {
    assert.equal(b.passes, 64 / b.block);
    assert.equal(b.mib, 64 * b.passes);
    assert.equal(b.matches, nestedLoopBlocking[0].matches);
  }
  const b1 = nestedLoopBlocking[0];
  const b64 = nestedLoopBlocking.at(-1);
  assert.ok(b1.ms / b64.ms > 5);
  // In cache, a block of one is much cheaper than in memory; a block of 64 costs about the same.
  assert.ok(b1.ns / nestedLoopCache[0].ns > 2);
  assert.ok(Math.abs(b64.ns - nestedLoopCache.at(-1).ns) / b64.ns < 0.25);
  assert.equal(nestedLoopBand.rows, 1_000_000);
});

test('nested loop: engines agree and fall back to nested loops only without an equality', () => {
  const c = Object.fromEntries(nestedLoopEngines.map((x) => [x.name, x]));
  assert.equal(c.band.sum, nestedLoopBand.sum);
  assert.deepEqual(nestedLoopEngines.map((x) => x.rows), [10_000, 1_000_000, 49_500_000, 19_900]);
  for (const x of nestedLoopEngines) {
    const [df, duck, pg, pgi] = x.engines;
    assert.equal(df.nl, x.name !== 'equality', x.name);
    assert.equal(pg.nl, x.name !== 'equality', x.name);
    assert.ok(pgi.nl, 'with an index, PostgreSQL uses an index nested loop');
    assert.match(pgi.detail, /Index/);
    if (x.name === 'equality') assert.match(duck.op, /Hash Join/);
  }
  assert.match(c.band.engines[1].op, /Piecewise Merge Join/);
  assert.match(c['or of equalities'].engines[1].op, /Blockwise Nl Join/);
  assert.match(c.band.engines[0].detail, /NestedLoopJoinExec/);
  assert.match(c.band.engines[2].detail, /Materialize/);
  const choice = Object.fromEntries(nestedLoopChoices.map((x) => [x.label, x.plan]));
  assert.match(choice['no condition'], /CrossJoinExec/);
  assert.match(choice['equality and inequality'], /HashJoinExec.*filter=/);
});

test('index join: the traced join probes, rejects and pads as a left join should', () => {
  const ev = indexTrace.events;
  const out = ev.filter((e) => e.kind === 'emit' || e.kind === 'pad').map((e) => e.pair.join(' '));
  assert.deepEqual(out, ['O1 I3', 'O2 I1', 'O3 NULL', 'O4 NULL', 'O5 NULL']);
  // O1's seek ends on the first of the two 20s, then fetches both.
  assert.deepEqual(ev.filter((e) => e.rid === 'O1' && e.kind === 'fetch').map((e) => [e.slot, e.oid, e.pass]), [[1, 'I2', false], [2, 'I3', true]]);
  // The NULL key never probes the index; O5's index hit fails the residual.
  assert.equal(ev.filter((e) => e.rid === 'O4' && e.kind === 'seek').length, 0);
  assert.deepEqual(ev.filter((e) => e.rid === 'O5' && e.kind === 'fetch').map((e) => e.pass), [false]);
  assert.deepEqual(indexTrace.index.map((e) => e.key), [10, 20, 20, 40]);
});

test('index join: recorded crossover', () => {
  const at = (m) => indexCrossover.find((c) => c.m === m);
  assert.ok(at(1).indexMs * 1000 < at(1).hashMs, 'one key: the index is far faster');
  assert.ok(at(10_000).indexMs * 3 < at(10_000).hashMs, 'ten thousand keys: the index still wins');
  assert.ok(at(100_000).indexMs > at(100_000).hashMs, 'between 10,000 and 100,000 keys the hash join takes over');
  assert.ok(at(1_000_000).indexMs > 5 * at(1_000_000).hashMs);
  assert.ok(at(1_000_000).sortedMs * 3 < at(1_000_000).indexMs, 'sorted probes are much faster');
  // The hash join's cost barely depends on M up to 10,000 keys: it is the scan.
  assert.ok(at(10_000).hashMs < 2 * at(1).hashMs);
});

test('index join: PostgreSQL, DuckDB and DataFusion behave as the article says', () => {
  const pg = Object.fromEntries(indexPostgres.map((p) => [p.m, p]));
  assert.match(pg[10].planner, /Nested Loop/);
  assert.match(pg[1_000_000].planner, /Hash Join/);
  assert.ok(pg[10].nestedLoopMs * 100 < pg[10].hashMs);
  assert.ok(pg[1_000_000].nestedLoopMs > pg[1_000_000].hashMs);
  assert.match(pg[10_000].planner, /Hash Join/);
  assert.ok(pg[10_000].nestedLoopMs < pg[10_000].hashMs, 'the planner picked the slower plan at 10,000 keys');
  assert.match(pg[10_000].plannerLowRpc, /Nested Loop/);
  assert.match(pg[100_000].plannerLowRpc, /Hash Join/);
  assert.equal(indexPostgresDup.hits + indexPostgresDup.misses, 100_000);
  assert.equal(indexPostgresDup.misses, 100);
  assert.ok(indexPostgresDup.memoizeMs * 5 < indexPostgresDup.noMemoizeMs);
  for (const c of indexPostgresClustered) assert.ok(c.nestedLoopMs < pg[c.m].nestedLoopMs);
  const dk = Object.fromEntries(indexDuckdb.map((d) => [d.m, d]));
  assert.equal(dk[10].scan, 'Index Scan');
  assert.ok(dk[10].inList);
  assert.equal(dk[100].scan, 'Sequential Scan');
  const pq = (m, file, cfg) => indexParquet.find((p) => p.m === m && p.file === file && p.config.startsWith(cfg));
  assert.equal(pq(10, 'sorted', 'no dynamic').rowGroups, 64);
  assert.ok(pq(10, 'sorted', 'dynamic filter (default)').rowGroups <= 10);
  assert.equal(pq(10, 'random', 'dynamic filter (default)').rowGroups, 64);
  assert.ok(pq(10, 'sorted', 'dynamic filter (default)').ms * 5 < pq(10, 'sorted', 'no dynamic').ms);
  assert.ok(pq(100, 'sorted', 'dynamic filter (default)').rowGroups >= 60);
  assert.equal(pq(10, 'sorted', 'dynamic filter + pushdown').rows, indexCrossover.find((c) => c.m === 10).matches);
});
