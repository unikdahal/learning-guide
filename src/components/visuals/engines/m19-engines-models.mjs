// Pure deterministic simulation models for Module 19 (Real-world engines, all 16 articles).

export function sparkCatalystSim({
  rulesEnabled = true,
  aqeEnabled = true,
} = {}) {
  const scanGB = rulesEnabled ? 12 : 180;
  const shuffleGB = aqeEnabled ? 4 : 45;
  return {
    scanGB,
    shuffleGB,
    note: `Catalyst (${rulesEnabled ? 'ON' : 'OFF'}) + AQE (${aqeEnabled ? 'ON' : 'OFF'}) → scans ${scanGB} GB and shuffles ${shuffleGB} GB using off-heap Tungsten UnsafeRow pages.`,
  };
}

export function sparkWscgSim({
  fusedOps = 5,
  bytecodeKB = 4,
} = {}) {
  const fallback = bytecodeKB > 8;
  const virtualCalls = fallback ? fusedOps * 1_000_000 : 1_000_000;
  return {
    fallback,
    virtualCalls,
    note: fallback
      ? `Generated method (${bytecodeKB} KB > 8 KB JVM HugeMethodLimit) falls back to interpreted Volcano — ${virtualCalls.toLocaleString()} virtual calls!`
      : `WSCG fuses ${fusedOps} operators into 1 tight register-resident Java loop (${bytecodeKB} KB bytecode).`,
  };
}

export function photonSim({
  engine = 'photon',
  rowsM = 50,
} = {}) {
  const sec = engine === 'photon' ? Number((rowsM * 0.04).toFixed(2)) : Number((rowsM * 0.19).toFixed(2));
  return {
    engine,
    sec,
    note: engine === 'photon'
      ? `Photon executes native C++ SIMD vectorized batches (~${sec}s for ${rowsM}M rows, zero JVM GC pause).`
      : `Classic JVM WSCG executes row-at-a-time bytecode (~${sec}s for ${rowsM}M rows).`,
  };
}

export function datafusionArchSim({
  partitions = 16,
  batchSize = 8192,
} = {}) {
  return {
    partitions,
    batchSize,
    streams: partitions,
    note: `DataFusion executes ${partitions} concurrent Tokio SendableRecordBatchStream pipelines over ${batchSize}-row Arrow batches with full crate extensibility.`,
  };
}

export function cometSim({
  nativeCoveragePct = 85,
  rowsM = 20,
} = {}) {
  const fallbackTransitions = nativeCoveragePct < 100 ? 2 : 0;
  const speedup = Number((1 / ((nativeCoveragePct / 100) * 0.28 + (1 - nativeCoveragePct / 100) * 1.15)).toFixed(2));
  return {
    nativeCoveragePct,
    fallbackTransitions,
    speedup,
    note: `Comet runs ${nativeCoveragePct}% of operators natively in DataFusion Rust (${fallbackTransitions} Arrow/JVM transitions) → ~${speedup}× speedup.`,
  };
}

export function ballistaSim({
  executors = 8,
  flightStreams = 4,
} = {}) {
  return {
    executors,
    totalChannels: executors * flightStreams,
    note: `Ballista schedules DataFusion stages across ${executors} Rust executors streaming Arrow Flight partitions (${executors * flightStreams} concurrent Flight streams).`,
  };
}

export function duckdbSim({
  threads = 16,
  morselRows = 122880,
  dataGB = 40,
  ramGB = 16,
} = {}) {
  const spills = dataGB > ramGB;
  return {
    threads,
    morselRows,
    spills,
    note: spills
      ? `DuckDB runs ${threads} push-based vectorized threads on ${morselRows.toLocaleString()}-row morsels and streams out-of-core (${dataGB} GB > ${ramGB} GB RAM).`
      : `DuckDB saturates ${threads} cores in-process over ${morselRows.toLocaleString()}-row morsels completely in RAM.`,
  };
}

export function veloxGlutenSim({
  backend = 'velox',
  offHeapGB = 16,
} = {}) {
  return {
    backend,
    offHeapGB,
    note: `Gluten translates Spark Substrait plans to ${backend} C++ vectorized operators using ${offHeapGB} GB off-heap memory (Columnar-to-Row fallback only on unsupported UDFs).`,
  };
}

export function trinoPrestoSim({
  workers = 32,
  connectors = 3,
} = {}) {
  return {
    workers,
    connectors,
    note: `Trino federates ${connectors} heterogeneous connectors (Iceberg, Postgres, Kafka) across ${workers} pipelined MPP workers.`,
  };
}

export function dremioSim({
  reflectionHit = true,
  rawScanGB = 500,
} = {}) {
  const scanGB = reflectionHit ? 2.5 : rawScanGB;
  return {
    reflectionHit,
    scanGB,
    note: reflectionHit
      ? `Dremio transparently substitutes a pre-aggregated Arrow/Iceberg Reflection — scanning ${scanGB} GB instead of ${rawScanGB} GB.`
      : `No matching Reflection — Gandiva LLVM + Arrow engine scans ${rawScanGB} GB directly from object storage.`,
  };
}

export function snowflakeSim({
  warehouseSize = 'L',
  microParts = 10000,
  prunedPct = 95,
} = {}) {
  const nodes = { S: 2, M: 4, L: 8, XL: 16 }[warehouseSize] || 8;
  const scanned = Math.max(1, Math.round(microParts * (1 - prunedPct / 100)));
  return {
    nodes,
    scanned,
    note: `Snowflake ${warehouseSize} virtual warehouse (${nodes} stateless nodes + local SSD cache) prunes ${microParts.toLocaleString()} micro-partitions → ${scanned} scanned.`,
  };
}

export function clickhouseSim({
  granules = 100000,
  granuleRows = 8192,
  keyMatchPct = 2,
} = {}) {
  const readGranules = Math.max(1, Math.round((granules * keyMatchPct) / 100));
  return {
    readGranules,
    readRowsM: Number(((readGranules * granuleRows) / 1_000_000).toFixed(1)),
    note: `ClickHouse MergeTree sparse primary index (1 mark per ${granuleRows} rows) jumps directly to ${readGranules.toLocaleString()} granules (~${((readGranules * granuleRows) / 1_000_000).toFixed(1)}M rows).`,
  };
}

export function umbraSim({
  stringLen = 10,
  mode = 'adaptive',
} = {}) {
  const inlined = stringLen <= 12;
  return {
    inlined,
    heapReads: inlined ? 0 : 1,
    note: inlined
      ? `Umbra 16-byte German String inlines ${stringLen}-byte string completely (0 pointer chases) while ${mode} compilation starts in LLVM-free FlyingStart in <1 ms.`
      : `German String stores 4-byte length + 4-byte prefix inline; prefix mismatch rejects without touching the heap pointer!`,
  };
}

export function polarsSim({
  api = 'lazy-streaming',
  dataGB = 30,
} = {}) {
  const peakRamGB = api === 'lazy-streaming' ? 2.4 : dataGB * 1.4;
  return {
    api,
    peakRamGB: Number(peakRamGB.toFixed(1)),
    note: api === 'lazy-streaming'
      ? `Polars LazyFrame applies projection/predicate pushdown and streams ${dataGB} GB in ~${peakRamGB.toFixed(1)} GB peak RAM.`
      : `Eager DataFrame materializes full intermediates (~${peakRamGB.toFixed(1)} GB peak RAM) without whole-query optimization.`,
  };
}

export function flinkSqlSim({
  watermarkDelaySec = 10,
  stateKeysM = 5,
} = {}) {
  const stateGB = Number((stateKeysM * 0.12).toFixed(2));
  return {
    watermarkDelaySec,
    stateGB,
    note: `Flink continuous SQL holds ~${stateGB} GB in RocksDB incremental checkpoints and emits windowed results once event-time watermark advances +${watermarkDelaySec}s.`,
  };
}

export function engineDecisionSim({
  workload = 'petabyte-etl',
} = {}) {
  const picks = {
    'local-100gb': { winner: 'DuckDB / Polars / DataFusion', why: 'Zero cluster overhead, 50+ GB/s local NVMe, sub-second start.' },
    'interactive-bi': { winner: 'Trino / ClickHouse / Snowflake', why: 'Sub-second MPP pipelining or MergeTree sparse indexes.' },
    'petabyte-etl': { winner: 'Spark (+ Comet/Photon/Celeborn)', why: 'Task-level fault tolerance, AQE skew handling, spot resilience.' },
    'streaming-sql': { winner: 'Apache Flink', why: 'Event-time watermarks, RocksDB state, exactly-once checkpoints.' },
  };
  return { workload, ...(picks[workload] || picks['petabyte-etl']) };
}
