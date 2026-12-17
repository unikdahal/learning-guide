// Pure simulation models for Module 07 (8 remaining scans & pruning articles).

export const fileReadStages = [
  { stage: '1. Read Footer (last 8B + Thrift FileMetaData)', io: '1 small tail GET (~32 KB)', note: 'Discovers schema, row groups, column offsets, and min/max stats.' },
  { stage: '2. Prune Row Groups & Pages', io: '0 bytes (in-memory metadata)', note: 'Drops row groups whose min/max or Bloom filters cannot match WHERE.' },
  { stage: '3. Issue Coalesced Range Reads', io: 'Projected column byte ranges only', note: 'Skips unreferenced columns and pruned row groups completely.' },
  { stage: '4. Decompress & Decode → Arrow RecordBatch', io: 'CPU: ZSTD/Snappy + RLE/Dict/Dremel', note: 'Produces aligned 8,192-row Arrow batches for downstream operators.' },
];

export function predicatePushdownClassify(expr = 'amount > 100') {
  const map = {
    'amount > 100': { pushable: 'Inexact (Zone Map) + Exact (RowFilter)', reason: 'Min/max prunes entire row groups; surviving groups still re-verify row-by-row unless min > 100 (exact).' },
    'region = "US"': { pushable: 'Inexact (Zone Map + Dictionary + Bloom)', reason: 'Dictionary page and Bloom filter can skip row groups where "US" is absent.' },
    'CAST(ts_str AS DATE) >= 2026-01-01': { pushable: 'Blocked!', reason: 'Non-monotonic / opaque function wrapping column prevents min/max range pushdown.' },
    'amount + fee > 500': { pushable: 'Blocked at single-column stats', reason: 'Multi-column expression cannot be evaluated against single-column min/max without derived bounds.' },
  };
  return map[expr] || map['amount > 100'];
}

export function bloomFalsePositiveRate({ bitsPerKey = 10, hashes = 7 } = {}) {
  // Standard formula: (1 - e^(-k / (m/n)))^k
  const p = Math.pow(1 - Math.exp(-hashes / bitsPerKey), hashes);
  return {
    bitsPerKey,
    hashes,
    fprPct: Number((p * 100).toFixed(3)),
    bytesFor100k: Math.round((100_000 * bitsPerKey) / 8),
  };
}

export function partitionPruningSim({ totalDays = 365, queriedDays = 7, filesPerPartition = 2, overPartitioned = false } = {}) {
  const partitions = overPartitioned ? totalDays * 24 : totalDays; // hourly vs daily
  const keptPartitions = overPartitioned ? queriedDays * 24 : queriedDays;
  const totalFiles = partitions * filesPerPartition;
  const scannedFiles = keptPartitions * filesPerPartition;
  const prunedPct = Number((((totalFiles - scannedFiles) / totalFiles) * 100).toFixed(1));
  return {
    partitions,
    keptPartitions,
    totalFiles,
    scannedFiles,
    prunedPct,
    warning: overPartitioned
      ? 'OVER-PARTITIONING TRAP: 8,760 hourly partitions create tiny files and slow metadata listing!'
      : 'Healthy partition granularity: large Parquet files with crisp pruning.',
  };
}

export function scanLateMatSim({ selectivityPct = 2, payloadMB = 400, filterMB = 20 } = {}) {
  const earlyMB = filterMB + payloadMB;
  const lateMB = Number((filterMB + (payloadMB * selectivityPct) / 100).toFixed(1));
  return {
    earlyMB,
    lateMB,
    savedPct: Number((((earlyMB - lateMB) / earlyMB) * 100).toFixed(1)),
  };
}

export function asyncIoPrefetchSim({ requests = 32, rttMs = 40, concurrency = 8 } = {}) {
  const serialMs = requests * rttMs;
  const concurrentMs = Math.ceil(requests / concurrency) * rttMs;
  return {
    serialMs,
    concurrentMs,
    speedup: Number((serialMs / Math.max(1, concurrentMs)).toFixed(1)),
  };
}

export function coalesceRanges(ranges, maxGapKB = 64) {
  const sorted = [...ranges].sort((a, b) => a[0] - b[0]);
  const merged = [];
  let wastedKB = 0;
  for (const [s, e] of sorted) {
    if (!merged.length || s - merged[merged.length - 1][1] > maxGapKB) {
      merged.push([s, e]);
    } else {
      wastedKB += Math.max(0, s - merged[merged.length - 1][1]);
      merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], e);
    }
  }
  return { originalCount: sorted.length, coalescedCount: merged.length, wastedKB, merged };
}

export function parquetScannerLab({ projection = true, rowGroupPrune = true, pagePrune = true } = {}) {
  let bytesKB = 1200; // 4 row groups × 300 KB (5 cols)
  if (projection) bytesKB = Math.round(bytesKB * 0.25); // 1.25 cols needed
  if (rowGroupPrune) bytesKB = Math.round(bytesKB * 0.5); // 2/4 RGs pruned
  if (pagePrune) bytesKB = Math.round(bytesKB * 0.5); // 50% pages pruned via OffsetIndex
  return {
    bytesKB,
    baselineKB: 1200,
    reductionX: Number((1200 / Math.max(1, bytesKB)).toFixed(1)),
  };
}
