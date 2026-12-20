import test from 'node:test';
import assert from 'node:assert/strict';

import { joinCases, joinCustomers, joinOrders } from '../../src/components/visuals/joins/join-types-data.mjs';
import {
  nestedLoopTrace, nestedLoopScaling, nestedLoopBlocking, nestedLoopCache, nestedLoopBand, nestedLoopEngines, nestedLoopChoices,
} from '../../src/components/visuals/joins/nested-loop-data.mjs';
import { wcTrace, wcRuns, wcEngines } from '../../src/components/visuals/joins/wcoj-data.mjs';
import { aoTrace, aoScale, aoDataFusion, aoEngines } from '../../src/components/visuals/joins/asof-data.mjs';
import { bdTrace, bdBand, bdSemi, bdDataFusion, bdEngines } from '../../src/components/visuals/joins/band-data.mjs';
import { joCounts, joOrders, joDataFusion, joEngines } from '../../src/components/visuals/joins/join-order-data.mjs';
import { spTrace, spRuns, spPostgres, spDuckdb } from '../../src/components/visuals/joins/spill-data.mjs';
import { rxTrace, rxRuns } from '../../src/components/visuals/joins/radix-data.mjs';
import { hyTrace, hyRuns, hyUnder, hyPostgres } from '../../src/components/visuals/joins/hybrid-data.mjs';
import { grTrace, grInMemory, grGrace, grDataFusion, grPostgres, grDuckdb } from '../../src/components/visuals/joins/grace-data.mjs';
import { skTrace, skDups, skExplode, skParts, skDataFusionParts, skPostgres } from '../../src/components/visuals/joins/skew-data.mjs';
import { naCases, naCorrelated, naMulti, naScale, naDataFusion, naDuckdb, naPostgres, naSubplan } from '../../src/components/visuals/joins/null-aware-data.mjs';
import { jtTrace, jtScale, jtDataFusion } from '../../src/components/visuals/joins/hash-join-types-data.mjs';
import { vpTrace, vpSingle, vpPipeline, vpDataFusion } from '../../src/components/visuals/joins/vectorized-probe-data.mjs';
import { layoutProbe, layoutDataFusion, layoutDuckdb } from '../../src/components/visuals/joins/cache-layout-data.mjs';
import { hashSpread, hashSpeed, hashJoinEffect, hashMulti } from '../../src/components/visuals/joins/hash-functions-data.mjs';
import { tableTrace, tableLoad, tableHashbrown } from '../../src/components/visuals/joins/hash-tables-data.mjs';
import {
  hashTrace, hashRust, hashDataFusion, hashDataFusionChoices, hashPostgres, hashDuckdb,
} from '../../src/components/visuals/joins/hash-join-data.mjs';
import {
  mergeTrace, mergeRust, mergeDataFusion, mergeDataFusionChoices, mergePostgres, mergeDuckdb,
} from '../../src/components/visuals/joins/sort-merge-data.mjs';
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

test('sort-merge: the traced merge buffers groups, reuses them and stops at NULLs', () => {
  const ev = mergeTrace.events;
  const emits = ev.filter((e) => e.kind === 'emit').map((e) => e.pair.join(''));
  assert.deepEqual(emits, ['BV', 'BW', 'CV', 'CW', 'EY', 'EZ']);
  const compares = ev.filter((e) => e.kind === 'compare');
  // At most |L| + |R| comparisons, and each one moves a cursor or opens a group.
  assert.ok(compares.length <= mergeTrace.left.length + mergeTrace.right.length);
  assert.deepEqual(compares.map((e) => e.rel), ['<', '=', '>', '<', '=']);
  // C reuses B's group without a new comparison against R.
  assert.ok(ev.some((e) => e.kind === 'reuse' && e.l === 'C' && e.group.join('') === 'VW'));
  assert.ok(ev.some((e) => e.kind === 'release' && e.key === 2));
  assert.match(ev.at(-1).reason, /NULL/);
});

test('sort-merge: recorded costs', () => {
  const r = mergeRust;
  assert.equal(r.rows, 4_194_304);
  assert.ok(r.mergeSortedMs * 2 < r.hashUnsortedMs, 'merging sorted inputs beats the hash join');
  assert.ok(r.sortCustomersMs + r.sortOrdersMs + r.mergeAfterSortMs > r.hashUnsortedMs, 'sorting first loses');
  assert.ok(r.sortOrdersMs > r.mergeAfterSortMs * 3, 'the sort, not the merge, is the cost');
  const df = (files, op) => mergeDataFusion.find((d) => d.files === files && d.op === op);
  assert.equal(df('random', 'SortMergeJoinExec').sorts, 2);
  assert.equal(df('sorted', 'SortMergeJoinExec').sorts, 0);
  assert.ok(df('random', 'SortMergeJoinExec').ms > 2 * df('sorted', 'SortMergeJoinExec').ms);
  const smjChoice = mergeDataFusionChoices.filter((c) => c.join === 'SortMergeJoinExec');
  assert.deepEqual(smjChoice.map((c) => [c.partitions, c.preferHash]), [[2, false]]);
});

test('sort-merge: PostgreSQL and DuckDB plans', () => {
  const pg = (state, label) => mergePostgres.find((p) => p.state === state && p.label === label);
  const forced = pg('no index on orders', 'merge join');
  assert.match(forced.join, /Merge Join/);
  assert.equal(forced.sort.where, 'Disk');
  assert.ok(forced.materialize, 'a spilling inner sort gets a Materialize node');
  const big = pg('no index on orders', 'merge join, work_mem 1GB');
  assert.equal(big.sort.where, 'Memory');
  assert.ok(!big.materialize);
  assert.match(pg('no index on orders', 'planner').join, /Hash Join/);
  const idx = pg('index on orders', 'merge join');
  const clustered = pg('index on orders, both tables clustered', 'merge join');
  assert.equal(idx.sort, null);
  assert.ok(clustered.ms * 3 < idx.ms, 'CLUSTER makes the index-ordered merge sequential');
  assert.ok(clustered.ms < pg('index on orders, both tables clustered', 'hash join').ms);
  for (const d of mergeDuckdb) assert.equal(d.join, 'Hash Join');
  assert.ok(mergeDuckdb[1].ms < mergeDuckdb[0].ms);
});

test('hash join: the traced build chains rows per bucket and the probe compares keys', () => {
  const ev = hashTrace.events;
  const inserts = ev.filter((e) => e.kind === 'insert');
  assert.deepEqual(inserts.map((e) => [e.row, e.bucket, e.next]), [['c1', 2, null], ['c2', 2, 'c1'], ['c3', 2, 'c2'], ['c5', 1, null]]);
  assert.deepEqual(ev.filter((e) => e.kind === 'skip').map((e) => e.row), ['c4', 'o5']);
  // o4 shares c5's bucket but not its key; o1 walks c3, c2, c1 and matches two of them.
  assert.ok(ev.some((e) => e.row === 'o4' && e.kind === 'mismatch' && e.build === 'c5'));
  assert.deepEqual(ev.filter((e) => e.row === 'o1' && (e.kind === 'match' || e.kind === 'mismatch')).map((e) => e.kind), ['match', 'mismatch', 'match']);
  assert.equal(ev.filter((e) => e.kind === 'match' || e.kind === 'mismatch').length, 8);
});

test('hash join: building on the smaller side wins in Rust, DataFusion, PostgreSQL and DuckDB', () => {
  const [small, large] = hashRust.sides;
  assert.equal(small.build, 'customers');
  assert.equal(small.tableBytes * 4, large.tableBytes);
  assert.ok(small.buildMs + small.probeMs < (large.buildMs + large.probeMs) / 1.5);
  assert.ok(small.firstMs * 3 < large.firstMs);
  const [dfSmall, dfLarge] = hashDataFusion.filter((d) => d.table === 'hash table');
  assert.deepEqual(hashDataFusion.map((d) => d.arrayMaps), [0, 0, 1, 1]);
  assert.equal(dfSmall.buildRows, 1_048_576);
  assert.ok(dfSmall.buildMem * 3 < dfLarge.buildMem);
  assert.ok(dfSmall.ms * 2 < dfLarge.ms);
  for (const c of hashDataFusionChoices) assert.equal(c.build, 'customers');
  for (const p of hashPostgres) assert.equal(p.build, 'customers');
  for (const d of hashDuckdb) assert.equal(d.build, 'customers');
  const pg = (wm) => hashPostgres.filter((p) => p.workMem === wm);
  assert.ok(pg('4MB').every((p) => p.batches > 1));
  assert.ok(pg('256MB').every((p) => p.batches === 1));
  assert.ok(Math.max(...pg('4MB').map((p) => p.ms)) < Math.min(...pg('256MB').map((p) => p.ms)), 'the batched join was faster here');
});

test('hash tables: the traced layouts and lookups', () => {
  const t = tableTrace.tables;
  assert.deepEqual(t.chained[2], ['r5', 'r4', 'r2', 'r1']);
  assert.deepEqual(t.linear.map((s) => s.join('')), ['', '', 'r1', 'r2', 'r3', 'r4', 'r5', 'r6']);
  assert.deepEqual(t.linchain[2], ['r5', 'r1']);
  const look = (layout, key) => tableTrace.lookups.find((l) => l.layout === layout && l.key === key);
  assert.equal(look('linear', 10).inspects.length, 6, 'duplicates force a linear-probing lookup to the empty slot');
  assert.deepEqual(look('linear', 10).finds.sort(), ['r1', 'r5']);
  assert.equal(look('chained', 5).inspects.length, 0);
  assert.equal(look('linear', 5).inspects.length, 3);
  assert.deepEqual(look('linchain', 10).slots, [2]);
});

test('hash tables: measured counts follow Knuth, and linear probing misses blow up with load', () => {
  for (const l of tableLoad) {
    const a = l.pct / 100;
    if (l.layout === 'chained') {
      assert.ok(Math.abs(l.hitInspected - (1 + a)) < 0.01, 'a whole-chain hit sees 1 + α entries');
      assert.ok(Math.abs(l.firstInspected - (1 + a / 2)) < 0.01);
      assert.ok(Math.abs(l.missInspected - a) < 0.01);
    } else {
      assert.ok(Math.abs(l.firstInspected - 0.5 * (1 + 1 / (1 - a))) < 0.1);
      assert.ok(l.hitInspected > l.missInspected, 'a join-correct hit walks at least as far as a miss');
      const miss = 0.5 * (1 + 1 / ((1 - a) * (1 - a))) - 1;
      assert.ok(Math.abs(l.missInspected - miss) / miss < 0.05);
    }
  }
  const at = (pct, layout) => tableLoad.find((l) => l.pct === pct && l.layout === layout);
  assert.ok(at(25, 'linear').firstNs < at(25, 'chained').firstNs, 'fewer dependent reads per hit');
  for (const p of [25, 50, 75, 90, 95]) assert.ok(at(p, 'chained').hitNs < at(p, 'linear').hitNs, `join-correct hits favour chaining at ${p}%`);
  assert.ok(at(95, 'linear').missNs > 10 * at(25, 'linear').missNs);
  assert.ok(at(95, 'chained').missNs < 4 * at(25, 'chained').missNs);
  assert.ok(tableHashbrown.n / tableHashbrown.capacity <= 0.875);
});

test('hash functions: low bits of structured keys collapse, mixing hashes look random', () => {
  const get = (shape, fn) => hashSpread.find((s) => s.shape === shape && s.fn.startsWith(fn));
  for (const s of hashSpread) assert.equal(s.hist.reduce((a, b) => a + b, 0), 65536);
  assert.equal(get('multiples of 1024', 'identity').fullest, 1024);
  assert.equal(get('multiples of 1024', 'multiplicative, low').fullest, 1024);
  assert.equal(get('midnight timestamps', 'identity').fullest, 128);
  assert.equal(get('sequential', 'identity').compared, 1);
  assert.ok(get('multiples of 1024', 'multiplicative, high').compared < 2);
  for (const fn of ['DuckDB MurmurHash64', 'PostgreSQL hashint8', 'DuckDB hash()', 'SipHash']) {
    for (const shape of ['sequential', 'multiples of 1024', 'midnight timestamps']) {
      const r = get(shape, fn);
      assert.ok(Math.abs(r.emptyPct - 36.8) < 1, `${fn} ${shape}`);
    }
  }
  // DuckDB's SQL hash() and our port of its MurmurHash64 agree on the distribution.
  for (const shape of ['sequential', 'multiples of 1024', 'midnight timestamps']) {
    assert.deepEqual(get(shape, 'DuckDB hash()').hist, get(shape, 'DuckDB MurmurHash64').hist);
  }
});

test('hash functions: speed, the join, and two-column keys', () => {
  const ns = (kind, fn) => hashSpeed.find((s) => s.kind === kind && s.fn.startsWith(fn)).ns;
  assert.ok(ns('int', 'SipHash') > 5 * ns('int', 'foldhash'));
  assert.ok(ns('string', 'FNV-1a') > 2 * ns('string', 'foldhash'));
  const [bad, fib, fold] = hashJoinEffect;
  assert.equal(bad.bucketsUsed, 1024);
  assert.equal(bad.compared, 256);
  assert.ok(bad.ms > 100 * fold.ms);
  assert.equal(fib.compared, 1);
  const m = Object.fromEntries(hashMulti.map((x) => [x.shape.split(':')[0], x]));
  assert.equal(m['(a, a)'].xor, 1);
  assert.ok(m['(a, b) and (b, a)'].xor <= 32768);
  for (const x of hashMulti) assert.equal(x.datafusion, 65536);
});

test('cache layout: probe cost rises with table size, least for the one-line layout', () => {
  const first = layoutProbe[0];
  const last = layoutProbe.at(-1);
  assert.equal(first.n, 1024);
  assert.equal(last.n, 16_777_216);
  for (const k of ['columnarNs', 'rowNs', 'inlineNs']) assert.ok(last[k] > 3 * first[k], k);
  // Small tables: within 2x of each other. Large tables: ordered by cache lines per probe.
  assert.ok(Math.max(first.columnarNs, first.rowNs, first.inlineNs) < 2 * Math.min(first.columnarNs, first.rowNs, first.inlineNs));
  assert.ok(last.columnarNs > last.rowNs && last.rowNs > last.inlineNs);
  assert.ok(last.columnarNs > 2 * last.inlineNs);
  assert.equal(last.columnarBytes, 24 * 16_777_216);
  assert.ok(layoutDataFusion.at(-1).ns > 5 * layoutDataFusion[0].ns);
  assert.ok(layoutDuckdb.at(-1).ns > 5 * layoutDuckdb[0].ns);
});

test('vectorized probe: the traced batch and the measurements', () => {
  const st = Object.fromEntries(vpTrace.stages.map((s) => [s.stage, s.cells]));
  assert.deepEqual(st.lookup.map((c, i) => (c === '-' ? i : null)).filter((x) => x !== null), [1, 4]);
  assert.deepEqual(st.matches, ['5:b4', '6:b5', '0:b1', '2:b2', '3:b0']);
  const one = (build, how, batch) => vpSingle.find((s) => s.build === build && s.how === how && s.batch === batch).ns;
  for (const b of [16384, 4194304]) {
    assert.ok(one(b, 'interpreted, row at a time', 1) > 1.3 * one(b, 'compiled, row at a time', 1));
    assert.ok(one(b, 'batch at a time', 1024) > one(b, 'compiled, row at a time', 1), 'one tight probe: the CPU already overlaps misses');
  }
  for (const s of vpSingle) assert.equal(s.matches, 2097152);
  const row = vpPipeline.find((p) => p.how.startsWith('compiled')).ns;
  const batch = vpPipeline.find((p) => p.how === 'batch at a time' && p.batch === 1024).ns;
  assert.ok(row > 1.25 * batch, 'three dependent probes per row: batching wins');
  assert.ok(vpDataFusion[0].ns > vpDataFusion[1].ns);
});

test('outer, semi and anti in a hash join: traced results, scale counts, DataFusion choices', () => {
  const r = jtTrace.results;
  assert.deepEqual(r['probe-side semi'], ['o1 NULL', 'o3 NULL', 'o4 NULL']);
  assert.deepEqual(r['probe-side anti'], ['o2 NULL', 'o5 NULL']);
  assert.deepEqual(r['build-side semi'], ['NULL c1', 'NULL c2', 'NULL c3']);
  assert.deepEqual(r['build-side anti'], ['NULL c4', 'NULL c5']);
  assert.equal(r['probe-side outer'].length, r.inner.length + 2);
  assert.equal(r['build-side outer'].length, r.inner.length + 2);
  const semi = jtTrace.trace['probe-side semi'].join('\n');
  assert.match(semi, /o1 matches c3: stop walking the chain/);
  assert.ok(!/o1 matches c2/.test(semi), 'semi stops at the first match');
  assert.match(jtTrace.trace['build-side semi'].at(-4) + jtTrace.trace['build-side semi'].join('\n'), /scan the visited bitmap/);
  const rows = Object.fromEntries(jtScale.map((s) => [s.kind, s.rows]));
  assert.equal(rows['probe-side semi'], rows.inner);
  assert.equal(rows['probe-side semi'] + rows['probe-side anti'], 4194304);
  assert.equal(rows['build-side semi'] + rows['build-side anti'], 1048576);
  assert.equal(rows['build-side outer'], rows.inner + rows['build-side anti']);
  assert.equal(rows['probe-side outer'], rows.inner + rows['probe-side anti']);
  for (const d of jtDataFusion) {
    assert.equal(d.build, 'customers');
    assert.equal(d.arrayMaps, d.table === 'default' ? 1 : 0);
  }
  const byQuery = Object.fromEntries(jtDataFusion.filter((d) => d.table === 'hash table').map((d) => [d.query, d.joinType]));
  assert.equal(byQuery['orders WHERE EXISTS customer'], 'RightSemi');
  assert.equal(byQuery['customers WHERE EXISTS order'], 'LeftSemi');
  for (const k of ['Inner', 'RightSemi', 'LeftAnti']) {
    const ms = (t) => jtDataFusion.find((d) => d.joinType === k && d.table === t).ms;
    assert.ok(ms('hash table') > 2 * ms('default'), 'perfect hash join on dense ids');
  }
});

test('null-aware anti join: the four cases, scopes, tuples, and what NULLs cost', () => {
  const c = Object.fromEntries(naCases.map((x) => [x.case, x]));
  assert.deepEqual(c['{2, 3}'].notIn, ['l1']);
  assert.deepEqual(c['{2, 3}'].notExists, ['l1', 'l3']);
  assert.deepEqual(c['{2, NULL}'].notIn, []);
  assert.deepEqual(c['{NULL}'].notIn, []);
  assert.deepEqual(c['{}'].notIn, ['l1', 'l2', 'l3']);
  for (const x of naCases) {
    assert.equal(Object.keys(x.engines).length, 2);
    for (const e of Object.values(x.engines)) assert.deepEqual(e['NOT IN'], x.notIn);
    assert.match(x.datafusion['NOT IN'].plan, /null_aware/);
    assert.doesNotMatch(x.datafusion['NOT EXISTS'].plan, /null_aware/);
  }
  assert.match(c['{2, NULL}'].trace['build on R'].at(-1), /stop without reading L/);
  assert.match(c['{2, NULL}'].trace['build on L'].join('\n'), /stop reading R/);
  assert.deepEqual(naCorrelated.rows.filter((r) => r.action === 'emit').map((r) => r.row), ['(A, 1)', '(C, 5)', '(C, NULL)']);
  assert.deepEqual(naMulti.rows.filter((r) => r.tv === 'TRUE').map((r) => r.row), ['(1, NULL)', '(4, 4)']);
  const s = Object.fromEntries(naScale.map((x) => [x.label, x]));
  assert.ok(s['NOT IN, build on R, R has a NULL'].ms * 5 < s['NOT IN, build on R'].ms, 'early exit');
  assert.ok(s['NOT IN, build on R'].ms < 1.3 * s['NOT EXISTS (plain anti join)'].ms, 'null-awareness is cheap');
  const d = Object.fromEntries(naDataFusion.map((x) => [x.label, x]));
  assert.equal(d['NOT IN, both columns NOT NULL'].plan, 'HashJoinExec RightAnti');
  assert.equal(d['NOT IN'].plan, 'HashJoinExec RightAnti, null_aware');
  assert.equal(d['NOT IN, R has a NULL'].probeRows, 4194304, 'DataFusion still reads the outer table');
  assert.ok(d['correlated NOT IN'].ms > 5 * d['correlated NOT EXISTS, R has a NULL'].ms);
  assert.ok(d['correlated NOT IN, no NULL in L, R has a NULL'].ms < 2 * d['correlated NOT EXISTS, R has a NULL'].ms);
  assert.ok(naDuckdb.find((x) => x.label === 'NOT IN').plan.includes('MARK'));
  assert.ok(naPostgres.filter((p) => p.workMem === '4MB' && p.label.startsWith('NOT IN')).every((p) => p.notRun));
  const sub = (n, l) => naSubplan.find((x) => x.n === n && x.label === l);
  assert.equal(sub(16384, 'NOT IN').plan, 'NOT (SubPlan)');
  assert.ok(sub(16384, 'NOT IN').ms > 3 * sub(8192, 'NOT IN').ms, 'quadratic');
});

test('duplicate keys and skew: mid-chain resume, duplicates, explosion, partitions', () => {
  assert.ok(skTrace.lines.some((l) => /remember \(p3, at c1\)/.test(l)));
  assert.deepEqual(skTrace.datafusion, [4, 4, 1]);
  const d = Object.fromEntries(skDups.map((x) => [x.d, x]));
  assert.ok(d[65536].linearBuild > 50 * d[1].linearBuild, 'quadratic build');
  assert.ok(d[65536].linearMiss > 50 * d[1].linearMiss);
  assert.ok(d[65536].chainedMiss < 1.3 * d[1].chainedMiss, 'chained table does not notice');
  assert.ok(d[65536].chainedBuild < 1.5 * d[1].chainedBuild);
  const [mat, cap, df] = skExplode;
  assert.equal(mat.biggest, 16777216);
  assert.equal(cap.biggest, 8192);
  assert.equal(df.biggest, 8192);
  for (const e of skExplode) assert.equal(e.rows, 4096 * 4096);
  const p = (how, hot) => skParts.find((x) => x.how === how && x.hot === hot).ratio;
  assert.ok(Math.abs(p('hash', 0.3) - (0.3 + 0.7 / 8) * 8) < 0.05);
  assert.ok(p('salted', 0.3) < 1.01);
  const m = Object.fromEntries(skDataFusionParts.map((x) => [x.mode, x.ratio]));
  assert.ok(m.Partitioned > 3 && m.CollectLeft < 1.01);
  const [withStats, without] = skPostgres.runs;
  assert.equal(withStats.batches, without.batches);
  assert.ok(withStats.tempWritten < without.tempWritten);
});

test('grace hash join: traced partitions, the cache effect, and engines under a memory limit', () => {
  assert.match(grTrace.result, /agree$/);
  assert.equal(grTrace.lines.filter((l) => l.startsWith('partition |')).length, 16);
  for (const g of grGrace) {
    assert.equal(g.writtenMiB, 320);
    assert.ok(g.largestTableMiB < (grInMemory.tableMiB / g.partitions) * 1.25);
  }
  const g64 = grGrace.find((g) => g.partitions === 64);
  assert.ok(g64.partitionMs + g64.joinMs < grInMemory.ms, 'partitioned beats one big table');
  const g1024 = grGrace.find((g) => g.partitions === 1024);
  assert.ok(g1024.partitionMs > g64.partitionMs, 'more streams cost more to write');
  assert.equal(grDataFusion[0].outcome.startsWith('rows'), true);
  assert.match(grDataFusion[1].outcome, /Resources exhausted/);
  const smj = grDataFusion.filter((d) => d.join === 'SortMergeJoinExec');
  assert.ok(smj.length === 2 && smj.every((d) => d.outcome.startsWith('rows') && d.spills[0] > 0));
  assert.ok(grDataFusion.find((d) => d.label === 'hash join, 128 MiB limit').outcome.startsWith('rows'));
  const one = grPostgres.find((p) => p.batches === 1);
  const many = grPostgres.find((p) => p.batches === 32);
  assert.ok(many.ms < one.ms && many.tempWritten > 0 && one.tempWritten === 0);
  for (const d of grDuckdb) assert.equal(d.rows, grDuckdb[0].rows);
});

test('hybrid hash join: resident partitions, bytes written, dynamic destaging, PostgreSQL batches', () => {
  assert.match(hyTrace.result, /written 128 bytes \| agree$/);
  assert.equal(hyTrace.lines.filter((l) => /joined at once/.test(l)).length, 4);
  const st = hyRuns.filter((r) => r.plan === 'static');
  for (let i = 1; i < st.length; i++) {
    assert.ok(st[i].resident >= st[i - 1].resident);
    assert.ok(st[i].writtenMiB <= st[i - 1].writtenMiB);
  }
  assert.equal(st.at(-1).writtenMiB, 0);
  for (const d of hyRuns.filter((r) => r.plan === 'dynamic')) {
    const s = st.find((x) => x.budget === d.budget);
    assert.equal(d.resident, s.resident);
    assert.equal(d.writtenMiB, s.writtenMiB);
    assert.ok(d.peakMiB <= d.budget + 0.01);
  }
  assert.ok(hyUnder.peakMiB > 3 * hyUnder.budget);
  const [two, many] = hyPostgres.batch0;
  assert.ok(Math.abs(two.tempWritten / many.tempWritten - 0.5) < 0.02, 'batch 0 is half with two batches');
  assert.ok(hyPostgres.under.batches > hyPostgres.under.originally);
});

test('radix-partitioned hash join: count and scatter, and where partitioning pays', () => {
  assert.ok(rxTrace.lines.includes('histogram | [1, 2, 1, 4]'));
  assert.ok(rxTrace.lines.includes('offsets | [0, 1, 3, 4]'));
  assert.match(rxTrace.result, /r3 r2 r5 r8 r1 r4 r6 r7/);
  const one = rxRuns.find((r) => r.partitions === 1);
  const r = (p, passes = 1) => rxRuns.find((x) => x.partitions === p && x.passes === passes);
  assert.ok(r(256).joinMs * 3 < one.joinMs, 'cache-sized tables');
  assert.ok(r(256).total < 0.75 * one.total);
  assert.ok(r(16384).partitionMs > 1.2 * r(256).partitionMs, 'fan-out costs');
  for (const x of rxRuns) assert.ok(x.largestTableMiB <= one.largestTableMiB);
});

test('spilling hash join: partition again, swap sides, chunk; and engines with a hot key', () => {
  const steps = spTrace.lines.filter((l) => l.startsWith('all'));
  assert.ok(steps.some((l) => /^all\.\d+: .*partition both sides again/.test(l)), 'recursive partitioning');
  assert.ok(steps.some((l) => /swap sides/.test(l)));
  assert.ok(steps.some((l) => /join 2 chunks/.test(l)));
  assert.match(spTrace.result, /agrees with a nested loop/);
  const [uni, hot, shallow] = spRuns;
  assert.equal(uni.reversed + uni.chunked, 0);
  assert.equal(hot.reversed, 1);
  assert.ok(shallow.chunked === 1 && shallow.probeReread > 0);
  assert.equal(hot.rows, shallow.rows);
  for (const r of spRuns) assert.ok(r.largestTable <= 262144);
  assert.match(spPostgres.find((p) => p.label.startsWith('one key')).builds, /probe input/);
  assert.match(spPostgres.find((p) => p.label === 'uniform').builds, /build input/);
  assert.equal(spDuckdb.length, 4);
});

test('join ordering: plan-space counts, every order of a star query, and who reorders', () => {
  assert.equal(joCounts.find((c) => c.tables === 8).bushy, '17297280');
  assert.equal(joOrders.length, 12);
  assert.equal(new Set(joOrders.map((o) => o.sizes.at(-1))).size, 1, 'same answer');
  const ms = (o) => joOrders.find((x) => x.order === o).ms;
  assert.ok(ms('c fact b a') > 2.5 * ms('fact a b c'));
  const df = Object.fromEntries(joDataFusion.map((d) => [d.label, d]));
  assert.equal(df['written fact, c, b, a'].joins, 'c then b then a', 'DataFusion follows the text');
  assert.ok(df['written fact, c, b, a'].ms > 2 * df['written fact, a, b, c'].ms);
  for (const e of joEngines) {
    const reorders = /default/.test(e.label);
    assert.equal(e.joins, reorders ? 'a then b then c' : 'c then b then a');
  }
});

test('band and inequality joins: sliding window, piecewise merge, and engines', () => {
  assert.match(bdTrace.result, /pairs 9 \| agrees/);
  assert.equal(bdTrace.lines.length, 6);
  const b32 = bdBand.find((r) => r.rows === 32768);
  assert.ok(b32.nestedMs > 100 * b32.fastMs);
  const s32 = bdSemi.find((r) => r.rows === 32768);
  assert.ok(s32.result > 0.45 * 32768 && s32.result < 0.55 * 32768);
  const df = (q, n, p) => bdDataFusion.find((d) => d.query === q && d.rows === n && (p === undefined || d.pwmj === p));
  assert.equal(df('band', 32768).op, 'NestedLoopJoinExec');
  assert.equal(df('semi', 32768, 'enabled').op, 'PiecewiseMergeJoinExec');
  assert.ok(df('semi', 32768, 'disabled').ms > 100 * df('semi', 32768, 'enabled').ms);
  assert.ok(bdEngines.filter((e) => e.engine.startsWith('Duck') && e.query === 'band').every((e) => e.op === 'IE Join'));
});

test('as-of joins: the merge, hash and search, and dedicated operators against the rewrite', () => {
  assert.match(aoTrace.result, /matched 5 \| price sum 418/);
  assert.ok(aoTrace.lines.some((l) => /^t4 .*NULL$/.test(l)));
  const big = aoScale.find((s) => s.rows === 4194304);
  assert.ok(big.mergeMs < big.searchMs, 'sequential beats random at scale');
  const small = aoScale.find((s) => s.rows === 65536);
  assert.ok(small.scanMs > 10 * small.mergeMs);
  const df = (l, n) => aoDataFusion.find((d) => d.label === l && d.rows === n);
  assert.equal(df('ASOF JOIN', 65536).op, 'AsOfJoinExec');
  assert.ok(df('rewrite', 65536).ms > 20 * df('ASOF JOIN', 65536).ms);
  const duck = aoEngines.filter((e) => e.engine.startsWith('Duck'));
  assert.ok(duck.find((e) => e.label === 'rewrite').ms > 10 * duck.find((e) => e.label === 'ASOF JOIN' && e.rows === 65536).ms);
});

test('worst-case optimal joins: triangles by generic join against binary plans', () => {
  assert.match(wcTrace.result, /triangles 2 \| binary plan wedges 6/);
  assert.equal(wcTrace.lines.length, 7);
  const [rnd, hub] = wcRuns;
  assert.ok(hub.wedges > 5 * rnd.wedges);
  assert.ok(hub.genericWork < 1.2 * rnd.genericWork, 'the generic join does not notice the hubs');
  assert.ok(hub.binaryMs > 10 * hub.genericMs);
  assert.ok(hub.dataFusionMs > 4 * rnd.dataFusionMs);
  assert.equal(wcEngines.length, 4);
});
