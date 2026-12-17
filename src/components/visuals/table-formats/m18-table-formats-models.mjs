// Pure deterministic simulation models for Module 18 (Table formats, articles 1–4).

export function tableFormatGapSim({
  files = 50000,
  mode = 'iceberg',
} = {}) {
  if (mode === 'raw-dir') {
    return {
      listCalls: Math.ceil(files / 1000),
      atomicCommit: false,
      schemaEvolution: 'Unsafe (column-position breaks / partial reads)',
      note: `Raw S3 directory requires ${Math.ceil(files / 1000)} LIST calls, exposes half-written files to concurrent readers, and lacks atomic swaps.`,
    };
  }
  return {
    listCalls: 0,
    atomicCommit: true,
    schemaEvolution: 'Full field-ID based evolution + atomic snapshot swap',
    note: `Table format reads 1 metadata pointer + manifest list (0 S3 LIST calls), guaranteeing ACID snapshot isolation across ${files.toLocaleString()} files.`,
  };
}

export function icebergTreeSim({
  manifests = 12,
  filesPerManifest = 500,
  prunedManifestPct = 80,
} = {}) {
  const totalFiles = manifests * filesPerManifest;
  const keptManifests = Math.max(1, Math.round(manifests * (1 - prunedManifestPct / 100)));
  const openedFiles = keptManifests * Math.round(filesPerManifest * 0.2);
  return {
    totalFiles,
    keptManifests,
    openedFiles,
    note: `Metadata tree prunes ${manifests} manifests → ${keptManifests} kept, inspecting only ~${openedFiles.toLocaleString()} of ${totalFiles.toLocaleString()} data files.`,
  };
}

export function snapshotTimeTravelSim({
  snapshots = 24,
  selectedId = 18,
  expireOlderThan = 10,
} = {}) {
  const expired = selectedId < expireOlderThan;
  const retainedSnapshots = Math.max(1, snapshots - expireOlderThan + 1);
  return {
    expired,
    retainedSnapshots,
    note: expired
      ? `Snapshot #${selectedId} was expired (< #${expireOlderThan}) — its unreferenced data files were garbage-collected; time travel fails.`
      : `Snapshot #${selectedId} is immutable and active (${retainedSnapshots} snapshots retained) — reader gets exact point-in-time isolation.`,
  };
}

export function manifestPruningSim({
  totalFiles = 10000,
  partKeepPct = 10,
  colBoundKeepPct = 20,
} = {}) {
  const afterPart = Math.max(1, Math.round((totalFiles * partKeepPct) / 100));
  const afterCol = Math.max(1, Math.round((afterPart * colBoundKeepPct) / 100));
  const skippedPct = Number(((1 - afterCol / totalFiles) * 100).toFixed(2));
  return {
    afterPart,
    afterCol,
    skippedPct,
    note: `Partition summaries prune ${totalFiles.toLocaleString()} → ${afterPart.toLocaleString()} files; column lower/upper bounds prune further to ${afterCol.toLocaleString()} files (${skippedPct}% skipped before opening Parquet!).`,
  };
}
