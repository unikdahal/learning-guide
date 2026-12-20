import test from 'node:test';
import assert from 'node:assert/strict';

import {
  parquetScannerLab,
} from '../../src/components/visuals/scans/m07-scan-models.mjs';
import {
  joinTypesDemo,
  sortMergeJoinCost,
  hashJoinBuildProbe,
  hashTableCompare,
} from '../../src/components/visuals/joins/m08-join-models.mjs';

test('M07 models: scanner', () => {
  assert.equal(parquetScannerLab({ projection: true, rowGroupPrune: true, pagePrune: true }).reductionX, 16);
});

test('M08 models: join types, sort-merge, hash build/probe, chaining vs open addressing', () => {
  assert.equal(joinTypesDemo('semi').rows.length, 1);
  assert.equal(joinTypesDemo('inner').rows.length, 2);
  assert.equal(sortMergeJoinCost({ preSorted: true }).sortWork, 0);
  assert.equal(hashJoinBuildProbe({ leftRows: 5000, rightRows: 500000 }).buildSide, 'Left');
  assert.ok(hashTableCompare({ loadFactor: 0.9, strategy: 'open_linear' }).avgProbes > 5);
});
