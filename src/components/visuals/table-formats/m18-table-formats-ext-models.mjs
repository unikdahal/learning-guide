// Pure deterministic simulation models for Module 18 extended (articles 5–16).

export function partitionEvolutionSim({
  oldSpec = 'months(ts)',
  newSpec = 'days(ts)',
  existingTB = 50,
} = {}) {
  return {
    oldSpec,
    newSpec,
    rewrittenTB: 0,
    note: `Partition evolution switches ${oldSpec} → ${newSpec} with 0 TB rewritten (old ${existingTB} TB stays untouched; new writes use ${newSpec}).`,
  };
}

export function schemaEvolutionSim({
  op = 'rename',
  fieldId = 4,
} = {}) {
  const ops = {
    'add': { safe: true, rewrite: false, note: `Adds new column with fresh Field ID ${fieldId + 1}; old Parquet files return NULL/default with zero rewrite.` },
    'rename': { safe: true, rewrite: false, note: `Updates name mapped to Field ID ${fieldId} in metadata.json; zero data files touched.` },
    'drop-readd': { safe: true, rewrite: false, note: `Drops ID ${fieldId} and assigns new ID ${fieldId + 10} — old files never resurrect dropped data.` },
    'widen': { safe: true, rewrite: false, note: `Safely widens INT→BIGINT or FLOAT→DOUBLE on Field ID ${fieldId} on read without rewriting Parquet.` },
  };
  return { op, fieldId, ...(ops[op] || ops['rename']) };
}

export function rowDeletesSim({
  deleteType = 'position',
  deletedRowsK = 50,
  dataFiles = 200,
} = {}) {
  const readOverheadPct = deleteType === 'position' ? 6 : Math.min(85, 18 + Math.round(deletedRowsK / 5));
  return {
    deleteType,
    readOverheadPct,
    note: deleteType === 'position'
      ? `Position deletes pinpoint exact (file_path, row_pos) pairs — fast sorted merge (~${readOverheadPct}% read overhead across ${dataFiles} files).`
      : `Equality deletes force every reader to hash-probe delete keys against surviving rows (~${readOverheadPct}% read overhead until compacted).`,
  };
}

export function deletionVectorSim({
  mode = 'dv-roaring',
  deletedRows = 50000,
} = {}) {
  const sizeKB = mode === 'dv-roaring' ? Math.max(4, Math.round(deletedRows / 800)) : Math.round(deletedRows * 0.04);
  const lookupNs = mode === 'dv-roaring' ? 2 : 25;
  return {
    mode,
    sizeKB,
    lookupNs,
    note: mode === 'dv-roaring'
      ? `Roaring-bitmap Deletion Vector (Iceberg v3 / Delta Puffin) packs ${deletedRows.toLocaleString()} deletes into ~${sizeKB} KB with O(1) bitmask skip (~${lookupNs} ns/row).`
      : `V2 Parquet position-delete files take ~${sizeKB} KB and require opening/merging extra Parquet files (~${lookupNs} ns/row).`,
  };
}

export function cowVsMorSim({
  mode = 'mor',
  changedRowsPct = 1,
  fileSizeMB = 256,
} = {}) {
  const writeMB = mode === 'cow' ? fileSizeMB : Number(Math.max(0.5, (fileSizeMB * changedRowsPct) / 100).toFixed(1));
  const readPenaltyPct = mode === 'cow' ? 0 : Math.min(60, changedRowsPct * 3);
  return {
    mode,
    writeMB,
    readPenaltyPct,
    note: mode === 'cow'
      ? `Copy-on-Write rewrites the entire ${fileSizeMB} MB file even for ${changedRowsPct}% changed rows, giving 0% read penalty.`
      : `Merge-on-Read writes only ~${writeMB} MB of delta/delete files (${Math.round(fileSizeMB / Math.max(0.5, writeMB))}× less write amp), trading ~${readPenaltyPct}% read overhead until compaction.`,
  };
}

export function occCommitSim({
  concurrentWriters = 4,
  conflictType = 'append-only',
} = {}) {
  const retries = conflictType === 'append-only' ? concurrentWriters - 1 : concurrentWriters * 2;
  const fails = conflictType === 'overlapping-delete';
  return {
    retries,
    fails,
    note: fails
      ? `Overlapping row-level deletes fail OCC validation after ${retries} attempts — writer must abort and re-plan.`
      : `Append-only commits succeed via metadata-only CAS retry (${retries} fast retries, zero Parquet rewrites).`,
  };
}

export function catalogCompareSim({
  catalog = 'rest-polaris',
} = {}) {
  const map = {
    'rest-polaris': { multiEngine: 'Yes (OpenAPI standard)', credVending: 'Built-in short-lived STS/SAS tokens', note: 'Iceberg REST / Apache Polaris decouples engines from storage credentials via vended tokens and multi-table atomic commits.' },
    'glue': { multiEngine: 'AWS-native engines + REST bridge', credVending: 'IAM / Lake Formation', note: 'AWS Glue provides serverless catalog pointers tightly integrated with AWS IAM and Lake Formation.' },
    'hms': { multiEngine: 'Legacy Hive/Spark/Trino', credVending: 'None (broad cluster IAM)', note: 'Hive Metastore works via lock-based/CAS properties but lacks modern credential vending and multi-table REST transactions.' },
  };
  return { catalog, ...(map[catalog] || map['rest-polaris']) };
}

export function deltaLogSim({
  commitsSinceCheckpoint = 8,
  checkpointEvery = 10,
} = {}) {
  const jsonFilesRead = commitsSinceCheckpoint % checkpointEvery;
  const checkpointRead = commitsSinceCheckpoint >= checkpointEvery ? 1 : 0;
  return {
    checkpointRead,
    jsonFilesRead,
    note: `Reader loads ${checkpointRead} Parquet checkpoint + ${jsonFilesRead} incremental _delta_log/*.json files to reconstruct table state.`,
  };
}

export function hudiTableSim({
  tableType = 'mor',
  upsertPct = 10,
} = {}) {
  const writeLat = tableType === 'mor' ? 'Low (appends Avro delta log)' : 'Higher (rewrites Parquet base file)';
  const readLat = tableType === 'mor' ? 'Medium (merges base + delta logs on read)' : 'Fastest (pure Parquet scan)';
  return {
    tableType,
    writeLat,
    readLat,
    note: `Hudi ${tableType.toUpperCase()} indexes keys to file groups (${upsertPct}% upserts): ${writeLat}; ${readLat}.`,
  };
}

export function compactionSim({
  smallFiles = 2000,
  avgFileMB = 2,
  targetMB = 256,
} = {}) {
  const totalMB = smallFiles * avgFileMB;
  const compactedFiles = Math.max(1, Math.ceil(totalMB / Math.max(1, targetMB)));
  const reductionX = Number((smallFiles / compactedFiles).toFixed(1));
  return {
    compactedFiles,
    reductionX,
    note: `Bin-pack compaction merges ${smallFiles.toLocaleString()} × ${avgFileMB} MB files → ${compactedFiles} × ${targetMB} MB files (${reductionX}× fewer S3 GETs & manifest rows).`,
  };
}

export function zOrderSim({
  layout = 'zorder',
  queryDim = 'both',
} = {}) {
  const skipped = {
    'unsorted': { a: 5, b: 5, both: 8 },
    'linear-a': { a: 94, b: 6, both: 94 },
    'zorder': { a: 78, b: 76, both: 92 },
  };
  const pct = (skipped[layout] || skipped['zorder'])[queryDim] || 75;
  return {
    layout,
    queryDim,
    skippedPct: pct,
    note: `${layout} skips ~${pct}% of files on ${queryDim} predicate(s) (linear sort wins 1D, Z-order/Hilbert balances multi-column filtering).`,
  };
}

export function icebergRustScanSim({
  files = 1000,
  prunedPct = 90,
  hasDeletes = true,
} = {}) {
  const scannedFiles = Math.max(1, Math.round(files * (1 - prunedPct / 100)));
  const pipeline = hasDeletes
    ? 'iceberg-rust TableScan → Manifest Prune → Parquet Arrow Stream → Position/DV Delete Filter → DataFusion'
    : 'iceberg-rust TableScan → Manifest Prune → Direct Zero-Copy Parquet Arrow Stream → DataFusion';
  return {
    scannedFiles,
    pipeline,
    note: `Plans ${scannedFiles}/${files} files natively in Rust with zero JVM overhead: ${pipeline}.`,
  };
}
