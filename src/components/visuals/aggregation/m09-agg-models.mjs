// Remaining Module 09 simulation models.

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
