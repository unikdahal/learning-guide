// Pure 2D interval sweep-line model for Range / Band Join interactive SVG visualizer.
export const intervals = [
  { id: 'A', lo: 1, hi: 5 },
  { id: 'B', lo: 3, hi: 12 },
  { id: 'C', lo: 5, hi: 10 },
  { id: 'D', lo: 5, hi: 10 },
  { id: 'E', lo: 8, hi: 9 },
];

export function sweepAt({ t = 5, inclusive = false } = {}) {
  const val = Number(t);
  const results = intervals.map((w) => {
    const started = w.lo <= val;
    const notEnded = inclusive ? w.hi >= val : w.hi > val;
    const active = started && notEnded;
    return { ...w, started, notEnded, active };
  });
  const matches = results.filter((r) => r.active);
  // Naive checks all 5 intervals; sorted sweep stops once lo > t and skips ended intervals
  const sortedByStart = [...intervals].sort((a, b) => a.lo - b.lo);
  let sweepChecks = 0;
  for (const w of sortedByStart) {
    sweepChecks++;
    if (w.lo > val) break;
  }
  return {
    t: val,
    inclusive,
    results,
    matches,
    naiveChecks: intervals.length,
    sweepChecks,
  };
}
