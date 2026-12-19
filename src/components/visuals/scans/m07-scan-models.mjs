// Pure simulation models for Module 07 (2 remaining scans & pruning articles).






export function coalesceRanges(ranges, maxGapKB = 64) {
  const sorted = [...ranges].sort((a, b) => a[0] - b[0]);
  const merged = [];
  let wastedKB = 0;
  for (const [s, e] of sorted) {
    if (!merged.length || s - merged[merged.length - 1][1] > maxGapKB) {
      merged.push([s, e]);
    } else {
      wastedKB += Math.max(0, s - merged[merged.length - 1][1]);
      merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], e);
    }
  }
  return { originalCount: sorted.length, coalescedCount: merged.length, wastedKB, merged };
}

export function parquetScannerLab({ projection = true, rowGroupPrune = true, pagePrune = true } = {}) {
  let bytesKB = 1200; // 4 row groups × 300 KB (5 cols)
  if (projection) bytesKB = Math.round(bytesKB * 0.25); // 1.25 cols needed
  if (rowGroupPrune) bytesKB = Math.round(bytesKB * 0.5); // 2/4 RGs pruned
  if (pagePrune) bytesKB = Math.round(bytesKB * 0.5); // 50% pages pruned via OffsetIndex
  return {
    bytesKB,
    baselineKB: 1200,
    reductionX: Number((1200 / Math.max(1, bytesKB)).toFixed(1)),
  };
}
