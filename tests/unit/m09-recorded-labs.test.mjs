import test from 'node:test';
import assert from 'node:assert/strict';

function complete(cases, size) {
  assert.equal(cases.length, size);
  assert.equal(new Set(cases.map(c => c.name)).size, size);
  for (const c of cases) {
    for (const key of ['name', 'sql', 'before', 'after', 'physical', 'full', 'result']) {
      assert.ok(c[key].trim(), c.name + ' ' + key);
    }
  }
}

import { cases as states } from '../../src/components/visuals/aggregation/states-data.mjs';

test('Partial averages carry weights and exact medians carry lists', () => {
  complete(states, 5);
  for (const c of states) {
    assert.match(c.physical, /mode=Final[\s\S]*mode=Partial/);
    assert.equal(c.full.match(/percentile_cont/g).length, 2);
  }
  const [uneven, separated, crossed, missing, allNull] = states;
  assert.match(uneven.full, /avg\(sales.x\)\[count\] = 3\navg\(sales.x\)\[sum\] = 36.0/);
  assert.ok(uneven.full.includes('[8.0, 8.0, 20.0]'));
  assert.ok(uneven.result.includes('| 4 | 38    | 9.5  | 8.0 |'));
  assert.ok(separated.result.includes('| 6.5 |'));
  assert.ok(crossed.result.includes('| 10.5 |'));
  assert.ok(missing.full.includes('avg(sales.x)[count] = NULL'));
  assert.ok(missing.result.includes('| 2 | 4     | 2.0  | 2.0 |'));
  assert.match(allNull.result, /\| 0 \| +\| +\| +\|/);
});

import { cases as whole } from '../../src/components/visuals/aggregation/whole-data.mjs';

test('Ungrouped partials emit a row even for an empty partition', () => {
  complete(whole, 7);
  const [serial, parallel, nulls, empty, filtered, having, grouped] = whole;
  assert.equal(serial.result, parallel.result);
  assert.match(serial.physical, /mode=Single/);
  assert.ok(parallel.full.includes('[[2, 1], [2], []]'));
  assert.match(nulls.result, /\| 1 +\| 0 +\| +\|/);
  assert.ok(empty.full.includes('FilterExec: 0 rows [[], [], []]\nAggregateExec: 3 rows [[1], [1], [1]]'));
  assert.match(empty.result, /\| 0 +\| 0 +\| +\|/);
  assert.match(filtered.result, /\| 5 +\| 0 +\| +\|/);
  assert.match(having.full, /AggregateExec: 1 row .*\nFilterExec: 0 rows/);
  assert.equal(having.result, 'No rows');
  assert.equal(grouped.result, having.result);
  assert.match(grouped.full, /AggregateExec: 0 rows/);
});

import { cases as groups } from '../../src/components/visuals/aggregation/hash-groups-data.mjs';

test('Dense IDs follow encounter order while SQL results follow keys', () => {
  complete(groups, 4);
  const [first, reversed, positive, where] = groups;
  assert.equal(first.result, reversed.result);
  assert.ok(first.full.includes('Group IDs: [0, 1, 0, 2]'));
  assert.ok(first.full.includes('Group IDs: [2, 0, 1, 3]'));
  assert.ok(first.full.includes('Sums: 0 5 NULL'));
  assert.ok(reversed.full.includes('Group IDs: [1, 2, 1, 0]'));
  assert.ok(positive.full.includes('Sums: 12 5 3 NULL'));
  assert.match(positive.result, /\| 7 +\| 1 \| +\|/);
  assert.doesNotMatch(where.result, /\| 7 +\|/);
  assert.match(where.physical, /FilterExec/);
});

import { cases as runs } from '../../src/components/visuals/aggregation/runs-data.mjs';

test('Declared order changes completed groups and a false guarantee splits them', () => {
  complete(runs, 5);
  const [unknown, full, prefix, control, invalid] = runs;
  for (const c of [full, prefix, control]) assert.equal(c.result, unknown.result);
  assert.match(unknown.physical, /SortExec/);
  assert.doesNotMatch(full.physical, /SortExec/);
  assert.match(full.physical, /group_clustering_mode=Full/);
  assert.ok(full.full.includes('Output 0: (1,1)\nOutput 1: (1,2)'));
  assert.ok(prefix.full.includes('Clustering: Partial([0])'));
  assert.match(prefix.physical, /SortExec/);
  assert.equal((invalid.result.match(/\| 1 +\| 1 +\| 1 \|/g) ?? []).length, 2);
  assert.notEqual(invalid.result, control.result);
});

import { cases as phases } from '../../src/components/visuals/aggregation/phases-data.mjs';

test('Local overlap determines the partial row count for fixed input', () => {
  complete(phases, 5);
  for (const [i, c] of phases.entries()) {
    assert.equal(c.result, phases[0].result);
    if (i === 4) {
      assert.match(c.full, /Single rows: 4/);
      assert.doesNotMatch(c.physical, /RepartitionExec/);
    } else {
      assert.match(c.full, /FinalPartitioned rows: 4/);
      assert.ok(c.full.includes('Partial rows: ' + [4, 8, 12, 8][i] + '\n'));
      assert.match(c.physical, /mode=FinalPartitioned[\s\S]*RepartitionExec[\s\S]*mode=Partial/);
    }
  }
  assert.ok(phases[1].full.includes('P0: 1 | 2 | 10.0'));
  assert.ok(phases[1].full.includes('P1: 1 | 1 | 20.0'));
  assert.ok(phases[2].full.includes('P1: 2 | NULL | NULL'));
});

import { cases as scatter } from '../../src/components/visuals/aggregation/scatter-data.mjs';

test('Masked and compact updates agree even for duplicate destinations and unknown flags', () => {
  complete(scatter, 5);
  for (const c of scatter) {
    assert.equal(c.full.match(/Masked sums: (.+)/)[1], c.full.match(/Compact sums: (.+)/)[1]);
    assert.ok(c.full.includes('Batch 1: 4 groups'));
  }
  assert.ok(scatter[0].full.includes('Selected IDs: [0, 0]\nSelected amounts: [5, 7]'));
  assert.ok(scatter[0].full.includes('Selected IDs: [2, 1]\nSelected amounts: [NULL, 4]'));
  assert.ok(scatter[0].full.includes('[12, 4, NULL, NULL]'));
  assert.equal(scatter[2].result, scatter[3].result);
  assert.ok(scatter[4].full.includes('[0, NULL, NULL, NULL]'));
});

import { cases as layout } from '../../src/components/visuals/aggregation/layout-data.mjs';

test('Group storage, accumulator capacity and string scratch space can grow separately', () => {
  complete(layout, 5);
  const table = layout.map(c => c.full.split('SUM bytes\n')[1].split('\n')
    .map(line => line.split('|').map(Number)));
  for (const rows of table) assert.equal(rows.length, 10);
  assert.deepEqual(table[0][3], [129, 129, 6520, 2112]);
  assert.deepEqual(table[0][5], [225, 225, 10872, 2112]);
  assert.deepEqual(table[1].at(-1), [1024, 512, 50360, 4160]);
  assert.deepEqual(table[2].at(-1), [1024, 512, 107704, 4160]);
  assert.deepEqual(table[3].at(-1), [1024, 8, 20984, 128]);
  assert.deepEqual(table[4].at(-1), [1024, 8, 16952, 128]);
  assert.equal(layout[3].result, layout[4].result);
});

import { cases as domain } from '../../src/components/visuals/aggregation/domain-data.mjs';

test('Changing the domain can change the DuckDB operator without changing group count', () => {
  complete(domain, 5);
  for (const [i, c] of domain.entries()) {
    assert.match(c.physical, /gby=\[desk@0 as desk\]/);
    assert.equal(c.full.includes('Perfect Hash Group By'), i < 2);
    assert.match(c.full, /Hash Group By/);
    assert.ok(c.full.includes('Desk range: 0 through ' + [7, 4093, 4094, 7000000, 4095][i] + '\n'));
    assert.ok(c.full.includes('Key storage: ' + (i === 4 ? 172152 : 5496) + ' bytes'));
    assert.match(c.result, i === 4 ? /4096 +\| 1 +\| 1 +\| 4096/ : /8 +\| 512 +\| 512 +\| 4096/);
  }
});

import { cases as overflow } from '../../src/components/visuals/aggregation/overflow-data.mjs';

test('Ledger order changes the spilled rows even with the same pool, plan and balances', () => {
  complete(overflow, 4);
  assert.match(overflow[0].result, /262144 +\| 3 +\| 3 +\| 786432/);
  for (const c of overflow) {
    assert.equal(c.result, overflow[0].result);
    assert.equal(c.physical, overflow[0].physical);
    assert.match(c.full, /Input rows: 524288\nOutput rows: 262144/);
  }
  assert.deepEqual(overflow.map(c => c.full.match(/\d+/g).map(Number).slice(-3)), [
    [0, 0, 0], [4, 524288, 8487808], [2, 262144, 4244096], [8, 524288, 8488704],
  ]);
  for (const c of overflow.slice(1, 3)) assert.match(c.full, /Pool: 8 MiB/);
});

import { cases as receipts } from '../../src/components/visuals/aggregation/receipts-data.mjs';

test('Distinct buyers, ordinary copies and distinct items need different keys', () => {
  complete(receipts, 7);
  const [buyers, pairs, star, mixed, both, triples, cast] = receipts;
  assert.match(buyers.before, /DISTINCT sales.buyer/);
  assert.match(buyers.after, /count\(alias1\)[\s\S]*sales.shop, sales.buyer AS alias1/);
  assert.equal(buyers.result, pairs.result);
  assert.match(pairs.result, /2 +\| 0 +\|/);
  assert.match(star.result, /2 +\| 1 +\|/);
  assert.match(mixed.after, /DISTINCT sales.buyer/);
  assert.equal(mixed.result, cast.result);
  assert.match(cast.after, /sum\(alias2\)[\s\S]*Float64[\s\S]*count\(Int64\(1\)\) AS alias2/);
  assert.match(both.result, /1 +\| 2 +\| 2 +\| 5/);
  assert.match(triples.result, /1 +\| 3 +\| 4 +\| 4/);
});

import { cases as visitors } from '../../src/components/visuals/aggregation/visitors-data.mjs';

test('DataFusion HLL partials merge byte-for-byte, including overlapping visitor ranges', () => {
  complete(visitors, 5);
  for (const [i, c] of visitors.entries()) {
    assert.match(c.physical, /mode=Final[\s\S]*mode=Partial/);
    assert.match(c.full, /Bytes per sketch: 16384/);
    assert.match(c.full, /Every register matches one pass: true/);
    assert.match(c.result, new RegExp('\\| ' + [1, 384, 49777, 74819, 99917][i] + ' +\\|$','m'));
    const sample = c.full.split('Register | A | B | Union\n')[1].split('\nEvery')[0];
    for (const line of sample.split('\n')) {
      const [, a, b, union] = line.split('|').map(Number);
      assert.equal(union, Math.max(a, b));
    }
  }
  assert.match(visitors[0].full, /8697 \| 1 \| 1 \| 1/);
  assert.match(visitors[1].full, /Union: 380 occupied/);
  assert.match(visitors[3].full, /6 \| 5 \| 2 \| 5/);
});

import { cases as latency } from '../../src/components/visuals/aggregation/latency-data.mjs';

test('The same insertion rank can conceal different millisecond errors', () => {
  complete(latency, 5);
  for (const [i, c] of latency.entries()) {
    assert.ok(c.full.includes('Sorted index 9900: ' + (i < 2 ? 10 : 1010) + ' ms'));
    const estimate = c.full.match(/Estimate: (\S+) ms/)[1];
    assert.ok(c.result.includes('| ' + estimate));
    if (i >= 2) assert.match(c.full, /Rows below estimate: 9900\nRows at or below: 9900/);
  }
  assert.match(latency[1].full, /10 ms: 9901 rows/);
  assert.match(latency[2].full, /Absolute error: 715.2325581395374 ms/);
  assert.match(latency[3].full, /Absolute error: 2.5000000000545697 ms/);
  assert.match(latency[4].physical, /mode=Final[\s\S]*mode=Partial/);
});

import { cases as subtotals } from '../../src/components/visuals/aggregation/subtotals-data.mjs';

test('Grouping masks preserve genuine NULLs and isolate the empty Spark rollup', () => {
  complete(subtotals, 8);
  const [sets, roll, reverse, cube, empty, control, minimal, union] = subtotals;
  assert.equal(sets.result, roll.result);
  assert.match(roll.physical, /__grouping_id/);
  assert.match(reverse.result, /2 +\| 2 +\| 3 \| 14/);
  const masks = [...cube.result.matchAll(/^\| +\| +\| (\d) +\|/gm)].map(m => m[1]);
  assert.deepEqual(masks, ['0', '1', '2', '3']);
  assert.match(empty.result, /3 +\| 0 \| +\|/);
  assert.match(control.full, /Spark \[\(0, None\)\]/);
  assert.equal(minimal.result, union.result);
  assert.match(minimal.full, /DuckDB \[\(0,\)\]\nSpark \[\]/);
  assert.match(union.full, /Spark \[\(0,\)\]/);
});

import { cases as routes } from '../../src/components/visuals/aggregation/routes-data.mjs';

test('Early grouping preserves duplicate join matches and needs a left join correction', () => {
  complete(routes, 5);
  const [inner, early, left, lost, repaired] = routes;
  assert.deepEqual(routes.map(c => Number(c.full.match(/Joined rows: (\d+)/)[1])), [8, 4, 9, 5, 5]);
  assert.equal(inner.result, early.result);
  assert.match(early.physical, /AggregateExec[\s\S]*HashJoinExec[\s\S]*AggregateExec/);
  assert.equal(early.full.match(/^\| 1 +\| A +\| 3 +\| 2 +\| 10/gm).length, 2);
  assert.equal(left.result, repaired.result);
  assert.match(repaired.result, /C +\| 1 \| 0 +\| +\|/);
  assert.match(lost.result, /C +\| +\| +\| +\|/);
});

import { cases as probe } from '../../src/components/visuals/aggregation/probe-data.mjs';

test('Batch boundaries, strict ratio comparisons and late skipping change partial output', () => {
  complete(probe, 6);
  const [burst, quiet, boundary, late, wait, defaults] = probe;
  for (const c of probe) assert.match(c.physical, /mode=FinalPartitioned[\s\S]*mode=Partial/);
  for (const c of [quiet, wait, defaults]) {
    assert.equal(c.result, burst.result);
    assert.equal(c.physical, burst.physical);
  }
  assert.deepEqual(probe.map(c => Number(c.full.match(/Skipped rows: (\d+)/)[1])), [60, 0, 0, 40, 0, 0]);
  assert.deepEqual(probe.map(c => Number(c.full.match(/Partial output: (\d+)/)[1])), [80, 20, 16, 76, 20, 20]);
  assert.match(boundary.full, /Distinct so far: \[8, 8, 8, 8\]/);
  assert.match(late.full, /Distinct so far: \[8, 18, 18, 18\]/);
});

import { cases as vector } from '../../src/components/visuals/aggregation/vector-data.mjs';

test('The meter kernel reconciles local IDs and separates zero, NULL and no group', () => {
  complete(vector, 5);
  const [overlap, reverse, batches, zero, empty] = vector;
  assert.match(overlap.full, /ID 0: key 7 \| n 2 \| net 0[\s\S]*ID 2: key 7 \| n 1 \| net 6/);
  assert.equal(overlap.result, reverse.result);
  assert.match(batches.result, /1 +\| 1 \| -2/);
  assert.match(zero.result, /3 +\| 0 \| +\|\n\| 7 +\| 2 \| 0/);
  assert.equal(empty.result, 'No rows');
  for (const [i, c] of vector.entries()) {
    assert.ok(c.full.includes('SQL match: ' + [4, 4, 4, 3, 0][i] + ' groups'));
    assert.match(c.physical, /mode=FinalPartitioned[\s\S]*mode=Partial/);
    const timings = c.full.split('Median ns (21 trials)\n')[1].split('\n').map(row => row.split('|').map(Number));
    assert.deepEqual(timings.map(([groups, rows]) => [groups, rows]),
      [[8, 32], [1024, 4096], [65536, 262144], [262144, 1048576]]);
    assert.ok(timings.every(([, , ns]) => ns > 0));
  }
});
