// Pure memory footprint model comparing Dense Bitmap vs 32-bit Selection Vector vs Materialized Row Copy.
export function filterFootprint({ batchRows = 8192, selectivityPct = 5, rowBytes = 32 } = {}) {
  const n = Math.max(64, Number(batchRows));
  const s = Math.max(0, Math.min(100, Number(selectivityPct))) / 100;
  const width = Math.max(4, Number(rowBytes));
  const surviving = Math.round(n * s);

  const bitmapBytes = Math.ceil(n / 8); // 1 bit per row
  const selVecBytes = surviving * 4; // u32 index per surviving row
  const materializedBytes = surviving * width; // copied payload bytes

  // Exact crossover where selVecBytes == bitmapBytes: 4 * n * s == n / 8 => s == 1/32 = 3.125%
  const winner = selVecBytes < bitmapBytes ? 'selection-vector' : 'bitmap';
  return {
    batchRows: n,
    selectivityPct: Math.round(s * 1000) / 10,
    surviving,
    bitmapBytes,
    selVecBytes,
    materializedBytes,
    crossoverPct: 3.125,
    winner,
  };
}
