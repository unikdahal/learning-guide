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
