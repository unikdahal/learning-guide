// Pure deterministic simulation models for Module 21 (Performance engineering, all 12 articles).

export function benchMethodSim({
  runs = 10,
  controlled = true,
} = {}) {
  const noisePct = controlled ? Number((12 / Math.sqrt(Math.max(1, runs))).toFixed(1)) : 28.0;
  return { runs, noisePct, note: controlled ? `${runs} controlled pinned runs reduce measurement uncertainty to ±${noisePct}%.` : `Uncontrolled variables (CPU turbo, background cron, mixed cache) inject ±${noisePct}% noise.` };
}

export function benchSuiteSim({ suite = 'clickbench' } = {}) {
  const map = {
    'tpc-h': { shape: '8 tables, 22 BI queries, uniform synthetic data', blindSpot: 'No column correlation or skew; favors clean star-join plans.' },
    'tpc-ds': { shape: '24 tables, 99 complex queries (CTEs, rollups, windows)', blindSpot: 'Heavy optimizer stress test, still mostly synthetic distributions.' },
    'clickbench': { shape: '1 wide 100M-row denormalized web-analytics table, 43 queries', blindSpot: 'Zero joins — tests single-table scan, string, and agg speed only.' },
  };
  return { suite, ...(map[suite] || map['clickbench']) };
}

export function microVsE2eSim({
  kernelSharePct = 15,
  kernelSpeedup = 4,
} = {}) {
  const frac = kernelSharePct / 100;
  const e2eSpeedup = Number((1 / ((1 - frac) + frac / Math.max(1, kernelSpeedup))).toFixed(2));
  return { e2eSpeedup, note: `Amdahl's Law: a ${kernelSpeedup}× microbenchmark speedup on ${kernelSharePct}% of query time yields only ${e2eSpeedup}× end-to-end!` };
}

export function coldWarmSim({
  cacheState = 'cold',
  dataGB = 20,
} = {}) {
  const sec = cacheState === 'cold' ? Number((dataGB / 1.8).toFixed(1)) : Number((dataGB / 18.0).toFixed(1));
  return { cacheState, sec, note: cacheState === 'cold' ? `Cold run (dropped OS page cache) reads ${dataGB} GB from NVMe/S3 (~${sec}s).` : `Warm run hits OS page cache / JIT-compiled code (~${sec}s — 10× faster, not comparable to cold runs!).` };
}

export function benchStatsSim({
  meanA = 100,
  meanB = 92,
  stdev = 12,
  n = 10,
} = {}) {
  const se = stdev * Math.sqrt(2 / Math.max(2, n));
  const tStat = Number((Math.abs(meanA - meanB) / Math.max(0.001, se)).toFixed(2));
  const significant = tStat >= 2.1;
  return { tStat, significant, note: significant ? `t = ${tStat} (≥ 2.1): difference (${meanA}ms vs ${meanB}ms) is statistically significant across n=${n} runs.` : `t = ${tStat} (< 2.1): difference is indistinguishable from noise at n=${n} runs.` };
}

export function flameGraphSim({ topFrame = 'hash_probe', sharePct = 48 } = {}) {
  const advice = topFrame === 'hash_probe'
    ? 'Wide hash_probe plateau → prefetch buckets, shrink key representation, or add Bloom filter.'
    : topFrame === 'decompress'
      ? 'Wide Zstd/Snappy plateau → push projections/filters earlier or switch to LZ4 for hot cache.'
      : 'Wide malloc/free plateau → pool Arrow buffers and pre-size vectors.';
  return { topFrame, sharePct, note: `${topFrame} occupies ${sharePct}% of CPU samples: ${advice}` };
}

export function memProfileSim({
  peakMB = 1200,
  liveMB = 420,
} = {}) {
  const spikeRatio = Number((peakMB / Math.max(1, liveMB)).toFixed(2));
  return { spikeRatio, note: `Peak RSS (${peakMB} MB) is ${spikeRatio}× steady-state live heap (${liveMB} MB) — inspect transient batch copies & spill buffers.` };
}

export function queryMetricsSim({
  rowsInM = 50,
  rowsOutM = 2,
  spillGB = 12,
} = {}) {
  const selectivityPct = Number(((rowsOutM / Math.max(0.01, rowsInM)) * 100).toFixed(1));
  return { selectivityPct, note: `EXPLAIN ANALYZE shows ${selectivityPct}% filter selectivity and ${spillGB} GB spill — push filter below join/scan to eliminate spill.` };
}

export function slowQueryChecklistSim({ symptom = 'high-spill' } = {}) {
  const map = {
    'high-spill': 'Check join build-side order, increase shuffle partitions, or add memory / broadcast threshold.',
    'high-skew': 'Inspect Max/Median task ratio; enable AQE skew splitting or salt hot keys.',
    'high-scan': 'Verify partition pruning, manifest column stats, and Parquet projection pushdown.',
  };
  return { symptom, note: map[symptom] || map['high-spill'] };
}

export function tmaSim({
  retiring = 28,
  backendBound = 54,
  frontendBound = 10,
  badSpec = 8,
} = {}) {
  const dominant = backendBound >= retiring && backendBound >= badSpec ? 'Backend Bound (DRAM / L3 cache misses)' : badSpec >= 20 ? 'Bad Speculation (branch mispredicts)' : 'Retiring (compute-saturated)';
  return { dominant, note: `TMA slots (Ret ${retiring}%, Back ${backendBound}%, Front ${frontendBound}%, Spec ${badSpec}%) → primary bottleneck: ${dominant}.` };
}

export function ciRegressionSim({
  deltaPct = 6,
  ciNoisePct = 4,
} = {}) {
  const alert = deltaPct > ciNoisePct * 1.5;
  return { alert, note: alert ? `+${deltaPct}% exceeds 1.5× CI noise floor (±${ciNoisePct}%) → real regression flagged!` : `+${deltaPct}% falls inside CI noise band (±${ciNoisePct}%) → re-run on dedicated bare-metal runner before alerting.` };
}

export function perfWriteupSim({ hasHardware = true, hasCaveats = true } = {}) {
  const credible = hasHardware && hasCaveats;
  return { credible, note: credible ? 'Reproducible report: specifies exact hardware, dataset SF, cold/warm state, p50/p95 variance, and known caveats.' : 'Incomplete write-up: missing hardware specs or caveats makes benchmark claims unverifiable.' };
}
