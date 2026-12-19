import test from 'node:test';
import assert from 'node:assert/strict';

import { joinCases, joinCustomers, joinOrders } from '../../src/components/visuals/joins/join-types-data.mjs';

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
