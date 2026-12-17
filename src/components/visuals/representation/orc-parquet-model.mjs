// Pure simulation model for comparing ORC stripe/row-index pruning vs Parquet row-group/page-index pruning.
export const rows = [
  { id: 1, amount: 10 },
  { id: 2, amount: 20 },
  { id: 3, amount: 30 },
  { id: 4, amount: 40 },
  { id: 5, amount: 50 },
  { id: 6, amount: 60 },
  { id: 7, amount: 70 },
  { id: 8, amount: 80 },
];

export const parquetLayouts = {
  article: {
    label: 'Article fixture ([1,3], [4,4], [5,7], [8,8])',
    groups: [
      { id: 0, pages: [{ id: 'P0', start: 0, end: 3, bytes: 36 }, { id: 'P1', start: 3, end: 4, bytes: 16 }] },
      { id: 1, pages: [{ id: 'P2', start: 4, end: 7, bytes: 36 }, { id: 'P3', start: 7, end: 8, bytes: 16 }] },
    ],
  },
  uniform: {
    label: 'Uniform 2-row pages ([1,2], [3,4], [5,6], [7,8])',
    groups: [
      { id: 0, pages: [{ id: 'P0', start: 0, end: 2, bytes: 26 }, { id: 'P1', start: 2, end: 4, bytes: 26 }] },
      { id: 1, pages: [{ id: 'P2', start: 4, end: 6, bytes: 26 }, { id: 'P3', start: 6, end: 8, bytes: 26 }] },
    ],
  },
  coarse: {
    label: 'Single page per row group ([1,4], [5,8])',
    groups: [
      { id: 0, pages: [{ id: 'P0', start: 0, end: 4, bytes: 48 }] },
      { id: 1, pages: [{ id: 'P1', start: 4, end: 8, bytes: 48 }] },
    ],
  },
};

function overlaps(minVal, maxVal, lo, hi) {
  return !(maxVal < lo || minVal > hi);
}

export function simulateComparison({ lo = 5, hi = 6, orcStride = 2, parquetLayout = 'article', bloomEnabled = false } = {}) {
  const low = Math.min(lo, hi);
  const high = Math.max(lo, hi);
  const isEquality = low === high;
  const layout = parquetLayouts[parquetLayout] ?? parquetLayouts.article;

  // ORC: 2 stripes of 4 rows each, split into row-index groups of size orcStride (2 or 4).
  const stride = orcStride === 4 ? 4 : 2;
  const orcStripes = [
    { id: 0, start: 0, end: 4 },
    { id: 1, start: 4, end: 8 },
  ].map((s) => {
    const slice = rows.slice(s.start, s.end);
    const min = Math.min(...slice.map((r) => r.id));
    const max = Math.max(...slice.map((r) => r.id));
    const coarseKeep = overlaps(min, max, low, high);
    const groups = [];
    for (let pos = s.start; pos < s.end; pos += stride) {
      const end = Math.min(s.end, pos + stride);
      const gSlice = rows.slice(pos, end);
      const gMin = Math.min(...gSlice.map((r) => r.id));
      const gMax = Math.max(...gSlice.map((r) => r.id));
      let keep = coarseKeep && overlaps(gMin, gMax, low, high);
      let reason = !coarseKeep ? 'Skipped by stripe min/max' : keep ? 'Overlaps range' : 'Skipped by row-index min/max';
      if (keep && bloomEnabled && isEquality && !gSlice.some((r) => r.id === low)) {
        keep = false;
        reason = 'Rejected by ORC row-group Bloom filter';
      }
      groups.push({ start: pos, end, min: gMin, max: gMax, keep, reason, bytes: (end - pos) * 12 });
    }
    return { ...s, min, max, coarseKeep, groups };
  });

  // Parquet: 2 row groups with configurable page boundaries.
  const parquetGroups = layout.groups.map((rg) => {
    const start = rg.pages[0].start;
    const end = rg.pages[rg.pages.length - 1].end;
    const slice = rows.slice(start, end);
    const min = Math.min(...slice.map((r) => r.id));
    const max = Math.max(...slice.map((r) => r.id));
    let coarseKeep = overlaps(min, max, low, high);
    let bloomRejected = false;
    if (coarseKeep && bloomEnabled && isEquality && !slice.some((r) => r.id === low)) {
      coarseKeep = false;
      bloomRejected = true;
    }
    const pages = rg.pages.map((p) => {
      const pSlice = rows.slice(p.start, p.end);
      const pMin = Math.min(...pSlice.map((r) => r.id));
      const pMax = Math.max(...pSlice.map((r) => r.id));
      const keep = coarseKeep && overlaps(pMin, pMax, low, high);
      const reason = bloomRejected
        ? 'Rejected by chunk Bloom filter'
        : !coarseKeep
          ? 'Skipped by row-group min/max'
          : keep
            ? 'Overlaps ColumnIndex bounds'
            : 'Skipped by ColumnIndex';
      return { ...p, min: pMin, max: pMax, keep, reason };
    });
    return { id: rg.id, start, end, min, max, coarseKeep, bloomRejected, pages };
  });

  const orcCandidates = orcStripes.flatMap((s) => s.groups.filter((g) => g.keep).flatMap((g) => rows.slice(g.start, g.end)));
  const parquetCandidates = parquetGroups.flatMap((rg) => rg.pages.filter((p) => p.keep).flatMap((p) => rows.slice(p.start, p.end)));
  const orcBytes = orcStripes.flatMap((s) => s.groups.filter((g) => g.keep)).reduce((acc, g) => acc + g.bytes, 0);
  const parquetBytes = parquetGroups.flatMap((rg) => rg.pages.filter((p) => p.keep)).reduce((acc, p) => acc + p.bytes, 0);
  const exactMatches = rows.filter((r) => r.id >= low && r.id <= high);

  return {
    lo: low,
    hi: high,
    isEquality,
    orcStripes,
    parquetGroups,
    orcCandidates,
    parquetCandidates,
    orcBytes,
    parquetBytes,
    exactMatches,
  };
}
