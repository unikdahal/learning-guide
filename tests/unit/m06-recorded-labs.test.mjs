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
