// Remaining Module 09 simulation models.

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
