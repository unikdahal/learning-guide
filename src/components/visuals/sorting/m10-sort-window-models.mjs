// Pure simulation models for all 15 Module 10 Sorting & Windows articles (#01–#15)

export function sortNullOrder({ nullsFirst = true, desc = false }) {
  const vals = [30, null, 10, 20, null];
  const nonNulls = vals.filter((v) => v !== null).sort((a, b) => (desc ? b - a : a - b));
  const nulls = vals.filter((v) => v === null);
  const ordered = nullsFirst ? [...nulls, ...nonNulls] : [...nonNulls, ...nulls];
  return { nullsFirst, desc, ordered };
}

export function comparisonVsRadix({ rows = 4_000_000, keyBytes = 8 }) {
  const cmpOps = Math.round(rows * Math.log2(rows));
  const cmpMs = +((cmpOps * 1.6) / 1e6).toFixed(1);
  const passes = Math.ceil(keyBytes / 1); // 8-bit radix passes
  const radixMs = +((rows * passes * 2.1) / 1e6).toFixed(1);
  const winner = radixMs < cmpMs ? 'LSB/MSB Radix Sort' : 'pdqsort (Comparison)';
  return { rows, keyBytes, cmpMs, radixMs, passes, winner };
}

export function normalizedKeyEncode({ value = -42, desc = false }) {
  // Flip sign bit for signed 64-bit integer so unsigned memcmp matches signed order
  const unsigned = (BigInt.asUintN(64, BigInt(value)) ^ (1n << 63n));
  const finalVal = desc ? (unsigned ^ 0xffff_ffff_ffff_ffffn) : unsigned;
  const hex = finalVal.toString(16).padStart(16, '0').toUpperCase();
  return { value, desc, hex };
}

export function externalMergeSortPlan({ inputMB = 4096, memBudgetMB = 256, mergeFanIn = 16 }) {
  const runs = Math.max(1, Math.ceil(inputMB / memBudgetMB));
  const mergePasses = runs <= 1 ? 0 : Math.ceil(Math.log(runs) / Math.log(Math.max(2, mergeFanIn)));
  const totalDiskIO_MB = runs <= 1 ? 0 : inputMB * 2 * (1 + mergePasses);
  return { inputMB, memBudgetMB, runs, mergePasses, totalDiskIO_MB };
}

export function tournamentTreeMerge({ k = 32, totalRows = 1_000_000 }) {
  const heapCmpsPerRow = +(2 * Math.log2(Math.max(2, k))).toFixed(1);
  const loserCmpsPerRow = +(Math.log2(Math.max(2, k))).toFixed(1);
  const savedCmps = Math.round(totalRows * (heapCmpsPerRow - loserCmpsPerRow));
  return { k, heapCmpsPerRow, loserCmpsPerRow, savedCmps };
}

export function topKHeapCompare({ rows = 10_000_000, k = 100 }) {
  const fullSortCmps = Math.round(rows * Math.log2(rows));
  // Expected heap replacements for random order is O(k ln(n/k))
  const replacements = Math.round(k * Math.log(Math.max(2, rows / k)));
  const heapCmps = rows + Math.round(replacements * Math.log2(Math.max(2, k)));
  const memSavedRatio = +(rows / Math.max(1, k)).toFixed(0);
  const speedup = +(fullSortCmps / Math.max(1, heapCmps)).toFixed(1);
  return { rows, k, fullSortCmps, heapCmps, memSavedRatio, speedup };
}

export function dynamicTopKFilter({ rowGroups = 100, k = 50, orderedness = 0.7 }) {
  // Higher orderedness tightens threshold faster, skipping more remaining row groups
  const warmGroups = Math.max(1, Math.round(rowGroups * 0.1));
  const skippedGroups = Math.min(rowGroups - warmGroups, Math.round((rowGroups - warmGroups) * orderedness * 0.9));
  const scannedGroups = rowGroups - skippedGroups;
  const ioReductionPct = Math.round((skippedGroups / rowGroups) * 100);
  return { rowGroups, k, scannedGroups, skippedGroups, ioReductionPct };
}

export function parallelSortSplitters({ rows = 16_000_000, threads = 8, sampleRate = 0.001 }) {
  const sampleSize = Math.max(threads * 16, Math.round(rows * sampleRate));
  const splitters = threads - 1;
  const perThreadRows = Math.round(rows / threads);
  const speedup = +(threads * 0.84).toFixed(1);
  return { rows, threads, sampleSize, splitters, perThreadRows, speedup };
}

export function windowSortSharing({ windows = 3, sharedPrefix = true }) {
  const sortsNeeded = sharedPrefix ? 1 : windows;
  const savedSorts = windows - sortsNeeded;
  return { windows, sharedPrefix, sortsNeeded, savedSorts };
}

export function windowFrameCompare({ mode = 'ROWS', currentIdx = 2 }) {
  // Sorted values: [10, 20, 20, 30] — frame: BETWEEN 1 PRECEDING AND CURRENT ROW
  const vals = [10, 20, 20, 30];
  let sum = 0;
  let included = [];
  if (mode === 'ROWS') {
    const lo = Math.max(0, currentIdx - 1);
    included = vals.slice(lo, currentIdx + 1);
  } else if (mode === 'RANGE') {
    const cur = vals[currentIdx];
    included = vals.filter((v) => v >= cur - 10 && v <= cur);
  } else {
    // GROUPS: 1 preceding peer group through current peer group
    const distinct = [...new Set(vals)];
    const gIdx = distinct.indexOf(vals[currentIdx]);
    const allowed = new Set(distinct.slice(Math.max(0, gIdx - 1), gIdx + 1));
    included = vals.filter((v) => allowed.has(v));
  }
  sum = included.reduce((a, b) => a + b, 0);
  return { mode, currentIdx, curVal: vals[currentIdx], included, sum };
}

export function segmentTreeWindow({ n = 100_000, avgFrame = 20_000 }) {
  const naiveOps = n * avgFrame;
  const segTreeOps = Math.round(n * Math.log2(n) * 2);
  const speedup = +(naiveOps / Math.max(1, segTreeOps)).toFixed(0);
  return { n, avgFrame, naiveOps, segTreeOps, speedup };
}

export function rankingFunctionsDemo({ scores = [100, 90, 90, 80] }) {
  const rows = [];
  let dense = 0;
  for (let i = 0; i < scores.length; i++) {
    const rn = i + 1;
    const rank = i > 0 && scores[i] === scores[i - 1] ? rows[i - 1].rank : rn;
    if (i === 0 || scores[i] !== scores[i - 1]) dense += 1;
    rows.push({ score: scores[i], rowNumber: rn, rank, denseRank: dense });
  }
  return { rows };
}

export function navigationFrameDemo({ defaultFrame = true }) {
  // Values [10, 20, 30] at row index 1 (val=20)
  const lag = 10;
  const lead = 30;
  const firstVal = 10;
  const lastVal = defaultFrame ? 20 : 30; // default RANGE UNBOUNDED PRECEDING AND CURRENT ROW traps LAST_VALUE!
  return { defaultFrame, lag, lead, firstVal, lastVal };
}

export function streamingVsBatchWindow({ rows = 1_000_000, frameWidth = 100, boundedAhead = false }) {
  const mode = boundedAhead ? 'Batch (must buffer full partition)' : 'Streaming incremental (O(frame) memory)';
  const memRows = boundedAhead ? rows : frameWidth;
  return { rows, frameWidth, boundedAhead, mode, memRows };
}

export function externalSortLabBench({ rows = 5_000_000, normalized = true, memMB = 64 }) {
  const totalMB = Math.round((rows * 24) / (1024 * 1024));
  const runs = Math.max(1, Math.ceil(totalMB / memMB));
  const ms = Math.round((rows / 1e6) * (normalized ? 95 : 290));
  return { rows, totalMB, memMB, runs, normalized, ms };
}
