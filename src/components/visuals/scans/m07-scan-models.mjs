// Pure simulation models for Module 07 (1 remaining scans & pruning article).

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
