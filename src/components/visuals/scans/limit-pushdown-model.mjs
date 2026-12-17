// Pure simulation model for LIMIT pushdown, parallel local+global caps, Top-K heap, and unsafe pre-filter cap.
export const partitions = [
  {
    id: 'P0',
    rows: [
      { id: 1, amount: 5 },
      { id: 2, amount: null },
      { id: 3, amount: 40 },
      { id: 4, amount: 8 },
    ],
  },
  {
    id: 'P1',
    rows: [
      { id: 5, amount: 70 },
      { id: 6, amount: 60 },
      { id: 7, amount: 100 },
      { id: 8, amount: 0 },
    ],
  },
];

const THRESHOLD = 30;

export function simulateLimit({ mode = 'serial', limit = 3, offset = 0 } = {}) {
  const k = Math.max(0, Math.min(6, Number(limit) || 0));
  const off = Math.max(0, Math.min(3, Number(offset) || 0));
  const target = k + off;
  const allRows = partitions.flatMap((p) => p.rows.map((r) => ({ ...r, partition: p.id })));
  const allQualifying = allRows.filter((r) => r.amount !== null && r.amount >= THRESHOLD);

  if (mode === 'unsafe-prefilter') {
    const inspected = allRows.slice(0, target);
    const qualified = inspected.filter((r) => r.amount !== null && r.amount >= THRESHOLD);
    const emitted = qualified.slice(off, off + k);
    const expectedCount = Math.min(k, Math.max(0, allQualifying.length - off));
    return {
      mode,
      limit: k,
      offset: off,
      inspectedCount: inspected.length,
      totalRows: allRows.length,
      emitted,
      discarded: [],
      correct: emitted.length === expectedCount,
      note:
        emitted.length === expectedCount
          ? 'By coincidence this fixture returned enough rows, but capping raw rows before an exact filter is unsafe in general.'
          : `BUG: Stopping raw scan after ${target} rows missed qualifying rows! Returned ${emitted.length} row(s) instead of ${expectedCount}.`,
    };
  }

  if (mode === 'topk') {
    // Must examine all qualifying rows to guarantee global ORDER BY amount DESC, id ASC.
    const sorted = [...allQualifying].sort((a, b) => b.amount - a.amount || a.id - b.id);
    const emitted = sorted.slice(off, off + k);
    const discarded = sorted.slice(off + k);
    return {
      mode,
      limit: k,
      offset: off,
      inspectedCount: allRows.length,
      totalRows: allRows.length,
      emitted,
      discarded,
      correct: true,
      note: `Top-K heap inspects all ${allRows.length} rows (bounded memory of ${target} entries) so row ID 7 (amount 100) is never missed.`,
    };
  }

  if (mode === 'parallel') {
    // Each partition enforces a local cap of (offset + limit); global limit trims the union.
    const localOutputs = [];
    let inspectedCount = 0;
    for (const p of partitions) {
      let localFound = 0;
      for (const r of p.rows) {
        if (localFound >= target) break;
        inspectedCount++;
        if (r.amount !== null && r.amount >= THRESHOLD) {
          localOutputs.push({ ...r, partition: p.id });
          localFound++;
        }
      }
    }
    const emitted = localOutputs.slice(off, off + k);
    const discarded = localOutputs.slice(off + k);
    return {
      mode,
      limit: k,
      offset: off,
      inspectedCount,
      totalRows: allRows.length,
      emitted,
      discarded,
      correct: true,
      note: `Each partition caps at ${target} qualifying rows (${localOutputs.length} total candidates); the global limit emits ${emitted.length} and discards ${discarded.length}.`,
    };
  }

  // Serial unordered early termination
  const accepted = [];
  let inspectedCount = 0;
  for (const r of allRows) {
    if (accepted.length >= target) break;
    inspectedCount++;
    if (r.amount !== null && r.amount >= THRESHOLD) {
      accepted.push(r);
    }
  }
  const emitted = accepted.slice(off, off + k);
  return {
    mode: 'serial',
    limit: k,
    offset: off,
    inspectedCount,
    totalRows: allRows.length,
    emitted,
    discarded: [],
    correct: true,
    note: `Serial scan inspects ${inspectedCount} of ${allRows.length} rows and stops immediately once ${target} qualifying row(s) are collected.`,
  };
}
