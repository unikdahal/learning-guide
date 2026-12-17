import test from 'node:test';
import assert from 'node:assert/strict';

import {
  distTopKSim,
  distWindowSim,
} from '../../src/components/visuals/distributed/m16-dist-ops-ext-models.mjs';

import {
  clusterRolesSim,
  dagScheduleSim,
  localityDelaySim,
  speculationSim,
  lineageRecoverySim,
  lostShuffleCascadeSim,
  determinismSim,
  checkpointTradeoffSim,
  shuffleReuseAttemptSim,
  retryGranularitySim,
  resourceManagerSim,
  draScalingSim,
  admissionControlSim,
  gatewaySessionSim,
} from '../../src/components/visuals/scheduling/m17-scheduling-models.mjs';

import {
  tableFormatGapSim,
  icebergTreeSim,
  snapshotTimeTravelSim,
  manifestPruningSim,
} from '../../src/components/visuals/table-formats/m18-table-formats-models.mjs';

test('M16 extended & M18 table-format models behave deterministically', () => {
  const tkOn = distTopKSim({ partitions: 200, rowsPerPartK: 500, limitK: 50, localTopK: true });
  const tkOff = distTopKSim({ partitions: 200, rowsPerPartK: 500, limitK: 50, localTopK: false });
  assert.ok(tkOn.shuffledRows < tkOff.shuffledRows);

  const wPart = distWindowSim({ hasPartitionBy: true, partitions: 64, dataGB: 80 });
  const wNoPart = distWindowSim({ hasPartitionBy: false, partitions: 64, dataGB: 80 });
  assert.equal(wPart.activeTasks, 64);
  assert.equal(wNoPart.activeTasks, 1);

  const tfIce = tableFormatGapSim({ files: 50000, mode: 'iceberg' });
  const tfRaw = tableFormatGapSim({ files: 50000, mode: 'raw-dir' });
  assert.equal(tfIce.listCalls, 0);
  assert.ok(tfRaw.listCalls > 0);

  const tree = icebergTreeSim({ manifests: 12, filesPerManifest: 500, prunedManifestPct: 80 });
  assert.ok(tree.openedFiles < tree.totalFiles);

  const ttOk = snapshotTimeTravelSim({ snapshots: 24, selectedId: 18, expireOlderThan: 10 });
  const ttExp = snapshotTimeTravelSim({ snapshots: 24, selectedId: 5, expireOlderThan: 10 });
  assert.equal(ttOk.expired, false);
  assert.equal(ttExp.expired, true);

  const mp = manifestPruningSim({ totalFiles: 10000, partKeepPct: 10, colBoundKeepPct: 20 });
  assert.equal(mp.afterCol, 200);
});

test('M17 scheduling and fault-tolerance models behave deterministically', () => {
  assert.ok(clusterRolesSim({ workers: 64, tasksPerStage: 2000 }).tasksPerWorker > 0);
  assert.ok(dagScheduleSim({ leafStages: 4, joinDepth: 2, parallelism: 2 }).waves === 4);
  assert.ok(localityDelaySim({ delayMs: 3000, localFreeSec: 2 }).totalSec < localityDelaySim({ delayMs: 1000, localFreeSec: 2 }).totalSec);
  assert.ok(speculationSim({ cause: 'noisy-neighbor' }).savedSec > 0);
  assert.equal(speculationSim({ cause: 'data-skew' }).savedSec, 0);
  assert.equal(lineageRecoverySim({ lostPartitions: 2, totalPartitions: 200 }).workPct, 1);
  assert.equal(lostShuffleCascadeSim({ hasRemoteShuffle: true }).lostMaps, 0);
  assert.ok(lostShuffleCascadeSim({ hasRemoteShuffle: false }).lostMaps > 0);
  assert.equal(determinismSim({ stageType: 'deterministic' }).safe, true);
  assert.equal(determinismSim({ stageType: 'nondeterministic' }).safe, false);
  assert.equal(checkpointTradeoffSim({ chainLength: 20, checkpointInterval: 5 }).checkpoints, 4);
  assert.equal(shuffleReuseAttemptSim({ totalMaps: 500, completedMaps: 460, deterministic: true }).rerunMaps, 40);
  assert.equal(shuffleReuseAttemptSim({ totalMaps: 500, completedMaps: 460, deterministic: false }).rerunMaps, 500);
  assert.ok(retryGranularitySim({ policy: 'task' }).lostMin < retryGranularitySim({ policy: 'query' }).lostMin);
  assert.equal(resourceManagerSim({ rm: 'kubernetes' }).rm, 'kubernetes');
  assert.ok(draScalingSim({ activeTasks: 8, executors: 40, hasRemoteShuffle: true }).removable > 0);
  assert.equal(draScalingSim({ activeTasks: 8, executors: 40, hasRemoteShuffle: false }).removable, 0);
  assert.equal(admissionControlSim({ queuedQueries: 12, clusterMemGB: 512, maxQueryMemGB: 128 }).admitted, 4);
  assert.ok(gatewaySessionSim({ clients: 80, mode: 'shared-engine' }).engines < gatewaySessionSim({ clients: 80, mode: 'per-user' }).engines);
});
