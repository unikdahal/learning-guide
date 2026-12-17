// Pure deterministic simulation models for Module 17 (Scheduling & fault tolerance, all 14 articles).

export function clusterRolesSim({
  workers = 64,
  tasksPerStage = 2000,
  driverHeapGB = 8,
} = {}) {
  const mapStatusMB = Number(((tasksPerStage * 200 * 4) / (1024 * 1024)).toFixed(1));
  const tasksPerWorker = Math.ceil(tasksPerStage / Math.max(1, workers));
  const driverPressure = mapStatusMB > driverHeapGB * 256 ? 'High driver metadata pressure' : 'Healthy';
  return {
    tasksPerWorker,
    mapStatusMB,
    driverPressure,
    note: `Coordinator tracks ~${mapStatusMB} MB of MapStatus/task metadata (${driverPressure}) while ${workers} workers run ~${tasksPerWorker} tasks each.`,
  };
}

export function dagScheduleSim({
  leafStages = 3,
  joinDepth = 2,
  parallelism = 2,
} = {}) {
  const totalStages = leafStages + joinDepth;
  const waves = Math.ceil(leafStages / Math.max(1, parallelism)) + joinDepth;
  return {
    totalStages,
    waves,
    note: `${leafStages} independent leaf stages run in parallel waves, unlocking ${joinDepth} downstream dependent stages (${waves} total scheduling waves).`,
  };
}

export function localityDelaySim({
  delayMs = 3000,
  localFreeSec = 2,
  remoteTransferSec = 6,
} = {}) {
  const waitedForLocal = (delayMs / 1000) >= localFreeSec;
  const totalSec = waitedForLocal ? localFreeSec + 1.5 : (delayMs / 1000) + remoteTransferSec;
  return {
    placement: waitedForLocal ? 'NODE_LOCAL (waited for local slot)' : 'ANY (fell back to remote fetch)',
    totalSec: Number(totalSec.toFixed(1)),
    note: waitedForLocal
      ? `Delay scheduling waited ${localFreeSec}s (≤ ${delayMs / 1000}s cap) for a local slot → finished in ${totalSec.toFixed(1)}s.`
      : `Delay timer (${delayMs / 1000}s) expired before local slot freed → fell back to remote rack fetch (${totalSec.toFixed(1)}s).`,
  };
}

export function speculationSim({
  medianSec = 10,
  stragglerSec = 95,
  multiplier = 1.5,
  cause = 'noisy-neighbor',
} = {}) {
  const triggerSec = Math.round(medianSec * multiplier);
  const backupFinishSec = cause === 'noisy-neighbor' ? triggerSec + medianSec : stragglerSec;
  const savedSec = Math.max(0, stragglerSec - backupFinishSec);
  return {
    triggerSec,
    backupFinishSec,
    savedSec,
    note: cause === 'noisy-neighbor'
      ? `Backup task launches at ${triggerSec}s on a healthy node and finishes at ${backupFinishSec}s, saving ${savedSec}s!`
      : `Data skew affects the backup copy identically — speculation wastes a slot without beating the ${stragglerSec}s straggler.`,
  };
}

export function lineageRecoverySim({
  narrowDepth = 4,
  lostPartitions = 2,
  totalPartitions = 200,
} = {}) {
  const recomputedTasks = lostPartitions;
  const workPct = Number(((recomputedTasks / Math.max(1, totalPartitions)) * 100).toFixed(1));
  return {
    recomputedTasks,
    workPct,
    note: `Narrow lineage (depth ${narrowDepth}) recomputes only the ${lostPartitions} lost partitions (${workPct}% of stage) from source splits in parallel.`,
  };
}

export function lostShuffleCascadeSim({
  lostExecutors = 1,
  totalExecutors = 20,
  mappers = 400,
  hasRemoteShuffle = false,
} = {}) {
  const lostMaps = hasRemoteShuffle ? 0 : Math.ceil((mappers * lostExecutors) / Math.max(1, totalExecutors));
  return {
    lostMaps,
    stageRetry: !hasRemoteShuffle && lostMaps > 0,
    note: hasRemoteShuffle
      ? 'Remote shuffle service preserves all map outputs — 0 map tasks recomputed on executor loss.'
      : `Losing ${lostExecutors}/${totalExecutors} executor(s) invalidates ~${lostMaps} map outputs, forcing a FetchFailed stage retry for those mappers.`,
  };
}

export function determinismSim({
  stageType = 'nondeterministic',
  retries = 1,
} = {}) {
  const safe = stageType === 'deterministic';
  return {
    safe,
    risk: safe ? 'Exact identical rows on partial retry' : 'Silent duplicates or missing rows across partitions!',
    note: safe
      ? 'Deterministic map stage produces identical partition outputs on retry, so only lost map tasks need recomputation.'
      : `Nondeterministic ordering (e.g. RAND() / unordered limit) changes partition assignments on retry ${retries} — engine must recompute ALL mappers to preserve correctness.`,
  };
}

export function checkpointTradeoffSim({
  chainLength = 20,
  checkpointInterval = 5,
  failureProbPct = 15,
} = {}) {
  const checkpoints = Math.floor(chainLength / Math.max(1, checkpointInterval));
  const writeCost = checkpoints * 4;
  const avgRecoveryWork = Math.round((checkpointInterval / 2) * (failureProbPct / 10));
  return {
    checkpoints,
    writeCost,
    avgRecoveryWork,
    note: `Checkpointing every ${checkpointInterval} stages writes ${checkpoints} snapshots (cost ${writeCost}) and bounds worst-case lineage recovery to ≤ ${checkpointInterval} stages.`,
  };
}

export function shuffleReuseAttemptSim({
  totalMaps = 500,
  completedMaps = 460,
  deterministic = true,
} = {}) {
  const skippedMaps = deterministic ? completedMaps : 0;
  const rerunMaps = totalMaps - skippedMaps;
  return {
    skippedMaps,
    rerunMaps,
    note: deterministic
      ? `Reuses ${skippedMaps} completed deterministic map outputs from Attempt 0 — Attempt 1 only runs the ${rerunMaps} missing maps!`
      : `Nondeterministic stage forbids partial reuse — Attempt 1 must re-run all ${totalMaps} map tasks.`,
  };
}

export function retryGranularitySim({
  policy = 'task',
  queryMin = 30,
  failAtMin = 24,
} = {}) {
  const lostMin = policy === 'query' ? failAtMin : policy === 'hybrid' ? 4 : 1;
  const totalMin = queryMin + lostMin;
  return {
    policy,
    lostMin,
    totalMin,
    note: policy === 'query'
      ? `Query-level retry (classic MPP) discards ${failAtMin} min of progress on failure → ${totalMin} min total.`
      : policy === 'hybrid'
        ? `Hybrid FTE (Trino task retry) replays only the failed stage (~${lostMin} min) → ${totalMin} min total.`
        : `Task-level retry (Spark) recomputes only the failed task (~${lostMin} min) → ${totalMin} min total.`,
  };
}

export function resourceManagerSim({
  rm = 'kubernetes',
  executors = 50,
} = {}) {
  const startupSec = rm === 'kubernetes' ? 14 : 7;
  const isolation = rm === 'kubernetes' ? 'Container image + cgroups/pod isolation' : 'Shared node OS + YARN cgroups';
  const shuffleStory = rm === 'kubernetes'
    ? 'No native node ESS daemon — pair with Remote Shuffle (Celeborn) or PVC'
    : 'Built-in NodeManager External Shuffle Service (ESS)';
  return {
    rm,
    startupSec,
    isolation,
    shuffleStory,
    note: `${rm.toUpperCase()} spins up ${executors} executors in ~${startupSec}s: ${shuffleStory}.`,
  };
}

export function draScalingSim({
  activeTasks = 10,
  executors = 40,
  hasRemoteShuffle = true,
} = {}) {
  const targetExecs = Math.max(2, Math.ceil(activeTasks / 4));
  const removable = hasRemoteShuffle ? Math.max(0, executors - targetExecs) : 0;
  return {
    targetExecs,
    removable,
    note: hasRemoteShuffle
      ? `DRA safely scales down ${removable} idle executors (${executors} → ${targetExecs}) because shuffle data lives off-executor.`
      : `Local shuffle blocks pin all ${executors} idle executors until the downstream reduce stage finishes (0 scaled down!).`,
  };
}

export function admissionControlSim({
  queuedQueries = 12,
  clusterMemGB = 512,
  maxQueryMemGB = 128,
} = {}) {
  const maxConcurrent = Math.max(1, Math.floor(clusterMemGB / Math.max(1, maxQueryMemGB)));
  const admitted = Math.min(queuedQueries, maxConcurrent);
  const waiting = Math.max(0, queuedQueries - admitted);
  return {
    admitted,
    waiting,
    note: `Admission control admits ${admitted} queries (${admitted * maxQueryMemGB}/${clusterMemGB} GB) and queues ${waiting} to prevent cluster-wide OOM thrashing.`,
  };
}

export function gatewaySessionSim({
  clients = 80,
  mode = 'shared-engine',
} = {}) {
  const engines = mode === 'per-user' ? clients : Math.max(1, Math.ceil(clients / 20));
  const coldStartMs = mode === 'per-user' ? 15000 : 120;
  return {
    engines,
    coldStartMs,
    note: mode === 'shared-engine'
      ? `Gateway (Kyuubi / Flight SQL) multiplexes ${clients} BI sessions across ${engines} warm shared engines (~${coldStartMs} ms query start).`
      : `Per-user isolated engines launch ${engines} separate drivers (~${coldStartMs / 1000}s cold start) for strict tenant isolation.`,
  };
}
