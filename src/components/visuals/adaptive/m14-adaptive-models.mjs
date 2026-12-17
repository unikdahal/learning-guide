// Pure deterministic simulation models for Module 14 (Adaptive & runtime optimization, all 12 articles).

export function runtimeAdaptCaseSim({
  estMB = 15,
  actualMB = 800,
  adaptEnabled = true,
} = {}) {
  const errX = Number((Math.max(estMB, actualMB) / Math.max(1, Math.min(estMB, actualMB))).toFixed(1));
  if (!adaptEnabled) {
    return {
      errX,
      outcome: actualMB > 100 && estMB <= 64 ? 'OOM / severe straggler (committed to wrong broadcast)' : 'Suboptimal static plan',
      note: `Compile-time estimate (${estMB} MB) is off by ${errX}× from actual (${actualMB} MB); static plan cannot recover.`,
    };
  }
  return {
    errX,
    outcome: actualMB <= 64 ? 'Adapted → BroadcastHashJoin' : 'Adapted → Shuffle Hash / SortMergeJoin',
    note: `Observes exact ${actualMB} MB at stage barrier (overcoming ${errX}× estimation error) and picks the safe physical strategy.`,
  };
}

export function sparkAqeStageSim({
  stageOutMB = 18,
  broadcastThresholdMB = 32,
  skewRatio = 8,
} = {}) {
  const actions = [];
  if (stageOutMB <= broadcastThresholdMB) {
    actions.push(`Convert SortMergeJoin → BroadcastHashJoin (${stageOutMB} MB ≤ ${broadcastThresholdMB} MB)`);
  } else {
    actions.push(`Keep SortMergeJoin (${stageOutMB} MB > ${broadcastThresholdMB} MB)`);
  }
  if (skewRatio >= 5) {
    actions.push(`Split skewed partition (${skewRatio}× median) into ${Math.ceil(skewRatio / 2)} sub-tasks`);
  }
  actions.push('Coalesce tiny post-shuffle partitions to 64 MB target');
  return {
    actionsCount: actions.length,
    summary: actions.join(' · '),
  };
}

export function coalescePartitionsSim({
  initialParts = 200,
  totalDataMB = 128,
  targetPartMB = 64,
  coalesce = true,
} = {}) {
  const finalParts = coalesce ? Math.max(1, Math.ceil(totalDataMB / Math.max(1, targetPartMB))) : initialParts;
  const overheadMs = finalParts * 12;
  const savedTasks = initialParts - finalParts;
  return {
    initialParts,
    finalParts,
    savedTasks,
    overheadMs,
    note: coalesce
      ? `Merges ${initialParts} tiny (${(totalDataMB / initialParts).toFixed(2)} MB) partitions into ${finalParts} × ~${targetPartMB} MB tasks, cutting scheduler overhead from ${initialParts * 12} ms to ${overheadMs} ms.`
      : `Runs ${initialParts} tiny tasks (~${(totalDataMB / initialParts).toFixed(2)} MB each), burning ${overheadMs} ms in task launch and small-file overhead.`,
  };
}

export function skewJoinSplitSim({
  medianMB = 64,
  skewedMB = 1024,
  targetSplitMB = 128,
  splitEnabled = true,
} = {}) {
  const skewFactor = Number((skewedMB / Math.max(1, medianMB)).toFixed(1));
  const splits = splitEnabled ? Math.max(1, Math.ceil(skewedMB / targetSplitMB)) : 1;
  const maxTaskMB = Math.round(skewedMB / splits);
  const stragglerSec = Number((maxTaskMB / 40).toFixed(1));
  return {
    skewFactor,
    splits,
    maxTaskMB,
    stragglerSec,
    note: splitEnabled
      ? `Detects ${skewFactor}× skew (${skewedMB} MB vs ${medianMB} MB median); splits into ${splits} sub-partitions (${maxTaskMB} MB max, ~${stragglerSec}s tail) and replicates the matching partner slice.`
      : `No split: single straggler processes ${skewedMB} MB (${stragglerSec}s tail latency) while sibling tasks idle.`,
  };
}

export function runtimeJoinSwitchSim({
  estBuildMB = 500,
  actualBuildMB = 20,
  thresholdMB = 32,
  aqeEnabled = true,
} = {}) {
  const switched = aqeEnabled && actualBuildMB <= thresholdMB;
  const probeShuffleMB = switched ? 0 : 4096;
  return {
    switched,
    strategy: switched ? 'BroadcastHashJoin (switched at runtime)' : 'SortMergeJoin (static)',
    probeShuffleMB,
    note: switched
      ? `Actual build side is ${actualBuildMB} MB (≤ ${thresholdMB} MB threshold); AQE cancels 4,096 MB probe shuffle and broadcasts build side!`
      : `Keeps SortMergeJoin and shuffles ${probeShuffleMB} MB on the probe side.`,
  };
}

export function runtimeFilterImpactSim({
  probeRowsM = 100,
  buildMatchPct = 4,
  rfEnabled = true,
} = {}) {
  const rowsIntoJoinM = rfEnabled ? Number(((probeRowsM * buildMatchPct) / 100).toFixed(1)) : probeRowsM;
  const prunedPct = rfEnabled ? 100 - buildMatchPct : 0;
  return {
    rfEnabled,
    rowsIntoJoinM,
    prunedPct,
    note: rfEnabled
      ? `Runtime filter built from join build keys drops ${prunedPct}% of probe rows early — only ${rowsIntoJoinM}M of ${probeRowsM}M reach the hash probe.`
      : `All ${probeRowsM}M probe rows flow through the pipeline and probe the hash table before non-matches are discarded.`,
  };
}

export function runtimeFilterTypeSim({
  distinctKeys = 5000,
  type = 'bloom',
} = {}) {
  if (type === 'minmax') {
    return {
      type: 'Min/Max Range',
      bytes: 16,
      precision: 'Coarse (only prunes values outside [min, max])',
      note: '16 bytes total, O(1) to build and push into Parquet zone maps, but useless if keys span the whole domain sparsely.',
    };
  }
  if (type === 'inlist') {
    const bytes = distinctKeys * 8;
    const viable = distinctKeys <= 1024;
    return {
      type: 'Exact IN-List',
      bytes,
      precision: '100% exact (zero false positives)',
      note: viable
        ? `${distinctKeys} keys (${(bytes / 1024).toFixed(1)} KB): exact pruning with zero false positives.`
        : `${distinctKeys} keys (${(bytes / 1024).toFixed(1)} KB) exceeds typical IN-list cap (1,024); degrade to Bloom filter!`,
    };
  }
  // bloom (~10 bits/key for ~1% FPR)
  const bytes = Math.round((distinctKeys * 10) / 8);
  return {
    type: 'Split-Block Bloom Filter',
    bytes,
    precision: '~1% false-positive rate (SIMD-friendly)',
    note: `${distinctKeys} keys fit in ${(bytes / 1024).toFixed(1)} KB (~10 bits/key), pruning ~99% of non-matching probe rows in L2 cache.`,
  };
}

export function storagePushdownRfSim({
  level = 'row-group',
  totalGB = 20,
  survivingPct = 10,
} = {}) {
  const levels = {
    'post-scan': { ioGB: totalGB, decodeGB: totalGB, note: 'Reads and decodes all 20 GB from Parquet, filtering only in memory above the scan.' },
    'page-dict': { ioGB: Number((totalGB * 0.45).toFixed(1)), decodeGB: Number((totalGB * (survivingPct / 100)).toFixed(1)), note: 'Skips Parquet pages and dictionary blocks that fail the Bloom/MinMax runtime filter.' },
    'row-group': { ioGB: Number((totalGB * (survivingPct / 100)).toFixed(1)), decodeGB: Number((totalGB * (survivingPct / 100)).toFixed(1)), note: 'Skips entire Parquet row groups (and Iceberg files) using Min/Max + Bloom metadata — zero network I/O for 90% of data!' },
  };
  return { level, ...(levels[level] || levels['row-group']) };
}

export function dynamicPartitionPruningSim({
  totalPartitions = 365,
  matchedPartitions = 14,
  mbPerPart = 256,
  dppEnabled = true,
} = {}) {
  const scannedParts = dppEnabled ? matchedPartitions : totalPartitions;
  const scannedGB = Number(((scannedParts * mbPerPart) / 1024).toFixed(1));
  const savedPct = dppEnabled ? Math.round((1 - matchedPartitions / totalPartitions) * 100) : 0;
  return {
    scannedParts,
    scannedGB,
    savedPct,
    note: dppEnabled
      ? `Dimension filter emits ${matchedPartitions} date keys at runtime → prunes ${totalPartitions - matchedPartitions} fact partitions (-${savedPct}% I/O, scans ${scannedGB} GB).`
      : `Static planner cannot prune fact partitions from a join filter → scans all ${totalPartitions} partitions (${scannedGB} GB).`,
  };
}

export function adaptiveAggregationSim({
  inputRowsK = 1000,
  distinctGroupsK = 850,
  threshold = 0.5,
} = {}) {
  const reductionRatio = Number((1 - distinctGroupsK / Math.max(1, inputRowsK)).toFixed(2));
  const bypass = reductionRatio < threshold;
  return {
    reductionRatioPct: Math.round(reductionRatio * 100),
    mode: bypass ? 'Bypass partial hash agg (stream directly to shuffle)' : 'Keep partial hash agg (high reduction)',
    note: bypass
      ? `Observed reduction (${Math.round(reductionRatio * 100)}%) is below ${Math.round(threshold * 100)}% threshold; bypassing partial hash table saves CPU and memory.`
      : `Observed reduction (${Math.round(reductionRatio * 100)}%) shrinks shuffle traffic heavily; partial aggregation stays active.`,
  };
}

export function midQueryReoptSim({
  checkpoint = 'stage-barrier',
  errorX = 40,
} = {}) {
  const map = {
    'none': { overheadPct: 0, recovery: 'None — bad plan runs to completion', note: 'Lowest planning overhead, worst tail latency under 40× estimation error.' },
    'stage-barrier': { overheadPct: 2, recovery: 'High — re-plans remaining DAG between shuffle barriers (AQE / Eddies-lite)', note: 'Piggybacks on existing shuffle materialization with ~2% overhead and zero wasted work.' },
    'mid-pipeline-abort': { overheadPct: 12, recovery: 'Very high — checkpoints/restarts operator mid-stream (Rio / POP)', note: 'Can rescue even single-stage plans, at the cost of extra checkpointing or discarded partial state.' },
  };
  return { checkpoint, errorX, ...(map[checkpoint] || map['stage-barrier']) };
}

export function evalAdaptiveHonestSim({
  workload = 'skewed-join',
  adaptiveOn = true,
} = {}) {
  const cases = {
    'skewed-join': { offMs: 18500, onMs: 3200, verdict: 'Big win (5.8× faster): skew splitting removes the straggler.' },
    'uniform-fast-point': { offMs: 42, onMs: 55, verdict: 'Small regression (-31%): runtime filter build + AQE barrier adds 13 ms overhead on an already tiny query.' },
    'high-card-agg': { offMs: 4800, onMs: 2900, verdict: 'Solid win (1.7× faster): adaptive bypass avoids wasted partial hash table probes.' },
  };
  const c = cases[workload] || cases['skewed-join'];
  return {
    workload,
    latencyMs: adaptiveOn ? c.onMs : c.offMs,
    speedup: Number((c.offMs / c.onMs).toFixed(2)),
    verdict: c.verdict,
  };
}
