import test from 'node:test';
import assert from 'node:assert/strict';
import { engines, profiles } from '../../src/components/visuals/optimizer/empty-data.mjs';

test('Empty inputs: every engine has the same eight queries, both stages and results', () => {
  assert.deepEqual(Object.keys(engines), ['DataFusion 56.0.0', 'DataFusion 55.2.0', 'DuckDB 2.0.1']);
  const queries = engines['DuckDB 2.0.1'].map(c => c.sql);
  assert.equal(new Set(queries).size, 8);
  for (const [engine, cases] of Object.entries(engines)) {
    assert.deepEqual(cases.map(c => c.sql), queries);
    for (const c of cases) {
      assert.match(c.before, /Scan/);
      assert.match(c.before, /Filter/);
      assert.match(c.after, /Empty|Scan/);
      assert.ok(c.result.trim());
      if (engine.startsWith('DataFusion')) {
        const expected = { Boundary: '| 2 | 50    |', Grouped: '0 row(s)', 'Missing amount': '| 1 |       |' };
        assert.ok(c.result.includes(expected[c.name] ?? '| 0 |       |'));
      } else {
        const expected = { Boundary: '[(2, 50)]', Grouped: '[]', 'Missing amount': '[(1, None)]' };
        assert.equal(c.result, expected[c.name] ?? '[(0, None)]');
      }
    }
    const plan = name => cases.find(c => c.name === name).after;
    assert.match(plan('False'), /Aggregate[\s\S]+Empty/);
    assert.doesNotMatch(plan('False'), /Scan/);
    assert.match(plan('Boundary'), /Scan/);
    if (engine.startsWith('DataFusion')) {
      assert.equal(plan('Grouped'), 'EmptyRelation: rows=0');
    } else {
      assert.match(plan('Above maximum'), /Empty Result/);
      assert.match(plan('Contradiction'), /Empty Result/);
      assert.match(plan('NOT IN'), /Seq Scan/);
    }
  }
});

test('DuckDB: storage pruning and logical elimination avoid different operations', () => {
  assert.deepEqual(profiles.map(p => p.disabled), ['', 'statistics_propagation', 'statistics_propagation,filter_pushdown']);
  for (const p of profiles) assert.equal(p.result, '[(0, None)]');
  assert.match(profiles[0].plan, /Empty Result/);
  assert.doesNotMatch(profiles[0].plan, /Table Scan/);
  assert.match(profiles[1].plan, /Filters: amount > 25[\s\S]+Row Groups Scanned: 0 \/ 9/);
  assert.match(profiles[2].plan, /Filter[\s\S]+Table Scan[\s\S]+Row Groups Scanned: 9 \/ 9[\s\S]+1,000,000 rows/);
});

test('DataFusion 56 eliminates two additional scans without changing answers', () => {
  const earlier = engines['DataFusion 55.2.0'];
  const later = engines['DataFusion 56.0.0'];
  assert.deepEqual(later.map(c => c.result), earlier.map(c => c.result));
  for (const name of ['Contradiction', 'NOT IN']) {
    assert.match(earlier.find(c => c.name === name).after, /Filter:[\s\S]+TableScan/);
    assert.match(later.find(c => c.name === name).after, /EmptyRelation: rows=0/);
  }
  for (const cases of [earlier, later]) assert.match(cases[1].after, /TableScan/);
});

import { cases as limits } from '../../src/components/visuals/optimizer/one-rule-data.mjs';

test('EliminateLimit distinguishes a missing bound, a zero and a computed expression', () => {
  assert.equal(limits.length, 8);
  for (const c of limits) {
    for (const key of ['name', 'sql', 'before', 'after', 'full', 'result']) assert.ok(c[key].trim());
    assert.match(c.before, /Limit:/);
  }
  const [none, all, skip, outer, inner, one, two, computed] = limits;
  assert.equal(none.after, 'EmptyRelation: rows=0');
  assert.match(all.after, /^Sort:/);
  assert.match(all.result, /^3 row/);
  assert.equal(skip.before, skip.after);
  assert.match(skip.result, /^2 row/);
  assert.match(outer.after, /Aggregate:[\s\S]+SubqueryAlias: t\n +EmptyRelation/);
  assert.match(outer.result, /\| 0 \|/);
  assert.equal(inner.after, none.after);
  assert.match(inner.result, /^0 row/);
  for (const c of [one, two]) {
    assert.equal(c.before, c.after);
    assert.match(c.full, /Limit:[\s\S]+Aggregate:/);
    assert.match(c.result, /\| 3 \|/);
  }
  assert.equal(computed.before, computed.after);
  assert.match(computed.after, /Int64\(2\) - Int64\(2\)/);
  assert.equal(computed.full, none.after);
});

import { cases as joins } from '../../src/components/visuals/optimizer/join-filters-data.mjs';

test('PushDownFilter respects which side creates unmatched rows', () => {
  assert.equal(joins.length, 8);
  for (const c of joins) {
    for (const key of ['before', 'after', 'full']) assert.match(c[key], /Join:/);
    assert.match(c.result, /row\(s\)/);
    assert.ok(c.name && c.sql);
  }
  const [inner, leftWhere, leftOn, rightOn, rightWhere, missing, copied, either] = joins;
  assert.match(inner.before, /Filter: CAST\(sales.fee.*\n +Inner Join:/);
  assert.match(inner.after, /Inner Join:.*\n +TableScan: buyers\n +Filter: CAST\(sales.fee.*\n +TableScan: sales/);
  assert.match(leftWhere.after, /Left Join:.*\n +Filter: CAST\(buyers.active/);
  assert.equal(leftOn.before, leftOn.after);
  assert.match(rightOn.after, /Left Join:.*\n +TableScan: buyers\n +Filter: CAST\(sales.fee/);
  assert.equal(rightWhere.before, rightWhere.after);
  assert.match(rightWhere.full, /Inner Join:[\s\S]*Filter: sales.fee >/);
  assert.equal(rightWhere.result, inner.result);
  assert.match(missing.full, /Filter: sales.fee IS NULL[\s\S]*Left Join:/);
  assert.match(missing.result, /^2 row[\s\S]*\| 3  \| 13 [\s\S]*\| 4  \|/);
  assert.match(copied.result, /^4 row/);
  assert.equal(copied.after.match(/Filter: sales.fee IS NULL/g).length, 2);
  assert.match(either.full, /Inner Join:.*active.* OR .*fee/);
  assert.match(either.result, /^4 row/);
});

import { cases as columns } from '../../src/components/visuals/optimizer/columns-data.mjs';

test('Pruning keeps private keys without changing multiplicity', () => {
  const expected = ['', 'spend', 'shop, spend', 'shop, channel', 'shop', 'shop, visitor', 'shop',
    'shop, visitor, spend, channel, memo'];
  assert.equal(columns.length, expected.length);
  columns.forEach((c, i) => {
    assert.ok(c.name && c.sql);
    assert.match(c.before, /TableScan: visits/);
    for (const plan of [c.after, c.full]) assert.ok(plan.endsWith('projection=[' + expected[i] + ']'));
    assert.ok(c.result.startsWith([1, 1, 2, 5, 2, 3, 2, 4][i] + ' row(s)'));
  });
  assert.match(columns[0].result, /\| 5 \|/);
  assert.match(columns[1].result, /\| 4 \|/);
  assert.match(columns[4].before, /sum\(/);
  assert.doesNotMatch(columns[4].after, /sum\(/);
  assert.match(columns[4].after, /Aggregate: groupBy=\[\[visits.shop\]\]/);
  assert.match(columns[5].after, /Distinct:/);
  assert.match(columns[5].full, /groupBy=\[\[visits.shop, visits.visitor\]\]/);
});

import { cases as folds } from '../../src/components/visuals/optimizer/folding-data.mjs';
import { readFileSync } from 'node:fs';

test('Expression simplification preserves unknown in projections and under NOT', () => {
  assert.equal(folds.length, 8);
  for (const c of folds) {
    for (const key of ['name', 'sql', 'before', 'after', 'full', 'result']) assert.ok(c[key].trim());
  }
  const [product, always, same, filter, negated, either, zero, fallback] = folds;
  assert.match(product.after, /\+ Int64\(6\)/);
  assert.match(always.after, /Filter: Boolean\(true\)/);
  assert.doesNotMatch(always.full, /Filter:/);
  assert.match(same.full, /IS NOT NULL OR Boolean\(NULL\)/);
  assert.match(filter.full, /Filter: bids.amount IS NOT NULL\n/);
  assert.equal(negated.full, 'EmptyRelation: rows=0');
  for (const c of [same, either, zero]) assert.match(c.result, /\| 3  \| +\|/);
  assert.match(fallback.full, /projection=\[id\]/);
  assert.match(fallback.result, /\| 3  \| 0 +\|/);
});

test('Volatile comparison recording has a constant default plan and two draws in the control', () => {
  const file = new URL('../../lab/crates/m12-logical-opt/recordings/folding-56.txt', import.meta.url);
  const [normal, control] = readFileSync(file, 'utf8').split('=== Constant')[0].split('Without simplify_expressions\nSELECT coalesce');
  assert.match(normal, /Projection: Boolean\(true\) AS ok/);
  assert.match(normal, /\| true \| 10000 \|/);
  assert.match(control, /Projection: .*random\(\).*random\(\)/);
  assert.match(control, /\| false +\| [1-9]/);
});

import { cases as outer } from '../../src/components/visuals/optimizer/outer-data.mjs';

test('Full join reduction preserves exactly the required unmatched rows', () => {
  const kinds = ['Full', 'Left', 'Right', 'Inner', 'Full', 'Inner', 'Full', 'Full', 'Full'];
  assert.equal(outer.length, kinds.length);
  outer.forEach((c, i) => {
    assert.ok(c.name && c.sql);
    assert.match(c.before, /Full Join:/);
    for (const plan of [c.after, c.full]) assert.ok(plan.includes(kinds[i] + ' Join:'));
    assert.ok(c.result.startsWith([6, 4, 3, 2, 5, 2, 3, 5, 6][i] + ' row(s)'));
    assert.equal(c.result.includes('| 4  |     |'), [0, 1, 4, 7, 8].includes(i));
    assert.equal(c.result.includes('|    | 14  |'), [0, 2, 4, 6, 7, 8].includes(i));
  });
  assert.equal(outer[2].result, outer[6].result);
  assert.match(outer[3].full, /Inner Join:.*\n[\s\S]*Filter: buyers.active[\s\S]*Filter: sales.fee/);
});

import { cases as removal } from '../../src/components/visuals/optimizer/remove-join-data.mjs';

test('Join removal needs at most one match or a consumer insensitive to copies', () => {
  assert.equal(removal.length, 9);
  for (const c of removal) {
    for (const key of ['name', 'sql', 'before', 'after', 'full', 'result']) assert.ok(c[key].trim());
  }
  const [base, left, grouped, distinct, limit, count, min, inner, foreign] = removal;
  assert.match(left.result, /^5 row/);
  for (const c of [grouped, distinct, min]) {
    assert.match(c.before, /Left Join:/);
    assert.doesNotMatch(c.full, /sales|Join:/);
  }
  assert.equal(grouped.result, base.result);
  assert.equal(distinct.result, base.result);
  assert.match(limit.full, /Left Join:/);
  assert.match(limit.result, /^1 row/);
  assert.match(count.full, /Left Join:/);
  assert.match(count.result, /\| 5 \|/);
  assert.match(inner.full, /LeftSemi Join:/);
  assert.match(inner.result, /^3 row/);
  assert.doesNotMatch(foreign.result, /14/);
});

import { cases as membership } from '../../src/components/visuals/optimizer/membership-data.mjs';

function checkRecords(cases, size) {
  assert.equal(cases.length, size);
  assert.equal(new Set(cases.map(c => c.name)).size, size);
  for (const c of cases) {
    for (const key of ['name', 'sql', 'before', 'after', 'full', 'result']) assert.ok(c[key].trim());
  }
}

test('Unnesting preserves the truth values visible to the consumer', () => {
  checkRecords(membership, 8);
  const [exists, includes, either, absent, excluded, filtered, shown, empty] = membership;
  for (const c of membership) assert.match(c.before, /Subquery:/);
  assert.equal(exists.full, includes.full);
  assert.match(includes.after, /LeftSemi Join/);
  assert.match(either.full, /OR .*mark\n +LeftMark Join/);
  assert.match(either.result, /^4 row/);
  assert.match(absent.full, /LeftAnti Join/);
  assert.doesNotMatch(absent.full, /null_aware/);
  assert.match(excluded.full, /LeftAnti Join: .*null_aware/);
  assert.match(excluded.result, /^0 row/);
  assert.equal(filtered.result, absent.result);
  assert.match(filtered.result, /\| 4 +\|/);
  assert.match(shown.full, /LeftMark Join: .*null_aware/);
  assert.match(shown.result, /\| 4 +\| +\|/);
  assert.match(empty.result, /\| 14 +\| false/);
});

import { cases as reuse } from '../../src/components/visuals/optimizer/reuse-data.mjs';

test('A shared CTE keeps consumer filters separate and preserves overlap', () => {
  checkRecords(reuse, 6);
  const [once, twice, shared, inline, overlap, all] = reuse;
  assert.match(once.after, /Filter: CAST\(sales.fee/);
  assert.equal(twice.before.match(/TableScan: sales/g).length, 2);
  assert.equal(twice.after.match(/Filter: CAST\(sales.fee/g).length, 2);
  assert.equal(twice.full, inline.full);
  assert.equal(twice.result, shared.result);
  assert.equal(shared.after, shared.before);
  assert.equal(shared.full.match(/TableScan: sales/g).length, 1);
  assert.equal(shared.full.match(/Filter: s.fee.*\n +MaterializedCteScan/g).length, 2);
  assert.match(overlap.result, /\| 1  \|\n\| 1  \|\n\| 2  \|\n\| 2  \|/);
  assert.match(all.result, /^7 row/);
  assert.match(all.result, /\| 3  \|/);
});

import { cases as inference } from '../../src/components/visuals/optimizer/infer-data.mjs';

test('Inference follows equal keys but respects the preserved branch', () => {
  checkRecords(inference, 8);
  const [equal, range, other, where, on, missing, chain, conflict] = inference;
  assert.doesNotMatch(equal.before, /CAST\(sales.buyer/);
  assert.match(equal.after, /CAST\(sales.buyer AS Int64\) = Int64\(1\)/);
  assert.match(equal.result, /^2 row/);
  for (const c of [range, where, on]) assert.match(c.full, /Filter: sales.buyer > Int32\(2\)/);
  assert.doesNotMatch(other.full, /Filter: sales/);
  assert.match(where.result, /^2 row/);
  assert.match(on.full, /Left Join: .*Filter: buyers.id.*\n +TableScan: buyers/);
  assert.match(on.result, /^4 row/);
  assert.doesNotMatch(missing.full, /buyers.id IS NULL/);
  assert.match(missing.result, /\| 4  \| +\|/);
  assert.equal(chain.after.match(/Filter: CAST/g).length, 3);
  assert.match(conflict.after, /Int64\(1\) AND .*Int64\(2\)/);
  assert.equal(conflict.full, 'EmptyRelation: rows=0');
  assert.match(conflict.result, /^0 row/);
});

import { cases as topk } from '../../src/components/visuals/optimizer/topk-data.mjs';

test('Top-K preserves the offset, ordering and join multiplicity', () => {
  checkRecords(topk, 8);
  const [first, next, filter, limit, union, left, inner, copies] = topk;
  assert.match(first.before, /Limit: .*fetch=2/);
  assert.match(first.after, /^Sort: .*fetch=2/);
  assert.match(next.full, /Limit: skip=2, fetch=2\n +Sort: .*fetch=4/);
  assert.equal(next.result, union.result);
  assert.match(next.result, /11 .*\n.*12 /);
  assert.match(filter.result, /^2 row/);
  assert.match(limit.result, /^1 row/);
  assert.equal(left.full.match(/Sort: .*fetch=2/g).length, 2);
  assert.equal(inner.full.match(/Sort: .*fetch=2/g).length, 1);
  assert.match(left.result, /\| 4  \|/);
  assert.match(inner.result, /\| 2  \|/);
  assert.equal(copies.result.match(/\| 1  \|/g).length, 2);
});

import { cases as early } from '../../src/components/visuals/optimizer/eager-data.mjs';

test('Early grouping preserves weights, padding and join dependencies', () => {
  checkRecords(early, 6);
  for (const c of early) assert.ok(c.alternate.startsWith('SELECT'));
  const [total, mean, unweighted, missing, repeated, threshold] = early;
  assert.equal(total.full.match(/Aggregate:/g).length, 1);
  assert.match(total.after, /Aggregate:.*buyers.active[\s\S]*Inner Join:[\s\S]*Aggregate:.*sales.buyer/);
  assert.match(total.result, /\| 1 +\| 15/);
  assert.match(mean.alternate, /count\(fee\)/);
  assert.match(mean.result, /5\.0/);
  assert.match(unweighted.result, /4\.0/);
  assert.match(missing.result, /\| 3 +\| 1 +\| 1 +\| 0 +\| +\|/);
  assert.match(missing.result, /\| 4 +\| 1 +\| 0 +\| 0 +\| +\|/);
  assert.match(repeated.result, /\| 29/);
  assert.match(threshold.after, /groupBy=\[\[sales.buyer, sales.fee/);
  assert.match(threshold.result, /14/);
});

import { cases as passes } from '../../src/components/visuals/optimizer/passes-data.mjs';

test('Rule schedules expose the same final plan after different visit counts', () => {
  checkRecords(passes, 6);
  for (const [i, c] of passes.entries()) {
    assert.equal(c.forward, c.end);
    assert.equal(c.reverseLog.match(/^Pass /gm).length, [12, 9, 9, 9, 12, 3][i]);
    assert.equal(c.forwardLog.match(/^Pass /gm).length, i === 5 ? 3 : 6);
    assert.ok(c.forwardLog.endsWith(c.end));
    assert.ok(c.reverseLog.endsWith(c.end));
  }
  const [fold, literal, truth, count, groups, stable] = passes;
  assert.match(fold.after, /Filter: Boolean\(false\)/);
  assert.equal(fold.second, literal.after);
  assert.equal(fold.end, 'EmptyRelation: rows=0');
  assert.doesNotMatch(truth.end, /Filter:/);
  assert.match(count.end, /Aggregate:.*\n +EmptyRelation/);
  assert.match(count.result, /\| 0 /);
  assert.match(groups.result, /^0 row/);
  assert.equal(stable.before, stable.end);
});

import { cases as selfFilter } from '../../src/components/visuals/optimizer/self-filter-data.mjs';

test('The Int32 filter rule keeps NULL observable outside WHERE', () => {
  checkRecords(selfFilter, 8);
  const [match, target, projected, distinct, arithmetic, and, duplicates, empty] = selfFilter;
  assert.match(match.before, /Filter: tickets.fee = tickets.fee/);
  assert.equal(match.after, target.before);
  assert.equal(match.result, target.result);
  assert.match(match.result, /^3 row/);
  for (const c of [target, projected, distinct, arithmetic, and]) assert.equal(c.before, c.after);
  assert.match(projected.full, /IS NOT NULL OR Boolean\(NULL\)/);
  assert.match(projected.result, /\| 3 +\| +\|/);
  assert.match(distinct.result, /\| 4 +\|/);
  assert.equal(duplicates.result.match(/\| 7 +\|/g).length, 2);
  assert.match(empty.after, /t.fee IS NOT NULL/);
  assert.match(empty.result, /^0 row/);
});
