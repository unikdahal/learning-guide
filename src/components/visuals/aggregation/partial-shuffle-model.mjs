// Pure network shuffle reduction model for Partial + Final aggregation vs Direct Shuffle.
export function partialShuffleModel({ inputRows = 10_000_000, distinctGroups = 1_000, workers = 8, rowBytes = 32, stateBytes = 40 } = {}) {
  const n = Math.max(1, Number(inputRows));
  const g = Math.max(1, Math.min(n, Number(distinctGroups)));
  const w = Math.max(1, Number(workers));

  const directShuffleBytes = n * rowBytes;
  // Each worker sees n/w rows; expected distinct groups per worker via occupancy approximation: G * (1 - ((G-1)/G)^(n/w))
  const rowsPerWorker = n / w;
  const expectedPerWorker = g <= 1 ? 1 : Math.min(rowsPerWorker, g * (1 - Math.pow(1 - 1 / g, rowsPerWorker)));
  const totalPartialStates = Math.round(w * expectedPerWorker);
  const partialShuffleBytes = totalPartialStates * stateBytes;

  const reductionFactor = partialShuffleBytes > 0 ? directShuffleBytes / partialShuffleBytes : 1;
  const shouldBypass = reductionFactor < 1.25;

  return {
    inputRows: n,
    distinctGroups: g,
    workers: w,
    directShuffleMB: Math.round((directShuffleBytes / 1e6) * 100) / 100,
    partialShuffleMB: Math.round((partialShuffleBytes / 1e6) * 100) / 100,
    totalPartialStates,
    reductionFactor: Math.round(reductionFactor * 100) / 100,
    shouldBypass,
  };
}
