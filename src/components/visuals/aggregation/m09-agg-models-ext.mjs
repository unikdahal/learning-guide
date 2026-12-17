// Pure simulation models for remaining 3 Module 09 Aggregation articles (#14–#16)

export function aggPushdownCost({ factRows = 10_000_000, groups = 50_000, dimRows = 100_000 }) {
  const joinFirstWork = factRows + factRows; // join 10M then agg 10M
  const pushdownWork = factRows + groups; // agg 10M -> 50K, then join 50K
  const speedup = +(joinFirstWork / Math.max(1, pushdownWork)).toFixed(2);
  const reduction = +(factRows / Math.max(1, groups)).toFixed(1);
  return { factRows, groups, dimRows, joinFirstWork, pushdownWork, speedup, reduction, paysOff: reduction > 2.0 };
}

export function adaptiveSkipPartial({ rows = 5_000_000, distinctGroups = 4_000_000, threshold = 0.75 }) {
  const ratio = +(distinctGroups / Math.max(1, rows)).toFixed(2);
  const skipped = ratio >= threshold;
  const naiveHashOps = rows + distinctGroups;
  const adaptiveHashOps = skipped ? rows + 65_536 : naiveHashOps; // probes 64K rows then bypasses
  const savedOps = Math.max(0, naiveHashOps - adaptiveHashOps);
  return { rows, distinctGroups, ratio, skipped, naiveHashOps, adaptiveHashOps, savedOps };
}

export function rustVecAggBench({ rows = 2_000_000, groups = 10_000, vectorized = true }) {
  const nsPerRow = vectorized ? (groups <= 65_536 ? 4.2 : 13.5) : 52.0;
  const totalMs = +((rows * nsPerRow) / 1e6).toFixed(1);
  const throughputMrows = +(rows / (totalMs * 1000)).toFixed(1);
  return { rows, groups, vectorized, nsPerRow, totalMs, throughputMrows };
}
