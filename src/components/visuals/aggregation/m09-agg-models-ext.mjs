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
