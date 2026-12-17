// Pure simulation models for Module 05 (Execution Models, 14 articles).

export function choosePhysicalPlan({ joinRowsLeft = 1000, joinRowsRight = 500000, preSorted = false } = {}) {
  const buildLeft = joinRowsLeft <= joinRowsRight;
  if (preSorted) {
    return {
      algorithm: 'SortMergeJoinExec',
      requiredProp: 'Both inputs ordered on join key (already satisfied — 0 SortExec inserted)',
      memoryNote: 'O(1) streaming memory (no hash table build).',
    };
  }
  return {
    algorithm: 'HashJoinExec',
    requiredProp: `Build side = ${buildLeft ? 'Left' : 'Right'} (${Math.min(joinRowsLeft, joinRowsRight).toLocaleString()} rows); Probe side streams`,
    memoryNote: `Hash table ≈ ${Math.max(1, Math.round((Math.min(joinRowsLeft, joinRowsRight) * 32) / 1024))} KB.`,
  };
}

export function tupleVsVectorOverhead({ rows = 1_000_000, operators = 5, batchSize = 2048 } = {}) {
  const volcanoCalls = rows * operators;
  const vectorCalls = Math.ceil(rows / batchSize) * operators;
  const volcanoCyclesPerRow = 18 * operators; // virtual call + tuple unpack + branch
  const vectorCyclesPerRow = Math.round((18 * operators) / batchSize + 2.5 * operators);
  return {
    volcanoCalls,
    vectorCalls,
    callReduction: Math.round(volcanoCalls / Math.max(1, vectorCalls)),
    volcanoCyclesPerRow,
    vectorCyclesPerRow,
    speedup: Number((volcanoCyclesPerRow / Math.max(1, vectorCyclesPerRow)).toFixed(1)),
  };
}

export function materializationMemory({ rows = 10_000_000, cols = 4, bytesPerCol = 8, batchSize = 2048 } = {}) {
  const fullColMB = Math.round((rows * cols * bytesPerCol) / (1024 * 1024));
  const vecKB = Math.round((batchSize * cols * bytesPerCol) / 1024);
  const volcanoBytes = cols * bytesPerCol;
  return { fullColMB, vecKB, volcanoBytes, fitsL2: vecKB <= 256 };
}

export function vectorBatchSweep(batchSize = 2048, l1KB = 32, l2KB = 256) {
  const workingSetKB = Math.round((batchSize * 32) / 1024);
  const callOverhead = Number((40 / batchSize).toFixed(2));
  const cacheTier = workingSetKB <= l1KB ? 'L1 Cache (fastest)' : workingSetKB <= l2KB ? 'L2 Cache (sweet spot)' : 'L3 / RAM (cache thrash)';
  const cachePenalty = workingSetKB <= l1KB ? 1.0 : workingSetKB <= l2KB ? 1.3 : 4.2;
  const estCyclesPerRow = Number((callOverhead + 2.2 * cachePenalty).toFixed(2));
  return { batchSize, workingSetKB, cacheTier, callOverhead, estCyclesPerRow };
}

export const produceConsumeStages = [
  {
    phase: '1. Root.produce() → HashAgg.produce()',
    action: 'HashAgg calls Filter.produce(), which calls Scan.produce().',
    code: '// Top-down produce() walks down to the leaf scan',
  },
  {
    phase: '2. Scan.produce() emits loop + calls Filter.consume()',
    action: 'Scan emits `for (i = 0; i < n; i++)` and loads columns into CPU registers.',
    code: 'for (size_t i = 0; i < orders.len; ++i) {\n  int64_t amt = orders.amount[i];\n  int32_t reg = orders.region[i];',
  },
  {
    phase: '3. Filter.consume() emits inline `if` + calls HashAgg.consume()',
    action: 'No intermediate array allocated; passing tuple stays in registers.',
    code: '  if (amt > 100) {\n    agg_table[reg] += amt;\n  }\n}',
  },
  {
    phase: '4. Pipeline breaker materializes hash table',
    action: 'After the loop finishes, HashAgg.produce() starts Pipeline 2 over `agg_table`.',
    code: '// Pipeline 2 scans materialized agg_table and emits final rows',
  },
];

export function vectorVsCompileScore(workload) {
  const map = {
    expr_heavy: {
      winner: 'Compilation (HyPer / Umbra)',
      why: 'Deep arithmetic/predicate trees stay in CPU registers with zero intermediate vectors written to L1/L2.',
      vectorNote: 'Vectorized engines write/read temporary buffers between each expression node unless fused.',
    },
    short_query: {
      winner: 'Vectorization (DuckDB / Velox)',
      why: 'Sub-millisecond startup: zero LLVM IR generation or JIT compile latency.',
      vectorNote: 'JIT compilation can spend 20–80ms compiling a query that runs in 2ms (solved partly by adaptive interpretation → JIT).',
    },
    cache_miss_join: {
      winner: 'Tie / Vectorization with Prefetch',
      why: 'When probing a 2 GB hash table, DRAM latency (~80ns) dominates both models; SIMD/vectorized software prefetching hides misses well.',
      vectorNote: 'Kersten et al. (VLDB 2018) showed both models converge when memory-bound.',
    },
  };
  return map[workload] || map.expr_heavy;
}

export function classifyPipelineBreakers(ops) {
  const kindMap = {
    Scan: 'Source (starts pipeline)',
    Filter: 'Streaming (passes rows immediately)',
    Projection: 'Streaming (passes rows immediately)',
    HashJoinBuild: 'Full Breaker (must consume all build rows)',
    HashJoinProbe: 'Streaming (probes finished hash table)',
    HashAggregate: 'Full Breaker (must see all rows per group)',
    Sort: 'Full Breaker (must see all rows before emitting min)',
    Limit: 'Short-circuit Streaming (stops early)',
  };
  let pipelines = 1;
  const annotated = ops.map((op) => {
    const role = kindMap[op] || 'Streaming';
    const breaks = role.startsWith('Full Breaker');
    const pipeId = pipelines;
    if (breaks) pipelines += 1;
    return { op, role, pipeId, breaks };
  });
  return { annotated, totalPipelines: pipelines };
}

export function pushVsPullCompare(mode) {
  if (mode === 'push') {
    return {
      direction: 'Source → Operator → Sink (push / data-centric)',
      benefit: 'Natural fit for DAG/fan-out, morsel scheduling, and register-resident codegen.',
      tradeoff: 'Early termination (LIMIT) requires explicit backpressure / SinkResult::Finished signals.',
    };
  }
  return {
    direction: 'Root calls child.next() (pull / Volcano)',
    benefit: 'Trivial LIMIT short-circuiting: simply stop calling child.next().',
    tradeoff: 'Awkward for multi-consumer DAGs and forces state machines inside every operator.',
  };
}

export function simulateMorselVsStatic({ threads = 4, skewFactor = 4 } = {}) {
  // 16 morsels; 1 heavy morsel takes `skewFactor` units, others take 1 unit
  const totalWork = 15 + skewFactor;
  // Static partitioning: thread 0 gets 4 morsels including the heavy one
  const staticMax = 3 + skewFactor;
  // Morsel work-stealing: threads pull 1 morsel at a time dynamically
  const loads = new Array(threads).fill(0);
  const morsels = [skewFactor, ...new Array(15).fill(1)];
  for (const w of morsels) {
    let minIdx = 0;
    for (let i = 1; i < threads; i++) if (loads[i] < loads[minIdx]) minIdx = i;
    loads[minIdx] += w;
  }
  const morselMax = Math.max(...loads);
  return {
    threads,
    totalWork,
    staticMax,
    morselMax,
    morselLoads: loads,
    speedup: Number((staticMax / Math.max(1, morselMax)).toFixed(2)),
  };
}

export function exchangeOverheadModel({ partitions = 8, stages = 3, rows = 1_000_000 } = {}) {
  const queueHops = stages * partitions;
  const rowsMoved = rows * stages;
  return {
    partitions,
    stages,
    queueHops,
    rowsMoved,
    note: `Volcano Exchange inserts ${stages} producer/consumer thread boundaries (${queueHops} queues), adding mutex/channel contention and cache-line bouncing vs morsel-driven single-thread pipelines.`,
  };
}

export function asyncStreamBehavior(workload) {
  if (workload === 'io_bound') {
    return {
      verdict: 'Async streams excel',
      reason: 'While partition 0 awaits S3/Parquet HTTP range reads, Tokio polls partition 1 without blocking OS threads.',
    };
  }
  return {
    verdict: 'Watch for CPU starvation!',
    reason: 'Heavy vectorized hash/sort loops never hit `.await`, starving I/O tasks on the same Tokio runtime unless isolated onto a dedicated CPU thread pool.',
  };
}

export function earlyVsLateMat({ rows = 1_000_000, selectivityPct = 5, payloadCols = 8, bytesPerCol = 8 } = {}) {
  const filterColBytes = rows * 8;
  const earlyBytes = filterColBytes + rows * payloadCols * bytesPerCol;
  const passingRows = Math.round((rows * selectivityPct) / 100);
  const lateBytes = filterColBytes + passingRows * (4 + payloadCols * bytesPerCol); // 4B row_id + payload
  return {
    earlyMB: Number((earlyBytes / (1024 * 1024)).toFixed(1)),
    lateMB: Number((lateBytes / (1024 * 1024)).toFixed(1)),
    savingsPct: Number((((earlyBytes - lateBytes) / earlyBytes) * 100).toFixed(1)),
    winner: lateBytes < earlyBytes ? 'Late Materialization' : 'Early Materialization',
  };
}

export function fusionSpecializationModel({ fused = true, nonNullSpec = true, types = 4, ops = 3 } = {}) {
  const memPasses = fused ? 1 : ops;
  const nullBranchPct = nonNullSpec ? 0 : 22;
  const codeVariants = Math.pow(types, fused ? 2 : 1) * (nonNullSpec ? 2 : 1);
  return {
    memPasses,
    nullBranchPct,
    codeVariants,
    note: fused
      ? `Fused loop reads memory ${memPasses}× instead of ${ops}×, but specializing across ${types} types × nullability multiplies compiled variants to ${codeVariants}.`
      : `Unfused operators make ${memPasses} memory passes, keeping binary size small (${codeVariants} variants).`,
  };
}

export function runTinyVectorEngine(threshold = 50, limit = 2) {
  const batch = [
    { id: 1, amount: 20 },
    { id: 2, amount: 80 },
    { id: 3, amount: 45 },
    { id: 4, amount: 120 },
    { id: 5, amount: 95 },
    { id: 6, amount: 15 },
  ];
  const mask = batch.map((r) => r.amount > threshold);
  const selVec = [];
  for (let i = 0; i < batch.length; i++) if (mask[i]) selVec.push(i);
  const out = selVec.slice(0, limit).map((idx) => ({ id: batch[idx].id, doubled: batch[idx].amount * 2 }));
  return { batch, mask, selVec, out, vectorCalls: 3, tupleCalls: batch.length * 3 };
}
