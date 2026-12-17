// Pure deterministic simulation models for Module 13 (Cost-based optimization, all 16 articles).

export function whyCostsMatterSim({
  leftRowsK = 100,
  rightRowsK = 10000,
  selectivityPct = 50,
  plan = 'hash-small-build',
} = {}) {
  const plans = {
    'hash-small-build': {
      cost: Math.round(leftRowsK * 2.5 + rightRowsK * 1.1),
      note: 'Builds hash table on 100k-row side (fits in L3/RAM), streams 10M-row side once.',
    },
    'hash-large-build': {
      cost: Math.round(rightRowsK * 4.5 + leftRowsK * 1.1),
      note: 'Builds hash table on 10M-row side — spills to disk and costs ~4× more!',
    },
    'index-nlj': {
      cost: Math.round(((leftRowsK * selectivityPct) / 100) * 18),
      note: 'Uses selective index probe when outer rows are tiny; explodes when selectivity is high.',
    },
  };
  const p = plans[plan] || plans['hash-small-build'];
  return { plan, cost: p.cost, note: p.note };
}

export function statsHistogramSim({
  histType = 'equi-depth',
  skew = 'skewed',
  buckets = 8,
} = {}) {
  const errMap = {
    'no-stats': { uniform: 65, skewed: 420 },
    'ndv-only': { uniform: 12, skewed: 210 },
    'equi-width': { uniform: 8, skewed: 95 },
    'equi-depth': { uniform: 6, skewed: 18 },
    'mcv-plus-equi-depth': { uniform: 4, skewed: 5 },
  };
  const baseErr = (errMap[histType] || errMap['equi-depth'])[skew] || 20;
  const estErrorPct = Math.max(2, Math.round(baseErr * (8 / Math.max(4, buckets))));
  return {
    histType,
    skew,
    buckets,
    estErrorPct,
    note:
      histType === 'mcv-plus-equi-depth'
        ? `Tracks exact Most Common Values (MCVs) separately and spreads the tail across ${buckets} equal-row buckets (~${estErrorPct}% error).`
        : `Estimated cardinality error on ${skew} data with ${buckets} buckets: ~${estErrorPct}%.`,
  };
}

export function filterSelectivitySim({
  predType = 'equality',
  ndv = 100,
  rangeFracPct = 20,
  secondSelPct = 25,
} = {}) {
  if (predType === 'equality') {
    const selPct = Number((100 / Math.max(1, ndv)).toFixed(2));
    return {
      formula: '1 / NDV',
      selPct,
      note: `Uniform assumption: equality on NDV=${ndv} selects ~${selPct}% of rows.`,
    };
  }
  if (predType === 'range') {
    return {
      formula: '(hi - lo) / (max - min)',
      selPct: rangeFracPct,
      note: `Linear interpolation across histogram bounds selects ~${rangeFracPct}% of rows.`,
    };
  }
  // conjunction
  const s1 = 1 / Math.max(1, ndv);
  const s2 = secondSelPct / 100;
  const selPct = Number((s1 * s2 * 100).toFixed(3));
  return {
    formula: 'sel(A) × sel(B)',
    selPct,
    note: `Assuming independence, combining equality (${(s1 * 100).toFixed(1)}%) AND filter (${secondSelPct}%) yields ${selPct}%.`,
  };
}

export function joinCardinalitySim({
  leftRowsK = 1000,
  rightRowsK = 200,
  ndvLeft = 10000,
  ndvRight = 50000,
  joinsDepth = 3,
} = {}) {
  const singleEstK = Math.round((leftRowsK * rightRowsK * 1000) / Math.max(ndvLeft, ndvRight));
  const maxErrorFactor = Number(Math.pow(2.5, joinsDepth).toFixed(1));
  return {
    singleEstK,
    maxErrorFactor,
    note: `Formula |L|·|R| / max(NDV(L), NDV(R)) estimates ${singleEstK}k rows; after ${joinsDepth} joins, compounding error can reach ~${maxErrorFactor}×.`,
  };
}

export function correlationTrapSim({
  tableRowsK = 1000,
  citySelPct = 2,
  zipSelPct = 2,
  useMultiColStats = false,
} = {}) {
  const actualRows = Math.round((tableRowsK * 1000 * zipSelPct) / 100);
  const indepRows = Math.round(tableRowsK * 1000 * (citySelPct / 100) * (zipSelPct / 100));
  const estRows = useMultiColStats ? actualRows : indepRows;
  const underEstX = Math.round(actualRows / Math.max(1, estRows));
  return {
    actualRows,
    estRows,
    underEstX,
    note: useMultiColStats
      ? `Multi-column functional dependency (zip → city) recognizes exact correlation: estimates ${estRows.toLocaleString()} rows (1× error).`
      : `Independence multiplies 2% × 2% = 0.04% (${estRows.toLocaleString()} rows) when actual is ${actualRows.toLocaleString()} — a ${underEstX}× underestimate!`,
  };
}

export function sketchesStatsSim({
  sketch = 'hll',
  precisionBits = 12,
} = {}) {
  if (sketch === 'hll') {
    const registers = 1 << precisionBits;
    const memKB = Number((registers / 1024).toFixed(1));
    const stdErrPct = Number(((1.04 / Math.sqrt(registers)) * 100).toFixed(2));
    return {
      sketch: 'HyperLogLog (NDV)',
      memKB,
      stdErrPct,
      mergeable: true,
      note: `Uses ${registers} registers (${memKB} KB) for ±${stdErrPct}% NDV accuracy across billions of rows; trivially mergeable across Parquet row groups.`,
    };
  }
  if (sketch === 'cms') {
    return {
      sketch: 'Count-Min Sketch (Heavy Hitters)',
      memKB: 32,
      stdErrPct: 0.5,
      mergeable: true,
      note: 'Tracks approximate frequencies of skewed keys in fixed 32 KB with guaranteed no-underestimation bound.',
    };
  }
  return {
    sketch: 'KLL / t-digest (Quantiles)',
    memKB: 16,
    stdErrPct: 0.8,
    mergeable: true,
    note: 'Builds streaming equi-depth histogram boundaries in 16 KB RAM without sorting the full column.',
  };
}

export function costModelWeightsSim({
  rowsM = 10,
  cpuWeight = 0.01,
  ioWeight = 1.0,
  netWeight = 2.5,
  plan = 'broadcast',
} = {}) {
  const cpu = Math.round(rowsM * 1000 * cpuWeight);
  const io = Math.round(rowsM * 20 * ioWeight);
  const net = Math.round((plan === 'broadcast' ? 5 : rowsM * 15) * netWeight);
  const total = cpu + io + net;
  return {
    plan,
    cpu,
    io,
    net,
    total,
    note: `${plan === 'broadcast' ? 'Broadcast' : 'Shuffle'} cost = ${cpu} CPU + ${io} I/O + ${net} Net = ${total} units.`,
  };
}

export function systemRDpSim({
  tables = 5,
  shape = 'left-deep',
} = {}) {
  const subsets = (1 << tables) - 1;
  let plansChecked = 0;
  if (shape === 'left-deep') {
    // sum_{k=2..n} C(n,k)*k
    plansChecked = tables * (1 << (tables - 1)) - tables;
  } else {
    // bushy: ~3^n - 2^(n+1) + 1
    plansChecked = Math.pow(3, tables) - Math.pow(2, tables + 1) + 1;
  }
  return {
    tables,
    shape,
    subsets,
    plansChecked,
    note: `For ${tables} tables (${subsets} non-empty subsets), ${shape} DP evaluates ~${plansChecked.toLocaleString()} join pairings (vs ${factorial(tables).toLocaleString()} raw permutations).`,
  };
}

function factorial(n) {
  let r = 1;
  for (let i = 2; i <= n; i++) r *= i;
  return r;
}

export function dpccpDphypSim({
  graphType = 'chain',
  tables = 8,
} = {}) {
  const dpSizePairs = Math.pow(3, tables) - Math.pow(2, tables + 1) + 1;
  let csgCmpPairs;
  if (graphType === 'chain') {
    csgCmpPairs = Math.round((tables * (tables * tables - 1)) / 6);
  } else if (graphType === 'star') {
    csgCmpPairs = (tables - 1) * (1 << (tables - 2));
  } else {
    // clique
    csgCmpPairs = Math.round(dpSizePairs / 2);
  }
  const reductionX = Number((dpSizePairs / Math.max(1, csgCmpPairs)).toFixed(1));
  return {
    graphType,
    tables,
    dpSizePairs,
    csgCmpPairs,
    reductionX,
    note: `On an ${tables}-table ${graphType} query, DPccp enumerates only ${csgCmpPairs.toLocaleString()} connected pairs vs ${dpSizePairs.toLocaleString()} for DPsize (~${reductionX}× fewer checks).`,
  };
}

export function greedyJoinOrderSim({
  tables = 16,
  threshold = 12,
} = {}) {
  const usesDp = tables <= threshold;
  const dpOps = tables <= 15 ? Math.pow(3, tables) : Infinity;
  const greedyOps = Math.round((tables * (tables - 1) * (tables + 1)) / 6);
  return {
    tables,
    threshold,
    algo: usesDp ? 'Exact DP (DPccp / System R)' : 'Greedy / GOO Heuristic',
    greedyOps,
    dpOps: Number.isFinite(dpOps) ? dpOps : 'overflow (>43M)',
    note: usesDp
      ? `${tables} ≤ ${threshold} tables: exact DP finds the globally optimal join order in milliseconds.`
      : `${tables} > ${threshold} tables: DP explodes exponentially; engine switches to O(n³) Greedy Operator Ordering (${greedyOps.toLocaleString()} steps).`,
  };
}

export function cascadesMemoSim({
  groups = 6,
  enableBranchAndBound = true,
} = {}) {
  const totalExprs = groups * 5;
  const prunedExprs = enableBranchAndBound ? Math.round(totalExprs * 0.55) : 0;
  const explored = totalExprs - prunedExprs;
  return {
    groups,
    totalExprs,
    explored,
    prunedExprs,
    note: enableBranchAndBound
      ? `Memo deduplicates ${groups} equivalence groups; branch-and-bound prunes ${prunedExprs}/${totalExprs} expressions once lower bound exceeds current best cost.`
      : `Without branch-and-bound pruning, Cascades explores all ${totalExprs} group expressions.`,
  };
}

export function physicalPropsSim({
  joinAlgo = 'sort-merge',
  inputAlreadySorted = false,
} = {}) {
  if (joinAlgo === 'hash') {
    return {
      required: 'HashPartitioned(join_key)',
      enforcersAdded: 1,
      sortCost: 0,
      note: 'Hash join requires matching hash partitioning (RepartitionExec) but zero sort order.',
    };
  }
  if (inputAlreadySorted) {
    return {
      required: 'Sorted(join_key) + HashPartitioned(join_key)',
      enforcersAdded: 0,
      sortCost: 0,
      note: 'Input already provides Sorted(join_key) (interesting order!); SortExec enforcer is elided completely!',
    };
  }
  return {
    required: 'Sorted(join_key) + HashPartitioned(join_key)',
    enforcersAdded: 2,
    sortCost: 420,
    note: 'Inputs lack sort order; optimizer inserts SortExec enforcers on both sides before SortMergeJoin.',
  };
}

export function joinAlgoDistSim({
  smallSideMB = 32,
  largeSideMB = 4096,
  broadcastCapMB = 64,
  clusterNodes = 8,
} = {}) {
  if (smallSideMB <= broadcastCapMB) {
    const netMB = smallSideMB * clusterNodes;
    return {
      choice: 'Broadcast Hash Join',
      netMB,
      note: `Small side (${smallSideMB} MB ≤ ${broadcastCapMB} MB cap) broadcasts to ${clusterNodes} nodes (${netMB} MB total network) — zero shuffle of the ${largeSideMB} MB large table!`,
    };
  }
  const netMB = smallSideMB + largeSideMB;
  return {
    choice: 'Shuffle (Repartition) Hash / Sort-Merge Join',
    netMB,
    note: `Small side (${smallSideMB} MB > ${broadcastCapMB} MB cap) is too big to broadcast; shuffles both sides (${netMB} MB total network) by join key.`,
  };
}

export function jobErrorBenchSim({
  joins = 5,
  estQuality = 'postgres-default',
} = {}) {
  const qErrors = {
    'postgres-default': Math.round(Math.pow(4.2, joins - 1)),
    'multi-col-stats': Math.round(Math.pow(2.1, joins - 1)),
    'true-cardinality': 1,
  };
  const qError = qErrors[estQuality] || 100;
  const slowDownX = qError === 1 ? 1 : Number(Math.min(50, 1 + Math.log2(qError) * 1.4).toFixed(1));
  return {
    joins,
    estQuality,
    qError,
    slowDownX,
    note:
      qError === 1
        ? 'Oracle true cardinalities eliminate join-order blunders completely (1.0× optimal baseline).'
        : `Across ${joins} joins, median-to-tail Q-error reaches ~${qError.toLocaleString()}×, risking ~${slowDownX}× slower execution from bad join orders.`,
  };
}

export function feedbackOptSim({
  approach = 'aqe-runtime',
  estErrorX = 50,
} = {}) {
  const map = {
    'static-cbo': {
      finalSlowdownX: 18,
      overhead: 'Zero runtime overhead, brittle to skew/bad stats',
      note: `Commits to a bad broadcast/join order upfront when stats are off by ${estErrorX}×.`,
    },
    'aqe-runtime': {
      finalSlowdownX: 1.4,
      overhead: 'Low (re-optimizes between shuffle stages using actual byte counts)',
      note: `Spark AQE / mid-query re-opt sees actual stage output sizes and switches join strategy cleanly.`,
    },
    'learned-ce': {
      finalSlowdownX: 1.8,
      overhead: 'High training/retraining cost; struggles on unseen schemas/OOD predicates',
      note: 'Learned cardinality models slash Q-error on repeated workloads but degrade on schema drift or unseen filters.',
    },
  };
  return { approach, ...(map[approach] || map['aqe-runtime']) };
}

export function dpJoinRustLabSim({
  topology = 'star-4',
} = {}) {
  const map = {
    'star-4': {
      dpOrder: '((F ⋈ D1) ⋈ D2) ⋈ D3',
      dpCost: 1420,
      greedyOrder: '((D1 ⋈ F) ⋈ D3) ⋈ D2',
      greedyCost: 1890,
      note: 'DP finds the exact lowest intermediate cardinality order; greedy picks a locally small edge that inflates step 2.',
    },
    'chain-4': {
      dpOrder: '((A ⋈ B) ⋈ (C ⋈ D))',
      dpCost: 980,
      greedyOrder: '(((B ⋈ C) ⋈ A) ⋈ D)',
      greedyCost: 1640,
      note: 'Bushy DP pairs two selective ends in parallel, beating greedy left-deep by 1.67×.',
    },
  };
  return map[topology] || map['star-4'];
}
