// Pure deterministic simulation models for Module 16 (Distributed joins & aggregation, articles 1–10).

export function broadcastHashJoinSim({
  buildMB = 25,
  probeGB = 200,
  thresholdMB = 64,
  executors = 32,
} = {}) {
  const fits = buildMB <= thresholdMB;
  const netGB = fits ? Number(((buildMB * executors) / 1024).toFixed(2)) : Number((probeGB + buildMB / 1024).toFixed(1));
  return {
    strategy: fits ? 'BroadcastHashJoin' : 'Fallback to Shuffle Join (exceeds threshold)',
    netGB,
    probeShuffled: !fits,
    note: fits
      ? `Build side (${buildMB} MB ≤ ${thresholdMB} MB) broadcasts to ${executors} executors (${netGB} GB total); ${probeGB} GB probe side never shuffles.`
      : `Build side (${buildMB} MB > ${thresholdMB} MB) risks executor OOM if broadcast; falls back to shuffling ${netGB} GB.`,
  };
}

export function shuffleHashJoinSim({
  buildGB = 8,
  probeGB = 120,
  partitions = 64,
  memPerTaskMB = 512,
} = {}) {
  const buildPerPartMB = Math.round((buildGB * 1024) / Math.max(1, partitions));
  const hashTableMB = Math.round(buildPerPartMB * 2.2);
  const fitsInMem = hashTableMB <= memPerTaskMB;
  return {
    buildPerPartMB,
    hashTableMB,
    fitsInMem,
    note: fitsInMem
      ? `Each partition builds a ~${hashTableMB} MB hash table (≤ ${memPerTaskMB} MB budget) — skips sorting the ${probeGB} GB probe side!`
      : `Per-partition hash table (~${hashTableMB} MB) exceeds ${memPerTaskMB} MB task budget — spills or risks OOM without sort-merge fallback.`,
  };
}

export function shuffleSortMergeJoinSim({
  leftGB = 150,
  rightGB = 120,
  partitions = 200,
} = {}) {
  const perPartMB = Math.round(((leftGB + rightGB) * 1024) / Math.max(1, partitions));
  const spillFriendly = true;
  const sortCostFactor = Number((Math.log2(Math.max(2, perPartMB * 1000))).toFixed(1));
  return {
    perPartMB,
    spillFriendly,
    sortCostFactor,
    note: `Each of ${partitions} partitions processes ~${perPartMB} MB via streaming external sort-merge (O(N log N) factor ~${sortCostFactor}), guaranteeing bounded memory with graceful disk spill.`,
  };
}

export function bucketedJoinSim({
  leftBuckets = 64,
  rightBuckets = 64,
  dataGB = 300,
} = {}) {
  const exactMatch = leftBuckets === rightBuckets;
  const multipleMatch = !exactMatch && (Math.max(leftBuckets, rightBuckets) % Math.min(leftBuckets, rightBuckets) === 0);
  const shuffleGB = exactMatch ? 0 : multipleMatch ? 0 : dataGB;
  return {
    compatible: exactMatch || multipleMatch,
    shuffleGB,
    note: exactMatch
      ? `Both tables have ${leftBuckets} matching buckets on the join key — 0 GB shuffled (co-located join)!`
      : multipleMatch
        ? `Bucket counts (${leftBuckets} vs ${rightBuckets}) are integer multiples — Spark coalesces buckets with 0 GB shuffle.`
        : `Incompatible bucket counts (${leftBuckets} vs ${rightBuckets}) force a full ${dataGB} GB shuffle.`,
  };
}

export function storagePartitionedJoinSim({
  leftPartitions = 32,
  rightPartitions = 28,
  spjEnabled = true,
  dataGB = 250,
} = {}) {
  const alignedSplits = Math.max(leftPartitions, rightPartitions);
  const shuffleGB = spjEnabled ? 0 : dataGB;
  return {
    spjEnabled,
    alignedSplits,
    shuffleGB,
    note: spjEnabled
      ? `Iceberg Storage-Partitioned Join aligns ${leftPartitions} and ${rightPartitions} partition keys across ${alignedSplits} grouped splits with 0 GB shuffle.`
      : `Without SPJ, mismatched Iceberg partition sets force a full ${dataGB} GB shuffle before joining.`,
  };
}

export function skewMetricsSim({
  medianTaskSec = 8,
  p95TaskSec = 14,
  maxTaskSec = 240,
} = {}) {
  const skewRatio = Number((maxTaskSec / Math.max(1, medianTaskSec)).toFixed(1));
  const severity = skewRatio >= 10 ? 'Severe skew straggler' : skewRatio >= 3 ? 'Moderate skew' : 'Balanced';
  return {
    skewRatio,
    severity,
    wastedSlotPct: Math.min(99, Math.round((1 - medianTaskSec / Math.max(1, maxTaskSec)) * 100)),
    note: `Max/Median ratio is ${skewRatio}× (${severity}): 99% of cluster slots sit idle for ~${Math.min(99, Math.round((1 - medianTaskSec / Math.max(1, maxTaskSec)) * 100))}% of stage wall time.`,
  };
}

export function saltingSkewSim({
  hotKeyMB = 2048,
  dimMatchMB = 12,
  saltFactor = 16,
} = {}) {
  const maxSplitMB = Math.round(hotKeyMB / Math.max(1, saltFactor));
  const replicatedDimMB = dimMatchMB * saltFactor;
  return {
    saltFactor,
    maxSplitMB,
    replicatedDimMB,
    note: `Salt factor ${saltFactor}× splits the ${hotKeyMB} MB hot key into ${saltFactor} tasks of ${maxSplitMB} MB each, replicating ${dimMatchMB} MB → ${replicatedDimMB} MB on the build side.`,
  };
}

export function distAggregationSim({
  rawRowsM = 500,
  distinctGroups = 5000,
  twoPhase = true,
  mappers = 100,
} = {}) {
  const shuffledRowsM = twoPhase
    ? Number(((Math.min(rawRowsM * 1_000_000, distinctGroups * mappers)) / 1_000_000).toFixed(2))
    : rawRowsM;
  const reductionX = Number((rawRowsM / Math.max(0.01, shuffledRowsM)).toFixed(1));
  return {
    twoPhase,
    shuffledRowsM,
    reductionX,
    note: twoPhase
      ? `Map-side partial agg collapses ${rawRowsM}M rows → ${shuffledRowsM}M shuffled rows (${reductionX}× network reduction).`
      : `Single-phase agg shuffles all ${rawRowsM}M raw rows across the network before aggregating.`,
  };
}

export function distDistinctSim({
  distinctCols = 3,
  rawRowsM = 100,
  method = 'exact-expand',
} = {}) {
  if (method === 'hll') {
    return {
      method: 'HyperLogLog++ (Approximate)',
      shuffledRowsM: 0.05,
      errorPct: '~0.8% relative error',
      note: `Merges fixed 16 KB HLL sketches per group across all ${distinctCols} columns — zero row expansion!`,
    };
  }
  const expandedM = rawRowsM * distinctCols;
  return {
    method: 'Exact Multi-Distinct (Expand + 2-Stage)',
    shuffledRowsM: expandedM,
    errorPct: '0% (exact)',
    note: `Expand operator duplicates each input row ${distinctCols}× (${expandedM}M rows) tagged by group ID so all ${distinctCols} DISTINCT columns compute in one shuffle.`,
  };
}

export function distSortSim({
  dataGB = 200,
  partitions = 100,
  sampleRatePct = 1,
} = {}) {
  const sampleGB = Number(((dataGB * sampleRatePct) / 100).toFixed(2));
  const boundaries = Math.max(1, partitions - 1);
  const perReducerGB = Number((dataGB / Math.max(1, partitions)).toFixed(2));
  return {
    sampleGB,
    boundaries,
    perReducerGB,
    note: `Reservoir-samples ${sampleGB} GB (${sampleRatePct}%) to pick ${boundaries} quantile boundaries, then range-shuffles ~${perReducerGB} GB/reducer for globally ordered output.`,
  };
}
