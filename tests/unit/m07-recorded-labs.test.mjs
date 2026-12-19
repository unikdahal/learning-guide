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

import { cases as path } from '../../src/components/visuals/scans/scan-path-data.mjs';

test('Scan boundaries vary while all ten rows and the Parquet layout survive', () => {
  complete(path, 4);
  for (const c of path) {
    assert.equal(c.result, path[0].result);
    assert.match(c.result, /\| 10 +\| 1 +\| Rome/);
    assert.match(c.full, /Metadata: \[907, 2290\) = 1383 bytes/);
    assert.match(c.full, /Page indexes: \[533, 907\)/);
    assert.match(c.physical, /file_type=parquet/);
    for (const [, sizes] of c.full.matchAll(/^(?:Returned:|.*rows (?:PyArrow|DuckDB .*?)) \[([\d, ]+)\]/gm)) {
      assert.equal(sizes.split(', ').reduce((a, n) => a + Number(n), 0), 10);
    }
  }
  assert.match(path[0].full, /Returned: \[3, 1, 3, 1, 2\]/);
  assert.match(path[2].full, /PyArrow \[6, 4\]/);
  assert.match(path[3].full, /DuckDB relation \[4, 4, 2\]\n16 rows DuckDB DB-API \[10\]/);
});
