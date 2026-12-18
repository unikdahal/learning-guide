import test from 'node:test';
import assert from 'node:assert/strict';
import {
  parquetRangeReadModel,
  dremelLevelVisualModel,
  arrowFlightWireModel,
  zeroCopyMemoryModel,
} from '../../src/components/visuals/representation/m03-representation-upgrade-models.mjs';

test('M03 upgrade models compute accurate representation & wire metrics', () => {
  const pq = parquetRangeReadModel({ rowGroups: 8, colsTotal: 20, colsProjected: 3, prunedRgPct: 75 });
  assert.equal(pq.keptRGs, 2);
  assert.ok(pq.skippedPct > 90);

  const dremel = dremelLevelVisualModel({ scenario: 'mixed-nested' });
  assert.equal(dremel.rows.length, 5);
  assert.equal(dremel.rows[3].d, 1); // empty list D=1
  assert.equal(dremel.rows[4].d, 0); // null list D=0

  const fl = arrowFlightWireModel({ rowsM: 10, cols: 8, streams: 8, nicGbps: 10 });
  assert.ok(fl.speedup > 5);

  const zc = zeroCopyMemoryModel({ boundary: 'c-data-ffi' });
  assert.equal(zc.copies, 0);
  const pqDec = zeroCopyMemoryModel({ boundary: 'parquet-decode' });
  assert.ok(pqDec.copies >= 2);
});
