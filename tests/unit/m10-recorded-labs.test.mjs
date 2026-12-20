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

import { cases as dispatch } from '../../src/components/visuals/sorting/dispatch-data.mjs';

test('Explicit NULL placement reconciles three queues and constant keys drop out', () => {
  complete(dispatch, 6);
  const [asc, desc, explicit, reverse, hidden, fixed] = dispatch;
  assert.match(asc.full, /DataFusion: 16 27 33 41 12 50\nDuckDB: 16 27 33 41 12 50\nSpark: 12 50 16 27 33 41/);
  assert.match(desc.full, /DataFusion: 12 50 27 33 41 16\nDuckDB: 27 33 41 16 12 50\nSpark: 27 33 41 16 12 50/);
  for (const c of [explicit, reverse, hidden, fixed]) {
    assert.equal(new Set(c.full.split('\n').map(row => row.split(': ')[1])).size, 1);
  }
  assert.match(explicit.full, /33 41 27 16 12 50/);
  assert.match(reverse.full, /41 33 27 16 12 50/);
  assert.equal(hidden.full, explicit.full);
  assert.match(hidden.physical, /ProjectionExec: expr=\[job@0 as job\]\n +SortExec: expr=\[priority/);
  assert.match(fixed.after, /Sort: jobs.priority/);
  assert.match(fixed.physical, /SortExec: expr=\[due@2 ASC NULLS LAST, job@0 ASC NULLS LAST\]/);
});
