import test from 'node:test';
import assert from 'node:assert/strict';
import {
  planTreeSchemaModel,
  decorrelationSvgModel,
  dataframeIrModel,
  substraitBridgeModel,
  explainTreeModel,
} from '../../src/components/visuals/frontend/m04-frontend-upgrade-models.mjs';

test('M04 upgrade models compute accurate frontend/planner diagnostics', () => {
  assert.equal(planTreeSchemaModel({ joinType: 'left' }).rightNullable, true);
  assert.equal(planTreeSchemaModel({ joinType: 'inner' }).rightNullable, false);
  assert.equal(decorrelationSvgModel({ step: 1 }).countBugSafe, true);
  assert.equal(decorrelationSvgModel({ step: 2 }).countBugSafe, false);
  assert.equal(dataframeIrModel({ mode: 'lazy-df', totalCols: 30, usedCols: 3 }).savedPct, 90);
  assert.equal(dataframeIrModel({ mode: 'eager-pandas', totalCols: 30, usedCols: 3 }).savedPct, 0);
  assert.ok(substraitBridgeModel({ producer: 'ibis', consumer: 'datafusion' }).compatPct >= 90);
  assert.equal(explainTreeModel({ scenario: 'flipped-join' }).ops[1].bad, true);
});
