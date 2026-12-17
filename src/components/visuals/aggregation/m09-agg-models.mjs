// Pure simulation models for Module 09 (8 Aggregation articles: #01, #02, #04, #07–#10, #13)

export function decomposableVsHolistic({ fn = 'AVG', partitions = 8, rowsPerPart = 100_000 }) {
  const catalog = {
    SUM: { kind: 'Decomposable', stateBytes: 16, shuffleRows: partitions, note: 'Sum partial sums; exact in O(1) state.' },
    COUNT: { kind: 'Decomposable', stateBytes: 8, shuffleRows: partitions, note: 'Sum partial counts; exact in O(1) state.' },
    AVG: { kind: 'Algebraic (Decomposable)', stateBytes: 24, shuffleRows: partitions, note: 'Shuffle (sum, count) pairs — never average the averages.' },
    STDDEV: { kind: 'Algebraic (Decomposable)', stateBytes: 32, shuffleRows: partitions, note: 'Chan/Welford parallel merge of (count, mean, M2).' },
    MEDIAN: { kind: 'Holistic', stateBytes: rowsPerPart * 8, shuffleRows: partitions * rowsPerPart, note: 'Cannot merge exact medians; must shuffle all rows or use T-Digest/KLL.' },
    COUNT_DISTINCT: { kind: 'Holistic (exact)', stateBytes: rowsPerPart * 8, shuffleRows: partitions * rowsPerPart, note: 'Exact distinct requires shuffling distinct keys; HLL makes it decomposable.' },
  };
  const spec = catalog[fn] || catalog.AVG;
  const totalInput = partitions * rowsPerPart;
  const reductionRatio = +(totalInput / Math.max(1, spec.shuffleRows)).toFixed(0);
  return { fn, ...spec, totalInput, reductionRatio };
}

export function ungroupedParallelAgg({ rows = 10_000_000, threads = 8, simdWidth = 4 }) {
  const serialCyclesPerRow = 3.2;
  const vecCyclesPerRow = serialCyclesPerRow / Math.max(1, simdWidth);
  const perThreadMs = +(((rows / threads) * vecCyclesPerRow) / 3e6).toFixed(2);
  const combineUs = threads * 0.4;
  const totalMs = +(perThreadMs + combineUs / 1000).toFixed(2);
  const serialMs = +((rows * serialCyclesPerRow) / 3e6).toFixed(2);
  const speedup = +(serialMs / Math.max(0.01, totalMs)).toFixed(1);
  return { rows, threads, simdWidth, totalMs, serialMs, speedup };
}

export function sortBasedAggCost({ rows = 2_000_000, groups = 200_000, preSorted = false }) {
  const sortWork = preSorted ? 0 : Math.round(rows * Math.log2(Math.max(2, rows)));
  const streamWork = rows;
  const hashWork = Math.round(rows * (groups > 100_000 ? 4.5 : 1.8));
  const sortTotal = sortWork + streamWork;
  const winner = sortTotal <= hashWork ? 'Sort-based aggregation' : 'Hash aggregation';
  const memoryKB = preSorted ? 64 : Math.round((rows * 16) / 1024);
  return { rows, groups, preSorted, sortTotal, hashWork, winner, memoryKB };
}

export function aggHashTableLayout({ groups = 250_000, keyWidth = 16, accumBytes = 24, loadFactor = 0.5 }) {
  const slots = 1 << Math.ceil(Math.log2(Math.max(16, Math.ceil(groups / loadFactor))));
  const dirBytes = slots * 8; // 4B hash/tag + 4B group_id
  const payloadBytes = groups * (keyWidth + accumBytes);
  const totalMB = +((dirBytes + payloadBytes) / (1024 * 1024)).toFixed(2);
  const fitsL3 = totalMB <= 32;
  const resizeCount = Math.max(0, Math.ceil(Math.log2(slots / 1024)));
  return { groups, slots, totalMB, fitsL3, resizeCount, bytesPerGroup: keyWidth + accumBytes };
}

export function cardinalityAdaptiveAgg({ rows = 5_000_000, distinctGroups = 64, domainSpan = 100 }) {
  const perfectHashEligible = domainSpan <= 65_536 && distinctGroups <= domainSpan;
  const reductionRatio = +(rows / Math.max(1, distinctGroups)).toFixed(1);
  let strategy = 'Partitioned hash aggregation (spill-ready)';
  let nsPerRow = 18.0;
  if (perfectHashEligible && domainSpan <= 4096) {
    strategy = 'Direct-indexed array (perfect hash, zero probing)';
    nsPerRow = 2.1;
  } else if (distinctGroups <= 100_000) {
    strategy = 'L3-resident open-addressed hash table';
    nsPerRow = 6.5;
  } else if (reductionRatio < 2.0) {
    strategy = 'Bypass partial aggregation → stream directly to partitioned final agg';
    nsPerRow = 11.0;
  }
  return { rows, distinctGroups, domainSpan, perfectHashEligible, reductionRatio, strategy, nsPerRow };
}

export function spillingAggSim({ groups = 4_000_000, bytesPerGroup = 48, memBudgetMB = 64, partitions = 16 }) {
  const stateMB = +((groups * bytesPerGroup) / (1024 * 1024)).toFixed(1);
  const spills = stateMB > memBudgetMB;
  const perPartMB = +(stateMB / partitions).toFixed(1);
  const flushes = spills ? Math.ceil(stateMB / Math.max(8, memBudgetMB * 0.75)) : 0;
  const diskWriteMB = spills ? Math.round(stateMB * 1.15) : 0;
  return { stateMB, spills, perPartMB, flushes, diskWriteMB, fitsPerPart: perPartMB <= memBudgetMB };
}

export function distinctAggRewrite({ rows = 2_000_000, groups = 1_000, distinctCols = 2, ndvPerGroup = 500 }) {
  // Single-level keeps a hash set per group per distinct col; two-level deduplicates (group, col_i) first
  const singleLevelMemMB = +((groups * ndvPerGroup * distinctCols * 24) / (1024 * 1024)).toFixed(1);
  const expandedRows = rows * distinctCols;
  const twoLevelPeakMB = +((groups * ndvPerGroup * 24) / (1024 * 1024)).toFixed(1);
  const canParallelize = true;
  return { rows, groups, distinctCols, singleLevelMemMB, expandedRows, twoLevelPeakMB, canParallelize };
}

export function groupingSetsExpand({ mode = 'CUBE', cols = 3, inputRows = 100_000 }) {
  const numSets =
    mode === 'CUBE' ? (1 << cols)
      : mode === 'ROLLUP' ? (cols + 1)
        : Math.max(2, cols); // custom GROUPING SETS
  const expandedRows = inputRows * numSets;
  const bitmaskBits = cols;
  const maxGroupingId = (1 << cols) - 1;
  return { mode, cols, numSets, expandedRows, bitmaskBits, maxGroupingId };
}
