export function rustVecAggBench({ rows = 2_000_000, groups = 10_000, vectorized = true }) {
  const nsPerRow = vectorized ? (groups <= 65_536 ? 4.2 : 13.5) : 52.0;
  const totalMs = +((rows * nsPerRow) / 1e6).toFixed(1);
  const throughputMrows = +(rows / (totalMs * 1000)).toFixed(1);
  return { rows, groups, vectorized, nsPerRow, totalMs, throughputMrows };
}
