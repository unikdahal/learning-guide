import test from 'node:test';
import assert from 'node:assert/strict';
import { cases as trees } from '../../src/components/visuals/expressions/tree-data.mjs';

function complete(cases, size) {
  assert.equal(cases.length, size);
  assert.equal(new Set(cases.map(c => c.name)).size, size);
  for (const c of cases) {
    for (const key of ['name', 'sql', 'before', 'after', 'physical', 'full', 'result']) {
      assert.ok(c[key].trim(), c.name + ' ' + key);
    }
  }
}

test('Row interpreter visits depend on the order of nullable operands', () => {
  complete(trees, 5);
  const [product, left, right, discount, zero] = trees;
  for (const c of trees) {
    const rows = c.full.split('\n').slice(1, -1);
    assert.equal(rows.length, 5);
    const total = rows.reduce((n, line) => n + Number(line.trim().split(/\s+/).at(-1)), 0);
    assert.ok(c.full.endsWith('Total visits: ' + total));
  }
  assert.doesNotMatch(product.after, /shipping/);
  assert.match(left.physical, /qty@1 \* price@2 \+ shipping@3/);
  assert.match(right.physical, /shipping@3 \+ qty@1 \* price@2/);
  assert.equal(left.result, right.result);
  assert.match(left.full, /Total visits: 22$/);
  assert.match(right.full, /Total visits: 21$/);
  assert.match(right.full, /^ 3 +2 +7 +NULL +2$/m);
  assert.match(discount.full, /Total visits: 29$/);
  assert.match(zero.result, /\| 2 +\| +\|/);
  assert.match(zero.result, /\| 3 +\| 0 +\|/);
});

import { cases as kernels } from '../../src/components/visuals/expressions/kernels-data.mjs';

test('Slicing preserves alignment, and a scalar supplies every position', () => {
  complete(kernels, 6);
  const [batch, pairs, singles, scalar, reverse, empty] = kernels;
  for (const c of [pairs, singles]) {
    assert.equal(c.sql, batch.sql);
    assert.equal(c.result, batch.result);
  }
  assert.match(batch.full, /product +\[14, _, 14, _, 14\]/);
  assert.match(pairs.full, /amount +\[_, _\]\noffset 4, length 1/);
  assert.equal(singles.full.match(/length 1/g).length, 5);
  assert.match(scalar.full, /scalar +3\n +amount +\[17, _, 17, _, 17\]/);
  assert.doesNotMatch(scalar.after, /shipping/);
  assert.match(reverse.full, /\[-11, _, _, _, -11\]/);
  assert.match(empty.full, /amount +\[\]/);
  assert.equal(empty.physical, 'EmptyExec');
});

import { cases as masks } from '../../src/components/visuals/expressions/validity-data.mjs';

test('Hidden integers cannot create division errors or determine Boolean validity', () => {
  complete(masks, 8);
  const [zero, other, hidden, repacked, numerator, slice, valid, and] = masks;
  assert.equal(zero.result, other.result);
  assert.match(zero.full, /rate valid +100011/);
  assert.match(other.full, /units slots +\[3, 42, 0, 42, 2, 3\]/);
  assert.equal(hidden.result, repacked.result);
  assert.match(hidden.full, /Without masks: Divide by zero error/);
  assert.match(repacked.full, /Without masks: success/);
  assert.match(numerator.full, /units valid +1\nrate valid +0/);
  assert.match(slice.full, /rate valid +0001/);
  assert.match(valid.result, /\| 5 +\| 0 +\|/);
  assert.match(and.full, /AND valid +111011/);
  assert.match(and.result, /\| 2 +\| false/);
  assert.match(and.result, /\| 4 +\| +\|/);
});

import { cases as branches } from '../../src/components/visuals/expressions/branches-data.mjs';

test('First match partitions CASE while AND preselection depends on the batch', () => {
  complete(branches, 8);
  const [two, first, and, or, filter, guard, one, more] = branches;
  assert.equal(two.full, 'hit_a: [1, 4]\nhit_b: [2, 3, 5, 6]');
  assert.equal(first.full, 'hit_a: [1, 4]\nhit_b: [2, 5]\nhit_c: [3, 6]');
  for (const c of [and, or, filter, more]) assert.equal(c.full, 'hit_a: [1, 2, 3, 4, 5, 6]');
  assert.match(and.result, /\| 3 +\| false/);
  assert.match(and.result, /\| 6 +\| +\|/);
  assert.match(or.result, /\| 6 +\| true/);
  assert.match(filter.result, /\| 4 +\|/);
  assert.equal(guard.full, 'hit_a: [1, 4]');
  assert.equal(one.full, 'hit_a: [1]');
  assert.match(more.physical, /hit_a/);
});

import { cases as constants } from '../../src/components/visuals/expressions/constants-data.mjs';

test('Folding a child and removing its parent need different proofs', () => {
  complete(constants, 6);
  const [literal, part, identity, zero, fallback, arm] = constants;
  assert.match(literal.after, /Int64\(6\) AS answer/);
  assert.match(part.physical, /qty@1 \+ 6/);
  assert.match(identity.after, /orders.qty AS answer/);
  assert.match(zero.after, /qty \* Int64\(0\)/);
  assert.match(zero.result, /\| 2 +\| +\|/);
  assert.match(fallback.after, /Int64\(0\) AS answer.*\n.*projection=\[id\]/);
  assert.match(fallback.full, /NULLs: 0/);
  assert.match(arm.physical, /ELSE 1 \/ 0 END/);
  assert.equal(identity.result, arm.result);
});

import { cases as reuse } from '../../src/components/visuals/expressions/reuse-data.mjs';

test('Sharing depends on volatility, conditional evaluation and operator boundaries', () => {
  complete(reuse, 7);
  const [once, twice, changing, guarded, mixed, filter, repeated] = reuse;
  assert.equal(once.full, 'known: 1, 2, 3, 4, 5, 6');
  assert.equal(twice.full, once.full);
  assert.match(twice.after, /known\(jobs.id\) AS __common_expr/);
  assert.equal(changing.result, twice.result);
  assert.equal(changing.full.split('\n').length, 2);
  assert.doesNotMatch(changing.physical, /__common_expr/);
  assert.equal(guarded.full, 'known: 1, 4\nknown: 1, 4');
  assert.equal(mixed.full, once.full);
  assert.match(mixed.after, /THEN __common_expr/);
  assert.equal(filter.full, once.full + '\nknown: 1, 2');
  assert.equal(repeated.full, 'known: 1, 0, NULL, 2, 0, NULL');
});

import { cases as casts } from '../../src/components/visuals/expressions/casts-data.mjs';

test('Parsing depends on the target type and the path to it', () => {
  complete(casts, 6);
  const [integer, wider, decimal, steps, rejected, fallback] = casts;
  assert.match(integer.full, /Output NULLs: 6\n.*\[3, 4, 5, 6, 9\]/);
  assert.match(wider.result, /2147483648 +\| 2147483648/);
  assert.match(decimal.full, /\[6\]$/);
  assert.match(steps.result, /-2\.5 +\| -2 +\|/);
  assert.match(steps.result, /1e2 +\| 100 +\|/);
  assert.match(rejected.result, /bad +\| true/);
  assert.match(rejected.result, /\| 7 +\| +\| false/);
  assert.match(fallback.after, /CAST\(TRY_CAST\(incoming.raw AS Int32\) AS Int64\)/);
  assert.match(fallback.result, /2147483648 +\| 0 +\|/);
});

import { cases as strings } from '../../src/components/visuals/expressions/strings-data.mjs';

test('UTF-8 input bytes distinguish labels and anchored regex reduces to LIKE', () => {
  complete(strings, 8);
  const [lengths, slice, lower, prefix, single, ends, inside, regex] = strings;
  assert.match(lengths.full, /c3, a9\]\n5 .*65, cc, 81/);
  assert.match(lengths.result, /café \| 4 +\| 5/);
  assert.match(slice.result, /cafe\u0301 \| cafe +\|/);
  assert.match(lower.result, /CAB +\| cab /);
  assert.match(single.result, /café \| true.*\n.*cafe\u0301 \| false/);
  assert.match(ends.result, / a +\| false.*\n.* aa +\| true/);
  assert.match(inside.result, /abc +\| true/);
  assert.match(regex.before, /regexp_like/);
  assert.match(regex.after, /LIKE Utf8View\("ca%"\)/);
  assert.equal(regex.result, prefix.result);
});

import { cases as money } from '../../src/components/visuals/expressions/money-data.mjs';

test('Decimal payloads depend on scale, coercion and rounding location', () => {
  complete(money, 8);
  const [add, multiply, cast, round, divide, wide, perLine, end] = money;
  assert.match(add.result, /1000000\.005/);
  assert.match(multiply.full, /Decimal128\(14, 5\)\nRow 1 integer: 500\n/);
  assert.equal(cast.result, round.result);
  assert.match(cast.full, /Decimal128\(12, 2\)/);
  assert.match(round.full, /Decimal128\(14, 2\)/);
  assert.match(divide.result, /3\.333333 /);
  assert.equal(wide.after.match(/Decimal256\(43, 3\)/g).length, 2);
  assert.match(wide.full, /Decimal256\(76, 6\)\nRow 1 integer: 5000/);
  assert.match(perLine.result, /0\.02/);
  assert.match(end.result, /0\.01/);
});

import { cases as calendar } from '../../src/components/visuals/expressions/calendar-ops-data.mjs';

test('New York calendar operations preserve different invariants than elapsed durations', () => {
  complete(calendar, 6);
  const [day, hours, month, back, twice, together] = calendar;
  assert.match(day.full, /ID 1: 23 hours\nID 2: 25 hours/);
  assert.match(day.physical, /days: 1, nanoseconds: 0/);
  assert.match(hours.physical, /days: 0, nanoseconds: 86400000000000/);
  assert.match(hours.result, /13:00:00-04:00/);
  assert.match(hours.result, /11:00:00-05:00/);
  assert.equal(month.result.match(/2024-02-29/g).length, 2);
  assert.match(back.full, /ID 3: -48 hours\nID 4: -24 hours/);
  assert.equal(twice.result.match(/2024-03-29/g).length, 2);
  assert.match(together.result, /2024-03-31/);
  assert.match(together.result, /2024-03-30/);
});

import { cases as compiled } from '../../src/components/visuals/expressions/compilation-data.mjs';

test('Compiled projections preserve null rules across the PostgreSQL JIT switch', () => {
  complete(compiled, 4);
  for (const c of compiled) {
    const [off, disabled, on, enabled] = c.pg.split('\n');
    assert.equal(off.slice(8), on.slice(7));
    assert.equal(disabled, 'JIT off None');
    assert.match(enabled, /'Functions': 2.*'Expressions': True/);
    assert.match(c.java, /isNullAt.*multiplyExact/s);
  }
  assert.match(compiled[1].java, /multiplyExact.*addExact/s);
  assert.match(compiled[1].full, /NULLs: 2/);
  assert.match(compiled[2].full, /NULLs: 0/);
  assert.match(compiled[3].full, /NULLs: 1/);
});

import { cases as callbacks } from '../../src/components/visuals/expressions/callbacks-data.mjs';

test('Callback inputs distinguish skipped NULLs, scalars and masked projections', () => {
  complete(callbacks, 6);
  const [column, literal, missing, guard, before, after] = callbacks;
  for (const c of callbacks) {
    assert.match(c.pg, /STRICT\ninputs .*\nCALLED ON NULL INPUT\ninputs/);
    assert.equal(c.duck.match(/^inputs /gm).length, 4);
    assert.match(c.spark, /^calls 6 missing \d/);
  }
  assert.match(column.duck, /arrow default\ninputs \[\[3, 0, 3, 1\]\]/);
  assert.equal(column.full, 'Array: 3, NULL, 0, 3, 1, NULL');
  assert.equal(literal.full, 'Scalar: 3');
  assert.equal(missing.full, 'Scalar: NULL');
  assert.match(missing.pg, /^STRICT\ninputs \[\]/);
  assert.equal(guard.full, 'Array: 3, 3, 1');
  assert.equal(guard.spark, 'calls 6 missing 2');
  assert.match(before.result, /\| 2 +\| +\| 0 +\|/);
  assert.match(after.result, /\| 2 +\| +\| 1 +\|/);
  assert.equal(column.result, after.result);
});
