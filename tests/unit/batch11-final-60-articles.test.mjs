import test from 'node:test';
import assert from 'node:assert/strict';

import * as m18 from '../../src/components/visuals/table-formats/m18-table-formats-ext-models.mjs';
import * as m19 from '../../src/components/visuals/engines/m19-engines-models.mjs';
import * as m20 from '../../src/components/visuals/capstone/m20-capstone-models.mjs';
import * as m21 from '../../src/components/visuals/perf/m21-perf-models.mjs';

test('Batch 11 M18 ext models (12 functions) return valid structured outputs', () => {
  assert.equal(m18.partitionEvolutionSim({ oldSpec: 'months(ts)', newSpec: 'days(ts)', existingTB: 50 }).rewrittenTB, 0);
  assert.equal(m18.schemaEvolutionSim({ op: 'rename', fieldId: 4 }).rewrite, false);
  assert.ok(m18.rowDeletesSim({ deleteType: 'equality', deletedRowsK: 100, dataFiles: 200 }).readOverheadPct > m18.rowDeletesSim({ deleteType: 'position', deletedRowsK: 100, dataFiles: 200 }).readOverheadPct);
  assert.ok(m18.deletionVectorSim({ mode: 'dv-roaring', deletedRows: 50000 }).lookupNs < m18.deletionVectorSim({ mode: 'pos-parquet', deletedRows: 50000 }).lookupNs);
  assert.ok(m18.cowVsMorSim({ mode: 'cow', changedRowsPct: 1, fileSizeMB: 256 }).writeMB > m18.cowVsMorSim({ mode: 'mor', changedRowsPct: 1, fileSizeMB: 256 }).writeMB);
  assert.equal(m18.occCommitSim({ concurrentWriters: 4, conflictType: 'append-only' }).fails, false);
  assert.ok(m18.catalogCompareSim({ catalog: 'rest-polaris' }).note.includes('Polaris'));
  assert.equal(m18.deltaLogSim({ commitsSinceCheckpoint: 8, checkpointEvery: 10 }).jsonFilesRead, 8);
  assert.equal(m18.hudiTableSim({ tableType: 'mor', upsertPct: 10 }).tableType, 'mor');
  assert.ok(m18.compactionSim({ smallFiles: 2000, avgFileMB: 2, targetMB: 256 }).reductionX > 100);
  assert.ok(m18.zOrderSim({ layout: 'zorder', queryDim: 'b' }).skippedPct > m18.zOrderSim({ layout: 'linear-a', queryDim: 'b' }).skippedPct);
  assert.equal(m18.icebergRustScanSim({ files: 1000, prunedPct: 90, hasDeletes: true }).scannedFiles, 100);
});

test('Batch 11 M19 engine models (16 functions) return valid structured outputs', () => {
  assert.ok(m19.sparkCatalystSim({ rulesEnabled: true, aqeEnabled: true }).scanGB < m19.sparkCatalystSim({ rulesEnabled: false, aqeEnabled: false }).scanGB);
  assert.equal(m19.sparkWscgSim({ fusedOps: 5, bytecodeKB: 4 }).fallback, false);
  assert.equal(m19.sparkWscgSim({ fusedOps: 10, bytecodeKB: 12 }).fallback, true);
  assert.ok(m19.photonSim({ engine: 'photon', rowsM: 50 }).sec < m19.photonSim({ engine: 'jvm-wscg', rowsM: 50 }).sec);
  assert.equal(m19.datafusionArchSim({ partitions: 16, batchSize: 8192 }).streams, 16);
  assert.ok(m19.cometSim({ nativeCoveragePct: 85, rowsM: 20 }).speedup > 1.5);
  assert.equal(m19.ballistaSim({ executors: 8, flightStreams: 4 }).totalChannels, 32);
  assert.equal(m19.duckdbSim({ threads: 16, morselRows: 122880, dataGB: 40, ramGB: 16 }).spills, true);
  assert.equal(m19.veloxGlutenSim({ backend: 'velox', offHeapGB: 16 }).offHeapGB, 16);
  assert.equal(m19.trinoPrestoSim({ workers: 32, connectors: 3 }).workers, 32);
  assert.ok(m19.dremioSim({ reflectionHit: true, rawScanGB: 500 }).scanGB < 50);
  assert.equal(m19.snowflakeSim({ warehouseSize: 'L', microParts: 10000, prunedPct: 95 }).scanned, 500);
  assert.equal(m19.clickhouseSim({ granules: 100000, granuleRows: 8192, keyMatchPct: 2 }).readGranules, 2000);
  assert.equal(m19.umbraSim({ stringLen: 10, mode: 'adaptive' }).inlined, true);
  assert.ok(m19.polarsSim({ api: 'lazy-streaming', dataGB: 30 }).peakRamGB < m19.polarsSim({ api: 'eager', dataGB: 30 }).peakRamGB);
  assert.ok(m19.flinkSqlSim({ watermarkDelaySec: 10, stateKeysM: 5 }).stateGB > 0);
  assert.ok(m19.engineDecisionSim({ workload: 'petabyte-etl' }).winner.includes('Spark'));
});

test('Batch 11 M20 capstone models (20 functions) return valid structured outputs', () => {
  assert.equal(m20.capstoneArchSim({ milestone: 3 }).milestone, 3);
  assert.equal(m20.crateTraitsSim({ asyncStream: true }).asyncStream, true);
  assert.equal(m20.arrowBatchSim({ rows: 8192, cols: 6 }).kb, 384);
  assert.equal(m20.scanProjSim({ totalCols: 20, projCols: 3 }).savedPct, 85);
  assert.equal(m20.filterProjSim({ rows: 8192, keepPct: 15 }).outRows, 1229);
  assert.equal(m20.exprEvalSim({ mode: 'vectorized', rows: 8192 }).dispatches, 1);
  assert.ok(m20.sqlFrontendSim({ stage: 'bind' }).note.includes('CatalogProvider'));
  assert.ok(m20.logicalPlanSim({ api: 'dataframe' }).note.includes('LogicalPlan'));
  assert.ok(m20.physPlannerSim({ hasLimit: true, joinSmallMB: 12 }).sortOp.includes('TopK'));
  assert.equal(m20.capstoneAggSim({ groups: 500, rows: 100000 }).reductionX, 200);
  assert.equal(m20.capstoneJoinSim({ joinType: 'left' }).tracksVisited, true);
  assert.ok(m20.capstoneSortSim({ rows: 1000000, limit: 100 }).heapKB < 10);
  assert.ok(m20.capstoneOpsSim({ op: 'union' }).note.includes('UnionExec'));
  assert.ok(m20.rboSim({ rules: 3 }).scanPct < 50);
  assert.equal(m20.capstoneCboSim({ joinTables: 4 }).plansEvaluated, 24);
  assert.ok(m20.parallelExecSim({ threads: 8, partitions: 16 }).speedup > 4);
  assert.ok(m20.capstoneSpillSim({ memBudgetMB: 64, stateMB: 256 }).spillRuns >= 3);
  assert.equal(m20.tpchRunSim({ sf: 1, passed: 22 }).passed, 22);
  assert.ok(m20.capstoneProfileSim({ bottleneck: 'hash-agg' }).note.includes('Flame graph'));
  assert.ok(m20.ossContribSim({ project: 'datafusion' }).note.includes('datafusion'));
});

test('Batch 11 M21 perf models (12 functions) return valid structured outputs', () => {
  assert.ok(m21.benchMethodSim({ runs: 10, controlled: true }).noisePct < m21.benchMethodSim({ runs: 10, controlled: false }).noisePct);
  assert.ok(m21.benchSuiteSim({ suite: 'clickbench' }).blindSpot.includes('Zero joins'));
  assert.ok(m21.microVsE2eSim({ kernelSharePct: 15, kernelSpeedup: 4 }).e2eSpeedup < 1.2);
  assert.ok(m21.coldWarmSim({ cacheState: 'cold', dataGB: 20 }).sec > m21.coldWarmSim({ cacheState: 'warm-ram', dataGB: 20 }).sec);
  assert.equal(m21.benchStatsSim({ meanA: 100, meanB: 92, stdev: 12, n: 10 }).significant, false);
  assert.ok(m21.flameGraphSim({ topFrame: 'hash_probe', sharePct: 48 }).note.includes('hash_probe'));
  assert.ok(m21.memProfileSim({ peakMB: 1200, liveMB: 420 }).spikeRatio > 2.5);
  assert.equal(m21.queryMetricsSim({ rowsInM: 50, rowsOutM: 2, spillGB: 12 }).selectivityPct, 4);
  assert.ok(m21.slowQueryChecklistSim({ symptom: 'high-spill' }).note.includes('build-side'));
  assert.ok(m21.tmaSim({ retiring: 28, backendBound: 54, frontendBound: 10, badSpec: 8 }).dominant.includes('Backend'));
  assert.equal(m21.ciRegressionSim({ deltaPct: 6, ciNoisePct: 4 }).alert, false);
  assert.equal(m21.perfWriteupSim({ hasHardware: true, hasCaveats: true }).credible, true);
});
