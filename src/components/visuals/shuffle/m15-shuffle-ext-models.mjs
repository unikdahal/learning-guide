// Pure deterministic simulation models for Module 15 extended (articles 9–18).

export function remoteShuffleSim({
  executors = 64,
  shuffleGB = 400,
  spotPreemptionPct = 15,
  mode = 'celeborn',
} = {}) {
  const localDiskPerExecGB = mode === 'local-disk' ? Number((shuffleGB / Math.max(1, executors)).toFixed(1)) : 0;
  const recomputePct = mode === 'local-disk' ? spotPreemptionPct * 2 : 0;
  const networkHops = mode === 'local-disk' ? 1 : 2;
  return {
    mode,
    localDiskPerExecGB,
    recomputePct,
    networkHops,
    note: mode === 'local-disk'
      ? `Local shuffle requires ~${localDiskPerExecGB} GB/executor disk and triggers ~${recomputePct}% map recomputation under ${spotPreemptionPct}% spot preemptions.`
      : `Remote shuffle (${mode}) decouples shuffle storage from compute: 0 GB local executor disk and 0% recomputation on executor preemption, at the cost of ${networkHops} network hops.`,
  };
}

export function exchangeModeSim({
  mode = 'pipelined',
  stages = 4,
  workerCrash = false,
} = {}) {
  if (mode === 'pipelined') {
    return {
      mode: 'Pipelined (Streaming)',
      firstRowMs: 45,
      recoveryScope: workerCrash ? 'Full query restart (100% lost)' : 'No failure',
      diskWriteGB: 0,
      note: workerCrash
        ? 'Lowest latency (45 ms TTFR, 0 GB disk spill), but a mid-query worker crash aborts and restarts the entire query.'
        : 'All 4 stages stream Arrow batches concurrently over TCP with zero disk materialization.',
    };
  }
  if (mode === 'materialized') {
    return {
      mode: 'Materialized (Blocking Stages)',
      firstRowMs: stages * 650,
      recoveryScope: workerCrash ? 'Single failed task retry (~2% work)' : 'No failure',
      diskWriteGB: stages * 40,
      note: workerCrash
        ? 'Upstream stages are materialized to shuffle storage, so a worker crash retries only the lost tasks instead of restarting the query.'
        : `Each of the ${stages} stages finishes writing shuffle files before the next starts, trading TTFR for fault tolerance and AQE.`,
    };
  }
  return {
    mode: 'Hybrid (Spooling / Adaptive Blocking)',
    firstRowMs: Math.round(stages * 220),
    recoveryScope: workerCrash ? 'Checkpoint stage retry (~25% work)' : 'No failure',
    diskWriteGB: stages * 12,
    note: 'Streams within memory-safe sub-DAGs while materializing at heavy join boundaries for bounded fault recovery.',
  };
}

export function backpressureSim({
  producerMBs = 800,
  consumerMBs = 250,
  bufferCapMB = 64,
  creditFlowControl = true,
} = {}) {
  const gapMBs = Math.max(0, producerMBs - consumerMBs);
  const peakMemMB = creditFlowControl ? bufferCapMB : Math.min(4096, bufferCapMB + gapMBs * 5);
  const oomRisk = !creditFlowControl && peakMemMB > 512;
  const effectiveMBs = Math.min(producerMBs, consumerMBs);
  return {
    effectiveMBs,
    peakMemMB,
    oomRisk,
    note: creditFlowControl
      ? `Credit-based flow control caps receiver memory at ${bufferCapMB} MB and throttles producer to ${effectiveMBs} MB/s.`
      : `Without backpressure, producer outruns consumer by ${gapMBs} MB/s, ballooning receiver queues to ${peakMemMB} MB${oomRisk ? ' (OOM risk!)' : ''}.`,
  };
}

export function broadcastExchangeSim({
  tableMB = 40,
  executors = 64,
  topology = 'torrent',
} = {}) {
  const totalNetMB = tableMB * executors;
  const driverBottleneckMB = topology === 'driver-star' ? totalNetMB : tableMB * 2;
  const estMs = topology === 'driver-star'
    ? Math.round((driverBottleneckMB / 1200) * 1000)
    : Math.round((tableMB * Math.log2(Math.max(2, executors)) / 1200) * 1000);
  return {
    topology,
    driverBottleneckMB,
    totalNetMB,
    estMs,
    note: topology === 'driver-star'
      ? `Driver unicasts ${tableMB} MB × ${executors} = ${totalNetMB} MB sequentially, saturating the driver NIC (~${estMs} ms).`
      : `BitTorrent / tree broadcast spreads chunks peer-to-peer in O(log N) rounds (~${estMs} ms), keeping driver egress bounded (~${driverBottleneckMB} MB).`,
  };
}

export function wireSerdeSim({
  format = 'arrow-ipc',
  dataGB = 10,
} = {}) {
  const profiles = {
    'java-row': { cpuSec: Number((dataGB * 4.2).toFixed(1)), wireGB: Number((dataGB * 1.15).toFixed(1)), note: 'Row-by-row Kryo/Java serialization burns high CPU on object traversal and per-row framing.' },
    'tungsten-unsafe': { cpuSec: Number((dataGB * 1.1).toFixed(1)), wireGB: Number((dataGB * 0.95).toFixed(1)), note: 'Contiguous binary UnsafeRow pages avoid object deserialization, cutting CPU ~4×.' },
    'arrow-ipc': { cpuSec: Number((dataGB * 0.35).toFixed(1)), wireGB: Number((dataGB * 0.85).toFixed(1)), note: 'Columnar Arrow IPC / Flight ships contiguous typed buffers with near-zero-copy deserialization and high SIMD compression.' },
  };
  return { format, ...(profiles[format] || profiles['arrow-ipc']) };
}

export function shuffleCompressionSim({
  codec = 'lz4',
  rawGB = 100,
  linkGbps = 10,
} = {}) {
  const codecs = {
    'none': { ratio: 1.0, cpuGBs: 99.0 },
    'lz4': { ratio: 2.3, cpuGBs: 2.8 },
    'zstd-1': { ratio: 3.2, cpuGBs: 0.9 },
    'gzip': { ratio: 3.6, cpuGBs: 0.18 },
  };
  const c = codecs[codec] || codecs['lz4'];
  const wireGB = Number((rawGB / c.ratio).toFixed(1));
  const netSec = Number(((wireGB * 8) / Math.max(1, linkGbps)).toFixed(1));
  const cpuSec = codec === 'none' ? 0 : Number((rawGB / (c.cpuGBs * 8)).toFixed(1)); // 8 cores
  const totalSec = Number((Math.max(netSec, cpuSec) + Math.min(netSec, cpuSec) * 0.25).toFixed(1));
  return {
    codec,
    wireGB,
    netSec,
    cpuSec,
    totalSec,
    note: `${codec.toUpperCase()} shrinks ${rawGB} GB → ${wireGB} GB (${c.ratio}×): net ${netSec}s, CPU ${cpuSec}s → ~${totalSec}s.`,
  };
}

export function shuffleCostModelSim({
  dataGB = 200,
  mappers = 500,
  reducers = 400,
  nicGbps = 25,
} = {}) {
  const blocks = mappers * reducers;
  const avgBlockKB = Math.round((dataGB * 1024 * 1024) / Math.max(1, blocks));
  const netSec = Number(((dataGB * 8) / Math.max(1, nicGbps * 4)).toFixed(1));
  const iopsOverheadSec = Number(((blocks * 0.00004)).toFixed(1));
  const bottleneck = avgBlockKB < 128 ? 'Small-block random IOPS / RPC overhead' : 'Network & disk bandwidth';
  return {
    blocks,
    avgBlockKB,
    netSec,
    iopsOverheadSec,
    bottleneck,
    note: `${blocks.toLocaleString()} blocks (avg ${avgBlockKB} KB): primary bottleneck is ${bottleneck.toLowerCase()}.`,
  };
}

export function exchangeStrategySim({
  leftGB = 500,
  rightGB = 0.02,
  alreadyBucketed = false,
  interactive = false,
} = {}) {
  if (alreadyBucketed) {
    return {
      strategy: 'No Exchange (Co-located / Storage-Partitioned)',
      shuffleGB: 0,
      note: 'Both inputs already share compatible hash/bucket partitioning on the join key — zero network shuffle!',
    };
  }
  const smallGB = Math.min(leftGB, rightGB);
  if (smallGB <= 0.1) {
    return {
      strategy: 'Broadcast Exchange (Small Side)',
      shuffleGB: Number((smallGB * 16).toFixed(2)),
      note: `Small side (${(smallGB * 1024).toFixed(0)} MB) is broadcast to all workers; large ${Math.max(leftGB, rightGB)} GB side stays local.`,
    };
  }
  return {
    strategy: interactive ? 'Pipelined Hash Partitioned Exchange' : 'Materialized Sort/Push Shuffle Exchange',
    shuffleGB: Number((leftGB + rightGB).toFixed(1)),
    note: interactive
      ? `Both sides exceed broadcast limit; stream ${leftGB + rightGB} GB over pipelined hash exchange for low latency.`
      : `Both sides are large (${leftGB + rightGB} GB); materialize via sort/push shuffle for fault tolerance and AQE.`,
  };
}

export function mppExchangeSim({
  workers = 32,
  bufferMBPerWorker = 32,
  skewed = false,
} = {}) {
  const activeStreams = workers * workers;
  const totalMemMB = workers * bufferMBPerWorker;
  const tailRatio = skewed ? 4.8 : 1.15;
  return {
    activeStreams,
    totalMemMB,
    tailRatio,
    note: skewed
      ? `MPP pipelined exchange opens ${activeStreams} live HTTP/gRPC streams; skew stalls ${tailRatio}× of pipeline behind the slowest worker.`
      : `MPP pipelined exchange streams across ${activeStreams} concurrent channels using ${totalMemMB} MB total exchange buffers.`,
  };
}

export function arrowFlightLabSim({
  rowsM = 10,
  batchRows = 8192,
  partitions = 2,
} = {}) {
  const totalBatches = Math.ceil((rowsM * 1_000_000) / Math.max(1, batchRows));
  const rawMB = Math.round(rowsM * 32); // ~32 bytes/row
  const grpcOverheadMs = Math.round(totalBatches * 0.03);
  const transferMs = Math.round((rawMB / 2400) * 1000);
  const totalMs = grpcOverheadMs + transferMs;
  const throughputMBs = Math.round((rawMB / Math.max(1, totalMs)) * 1000);
  return {
    totalBatches,
    rawMB,
    totalMs,
    throughputMBs,
    note: `Streaming ${rowsM}M rows (${rawMB} MB) in ${totalBatches.toLocaleString()} Arrow RecordBatches across ${partitions} Flight partitions achieves ~${throughputMBs} MB/s.`,
  };
}
