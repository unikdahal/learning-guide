// Pure deterministic simulation models for Module 11 (Memory management & spilling, articles 3–12).

export function accountingVsEnforcement({
  trackedMB = 400,
  heapOverheadPct = 20,
  untrackedBufferMB = 96,
  limitMB = 512,
} = {}) {
  const heapOverheadMB = Math.round((trackedMB * heapOverheadPct) / 100);
  const actualRssMB = trackedMB + heapOverheadMB + untrackedBufferMB;
  const gapMB = actualRssMB - trackedMB;
  const trackedPct = Math.round((trackedMB / limitMB) * 100);
  const rssPct = Math.round((actualRssMB / limitMB) * 100);
  let status;
  if (actualRssMB > limitMB && trackedMB <= limitMB) {
    status = 'Silent OOM risk: tracked bytes look safe, but RSS breaches cgroup limit';
  } else if (trackedMB > limitMB) {
    status = 'Hard enforcement triggers spill or graceful query abort before OS OOM killer';
  } else {
    status = 'Within both accounting and OS RSS budget';
  }
  return {
    trackedMB,
    heapOverheadMB,
    untrackedBufferMB,
    actualRssMB,
    gapMB,
    trackedPct,
    rssPct,
    oomKilled: actualRssMB > limitMB && trackedMB <= limitMB,
    status,
  };
}

export function memoryAdaptiveOperator({
  inputMB = 800,
  budgetMB = 256,
  strategy = 'adaptive',
} = {}) {
  const fits = inputMB <= budgetMB;
  if (strategy === 'fixed-in-memory') {
    return {
      succeeded: fits,
      spilledMB: 0,
      passes: fits ? 1 : 0,
      mode: fits ? 'In-memory hash' : 'OOM failure (no fallback)',
      note: fits
        ? 'Input fits inside budget; zero disk I/O.'
        : `Required ${inputMB} MB exceeds ${budgetMB} MB fixed budget; operator aborts.`,
    };
  }
  if (strategy === 'always-external') {
    const spilledMB = inputMB;
    const passes = Math.max(2, Math.ceil(Math.log2(Math.max(2, inputMB / Math.max(32, budgetMB)))) + 1);
    return {
      succeeded: true,
      spilledMB,
      passes,
      mode: 'Pre-emptive external sort/hash',
      note: `Always spills ${spilledMB} MB across ${passes} passes even when input fits in RAM.`,
    };
  }
  // adaptive
  if (fits) {
    return {
      succeeded: true,
      spilledMB: 0,
      passes: 1,
      mode: 'In-memory fast path',
      note: 'Stays purely in RAM while below budget; zero spill overhead.',
    };
  }
  const excessMB = inputMB - budgetMB;
  const partitions = Math.max(2, Math.ceil((inputMB * 1.25) / Math.max(32, budgetMB)));
  return {
    succeeded: true,
    spilledMB: excessMB,
    passes: 2,
    partitions,
    mode: `Adaptive switch → ${partitions}-way partitioned spill`,
    note: `Runs in RAM up to ${budgetMB} MB, then spills ${excessMB} MB across ${partitions} partitions and completes cleanly.`,
  };
}

export function spillIoThroughput({
  spillGB = 8,
  codec = 'lz4',
  diskMBps = 1500,
  cpuCores = 4,
} = {}) {
  const codecs = {
    none: { ratio: 1.0, compMBpsPerCore: 100000, decompMBpsPerCore: 100000, label: 'Uncompressed Arrow IPC' },
    lz4: { ratio: 0.48, compMBpsPerCore: 750, decompMBpsPerCore: 2800, label: 'Arrow IPC + LZ4' },
    zstd: { ratio: 0.30, compMBpsPerCore: 220, decompMBpsPerCore: 1100, label: 'Arrow IPC + Zstd (lvl 3)' },
  };
  const c = codecs[codec] || codecs.lz4;
  const rawMB = spillGB * 1024;
  const onDiskMB = Math.round(rawMB * c.ratio);
  const writeIoSec = onDiskMB / diskMBps;
  const readIoSec = onDiskMB / diskMBps;
  const compCpuSec = codec === 'none' ? 0 : rawMB / (c.compMBpsPerCore * cpuCores);
  const decompCpuSec = codec === 'none' ? 0 : rawMB / (c.decompMBpsPerCore * cpuCores);
  const writeStageSec = Math.max(writeIoSec, compCpuSec);
  const readStageSec = Math.max(readIoSec, decompCpuSec);
  const totalSec = Number((writeStageSec + readStageSec).toFixed(2));
  const bottleneck =
    compCpuSec > writeIoSec || decompCpuSec > readIoSec ? 'CPU-bound compression' : 'Disk I/O-bound';
  return {
    codec: c.label,
    rawMB,
    onDiskMB,
    savedPct: Math.round((1 - c.ratio) * 100),
    totalSec,
    bottleneck,
  };
}

export function spillPolicySim({
  poolMB = 512,
  opAMB = 340,
  opBMB = 260,
  policy = 'largest-first',
} = {}) {
  const deficitMB = Math.max(0, opAMB + opBMB - poolMB);
  if (deficitMB === 0) {
    return {
      deficitMB: 0,
      spillAMB: 0,
      spillBMB: 0,
      victim: 'None',
      note: 'Combined demand fits inside the memory pool; zero spill needed.',
    };
  }
  if (policy === 'largest-first') {
    const spillAMB = Math.min(opAMB, deficitMB);
    const spillBMB = deficitMB - spillAMB;
    return {
      deficitMB,
      spillAMB,
      spillBMB,
      victim: 'Largest consumer (Op A)',
      note: `Spills ${spillAMB} MB from Op A first to maximize reclaimed headroom per disk write.`,
    };
  }
  if (policy === 'fair-share') {
    const share = Math.floor(poolMB / 2);
    const spillAMB = Math.max(0, opAMB - share);
    const spillBMB = Math.max(0, opBMB - share);
    return {
      deficitMB,
      spillAMB,
      spillBMB,
      victim: 'Both capped at fair share',
      note: `Each operator capped at ${share} MB; Op A spills ${spillAMB} MB and Op B spills ${spillBMB} MB.`,
    };
  }
  // youngest-first (Op B)
  const spillBMB = Math.min(opBMB, deficitMB);
  const spillAMB = deficitMB - spillBMB;
  return {
    deficitMB,
    spillAMB,
    spillBMB,
    victim: 'Youngest operator (Op B)',
    note: `Protects nearly-finished Op A; forces Op B to spill ${spillBMB} MB first.`,
  };
}

export function allocatorFragmentation({
  liveMB = 512,
  allocPattern = 'mixed-strings',
  allocator = 'jemalloc',
} = {}) {
  const patternFactor = {
    'fixed-vectors': 1.0,
    'mixed-strings': 1.35,
    'tiny-nodes': 1.65,
  }[allocPattern] || 1.25;
  const allocProps = {
    glibc: { fragOverhead: 0.34, lockContention: 'High (arena lock stalls)', purgeRate: 'Slow madvise' },
    jemalloc: { fragOverhead: 0.12, lockContention: 'Low (per-CPU arenas + tcache)', purgeRate: 'Fast dirty-page decay' },
    mimalloc: { fragOverhead: 0.09, lockContention: 'Very low (thread-local segments)', purgeRate: 'Immediate eager purge' },
  };
  const a = allocProps[allocator] || allocProps.jemalloc;
  const rssMB = Math.round(liveMB * (1 + a.fragOverhead * patternFactor));
  const wastedMB = rssMB - liveMB;
  const overheadPct = Math.round((wastedMB / liveMB) * 100);
  return {
    allocator,
    liveMB,
    rssMB,
    wastedMB,
    overheadPct,
    lockContention: a.lockContention,
    purgeRate: a.purgeRate,
  };
}

export function bufferPoolEviction({
  frames = 64,
  workload = 'hot-index-plus-scan',
  policy = 'lru-k',
} = {}) {
  const baseRates = {
    'uniform-hotset': { lru: 0.92, clock: 0.90, 'lru-k': 0.93 },
    'hot-index-plus-scan': { lru: 0.28, clock: 0.41, 'lru-k': 0.84 },
    'sequential-only': { lru: 0.02, clock: 0.02, 'lru-k': 0.04 },
  };
  const sizeBoost = Math.min(0.06, Math.max(-0.08, (frames - 64) / 640));
  const rawRate = ((baseRates[workload] || baseRates['hot-index-plus-scan'])[policy] ?? 0.5) + sizeBoost;
  const hitRatePct = Math.max(1, Math.min(99, Math.round(rawRate * 100)));
  const diskReadsPer1k = Math.round(1000 * (1 - hitRatePct / 100));
  const polluted = workload === 'hot-index-plus-scan' && policy === 'lru';
  return {
    frames,
    workload,
    policy,
    hitRatePct,
    diskReadsPer1k,
    polluted,
    note: polluted
      ? 'Sequential scan pages flood the MRU head and evict hot index pages (cache pollution).'
      : 'Hot working set survives scan bursts with high buffer hit rate.',
  };
}

export function jvmOffHeapBoundary({
  containerGB = 16,
  heapRatio = 0.5,
  nativeEngine = 'spark-comet',
} = {}) {
  const osReserveGB = Number((containerGB * 0.1).toFixed(1));
  const usableGB = containerGB - osReserveGB;
  const heapGB = Number((usableGB * heapRatio).toFixed(1));
  const offHeapGB = Number((usableGB - heapGB).toFixed(1));
  const gcRisk =
    heapGB > 10 ? 'High (long G1/full-GC pauses under high object churn)' :
    heapGB > 6 ? 'Moderate (periodic G1 mixed-GC pauses)' :
    'Low (compact heap, short pause times)';
  const nativeHeadroom =
    nativeEngine === 'spark-comet'
      ? `Off-heap ${offHeapGB} GB feeds DataFusion/Arrow native pools directly via unified MemoryManager.`
      : `Pure JVM Spark leaves ${offHeapGB} GB mostly for Tungsten unsafe pages and Netty direct buffers.`;
  return {
    containerGB,
    osReserveGB,
    heapGB,
    offHeapGB,
    gcRisk,
    nativeHeadroom,
  };
}

export function oomFailureDiagnoser({
  cause = 'key-skew',
  budgetGB = 4,
  skewFactor = 8,
} = {}) {
  const cases = {
    'key-skew': {
      peakGB: Number((budgetGB * (0.4 + 0.15 * skewFactor)).toFixed(1)),
      symptom: 'One partition stalls at 99% while other 199 tasks finish in seconds, then executor dies with OOM.',
      fix: 'Enable skewed-join splitting / salting or spillable partitioned hash join.',
    },
    'unbounded-state': {
      peakGB: Number((budgetGB * 1.85).toFixed(1)),
      symptom: 'Memory climbs monotonically over time in a streaming join or unbounded GROUP BY without watermark/TTL.',
      fix: 'Add event-time watermarks, state TTL, or RocksDB/disk-backed state store.',
    },
    'cardinality-underest': {
      peakGB: Number((budgetGB * 2.4).toFixed(1)),
      symptom: 'Planner picks broadcast hash join thinking build side is 5 MB; actual build side is 6 GB.',
      fix: 'Refresh table stats/histograms, disable risky broadcast thresholds, or use AQE runtime plan switching.',
    },
    'untracked-native': {
      peakGB: Number((budgetGB * 1.45).toFixed(1)),
      symptom: 'Engine reports 65% pool usage right before Linux cgroup OOM-killer sends SIGKILL (exit 137).',
      fix: 'Account Arrow/JNI/decompression buffers inside MemoryPool and leave 15–20% cgroup RSS headroom.',
    },
  };
  const c = cases[cause] || cases['key-skew'];
  return {
    cause,
    budgetGB,
    peakGB: c.peakGB,
    overBudget: c.peakGB > budgetGB,
    symptom: c.symptom,
    fix: c.fix,
  };
}

export function concurrentMemorySharing({
  clusterGB = 64,
  activeQueries = 8,
  heavyQueryGB = 24,
  policy = 'admission-plus-fair',
} = {}) {
  if (policy === 'unbounded') {
    const demandGB = heavyQueryGB + (activeQueries - 1) * 8;
    return {
      admitted: activeQueries,
      queued: 0,
      perQueryCapGB: clusterGB,
      thrashing: demandGB > clusterGB,
      note: demandGB > clusterGB
        ? `Total demand (${demandGB} GB) exceeds ${clusterGB} GB; all ${activeQueries} queries thrash spill disk simultaneously.`
        : `Fits within ${clusterGB} GB for now, but one spike will trigger cluster-wide OOM.`,
    };
  }
  const perQueryCapGB = Number((clusterGB / Math.max(1, Math.min(activeQueries, 6))).toFixed(1));
  const admitted = Math.min(activeQueries, Math.max(1, Math.floor(clusterGB / 10)));
  const queued = Math.max(0, activeQueries - admitted);
  return {
    admitted,
    queued,
    perQueryCapGB,
    thrashing: false,
    note: `Admits ${admitted} queries (${queued} queued) with ${perQueryCapGB} GB fair cap each; prevents disk thrashing.`,
  };
}

export function spillingHashJoinLab({
  buildRowsK = 400,
  probeRowsK = 1200,
  memLimitMB = 16,
  partitions = 8,
} = {}) {
  const bytesPerBuildRow = 64;
  const bytesPerProbeRow = 48;
  const totalBuildMB = Number(((buildRowsK * 1000 * bytesPerBuildRow) / (1024 * 1024)).toFixed(1));
  const partBuildMB = Number((totalBuildMB / partitions).toFixed(2));
  const fitsWhole = totalBuildMB <= memLimitMB;
  const spilledPartitions = fitsWhole ? 0 : Math.max(1, partitions - Math.floor(memLimitMB / Math.max(0.5, partBuildMB)));
  const spillBuildMB = fitsWhole ? 0 : Number((spilledPartitions * partBuildMB).toFixed(1));
  const spillProbeMB = fitsWhole
    ? 0
    : Number((((probeRowsK * 1000 * bytesPerProbeRow) / (1024 * 1024)) * (spilledPartitions / partitions)).toFixed(1));
  const totalSpillIoMB = Number(((spillBuildMB + spillProbeMB) * 2).toFixed(1)); // write + read back
  const partFitsOnReplay = partBuildMB <= memLimitMB;
  return {
    totalBuildMB,
    partBuildMB,
    fitsWhole,
    spilledPartitions,
    spillBuildMB,
    spillProbeMB,
    totalSpillIoMB,
    partFitsOnReplay,
    note: fitsWhole
      ? `Entire ${totalBuildMB} MB build side fits in ${memLimitMB} MB RAM — zero partitions spilled.`
      : partFitsOnReplay
        ? `Spills ${spilledPartitions}/${partitions} partitions (${totalSpillIoMB} MB total write+read I/O); each spilled partition (${partBuildMB} MB) fits in ${memLimitMB} MB during replay.`
        : `Partition size (${partBuildMB} MB) still exceeds ${memLimitMB} MB — increase partitions or trigger recursive partitioning!`,
  };
}
