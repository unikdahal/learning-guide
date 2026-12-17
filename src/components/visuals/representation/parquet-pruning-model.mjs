// Pure simulation model for Parquet Row-Group Zone Maps, ColumnIndex/OffsetIndex, and Split-Block Bloom Filter.
export const prices = [10, 12, 15, 18, 20, 23, 27, 29, 35, 39, 42, 49];

export const pricePages = [
  { id: 'P0', start: 0, end: 4, min: 10, max: 18, offset: 100, bytes: 40 },
  { id: 'P1', start: 4, end: 8, min: 20, max: 29, offset: 140, bytes: 40 },
  { id: 'P2', start: 8, end: 12, min: 35, max: 49, offset: 180, bytes: 40 },
];

export const payloadPages = [
  { id: 'Q0', start: 0, end: 3, offset: 300, bytes: 60 },
  { id: 'Q1', start: 3, end: 6, offset: 360, bytes: 60 },
  { id: 'Q2', start: 6, end: 9, offset: 420, bytes: 60 },
  { id: 'Q3', start: 9, end: 12, offset: 480, bytes: 60 },
];

// Deterministic teaching Bloom false-positive set (absent values that collide in the toy 256-bit block).
export const bloomFalsePositives = new Set([25]);

export function simulateParquetPruning({
  mode = 'range',
  lo = 23,
  hi = 27,
  eqTarget = 24,
  usePageIndex = true,
  useBloom = true,
} = {}) {
  const low = mode === 'equality' ? eqTarget : Math.min(lo, hi);
  const high = mode === 'equality' ? eqTarget : Math.max(lo, hi);
  const rgMin = prices[0];
  const rgMax = prices[prices.length - 1];
  const rgOverlaps = !(rgMax < low || rgMin > high);

  let bloomVerdict = 'Not applicable (range predicate)';
  let bloomRejected = false;
  if (mode === 'equality') {
    if (!useBloom) {
      bloomVerdict = 'Disabled';
    } else if (prices.includes(eqTarget)) {
      bloomVerdict = 'Possibly present (true hit — must decode)';
    } else if (bloomFalsePositives.has(eqTarget)) {
      bloomVerdict = 'Possibly present (false positive — must decode and reject)';
    } else {
      bloomVerdict = 'Definitely absent (chunk skipped without reading pages)';
      bloomRejected = true;
    }
  }

  const chunkKept = rgOverlaps && !bloomRejected;

  const pPages = pricePages.map((p) => {
    const keep = chunkKept && (!usePageIndex || !(p.max < low || p.min > high));
    const reason = !rgOverlaps
      ? 'Skipped by row-group min/max'
      : bloomRejected
        ? 'Skipped by chunk Bloom filter'
        : !usePageIndex
          ? 'Read (ColumnIndex disabled)'
          : keep
            ? 'Overlaps ColumnIndex bounds'
            : 'Skipped by ColumnIndex';
    return { ...p, keep, reason };
  });

  const candidateIntervals = pPages.filter((p) => p.keep).map((p) => [p.start, p.end]);

  const qPages = payloadPages.map((q) => {
    const overlapsCandidate = candidateIntervals.some(([s, e]) => q.start < e && s < q.end);
    const keep = chunkKept && (!usePageIndex || overlapsCandidate);
    const reason = !chunkKept
      ? 'Skipped with row group'
      : !usePageIndex
        ? 'Read (OffsetIndex disabled)'
        : keep
          ? 'Overlaps retained price row interval'
          : 'Skipped via OffsetIndex row map';
    return { ...q, keep, reason };
  });

  const totalBytes = pricePages.reduce((a, p) => a + p.bytes, 0) + payloadPages.reduce((a, q) => a + q.bytes, 0);
  const readBytes =
    pPages.filter((p) => p.keep).reduce((a, p) => a + p.bytes, 0) +
    qPages.filter((q) => q.keep).reduce((a, q) => a + q.bytes, 0);

  const exactRows = [];
  for (let i = 0; i < prices.length; i++) {
    if (prices[i] >= low && prices[i] <= high) {
      exactRows.push({ row: i, price: prices[i], payload: `R${i}` });
    }
  }

  return {
    mode,
    lo: low,
    hi: high,
    rgOverlaps,
    bloomVerdict,
    bloomRejected,
    chunkKept,
    pPages,
    qPages,
    totalBytes,
    readBytes,
    savedBytes: totalBytes - readBytes,
    savedPct: Math.round(((totalBytes - readBytes) / totalBytes) * 1000) / 10,
    exactRows,
  };
}
