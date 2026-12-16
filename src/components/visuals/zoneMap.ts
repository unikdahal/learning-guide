export type Row = { id: number; value: number | null };
export type Layout = 'sorted' | 'striped';
export type Stats = { min: number; max: number } | null;
export type Block = { rows: Row[]; bounds: Stats; reason: string; read: boolean; matches: Row[] };

// A single flat nullable integer column. Missing bounds must never imply an empty block.
export function zoneScan(layout: Layout, lo: number, hi: number, nullable: boolean, missing: boolean): Block[] {
  if (!Number.isInteger(lo) || !Number.isInteger(hi) || lo > hi) throw new Error('Invalid inclusive interval');
  const rows: Row[] = Array.from({ length: 16 }, (_, i) => ({
    id: i + 1, value: nullable && i >= 12 ? null : nullable && i === 7 ? 7 : i + 1,
  }));
  // Sorted means ascending non-null values followed by NULLs. Striped is a permutation.
  const ordered = layout === 'sorted' ? rows : Array.from({ length: 16 }, (_, i) => rows[(i % 4) * 4 + Math.floor(i / 4)]);
  return Array.from({ length: 4 }, (_, i) => {
    const group = ordered.slice(i * 4, i * 4 + 4);
    const values = group.flatMap(r => r.value === null ? [] : [r.value]);
    const bounds = missing && i === 0 || values.length === 0 ? null : { min: Math.min(...values), max: Math.max(...values) };
    // The model always knows null count, even when bounds are missing.
    const allNull = values.length === 0;
    const read = !allNull && (bounds === null || (bounds.max >= lo && bounds.min <= hi));
    const reason = allNull ? 'Skip: all NULL' : bounds === null ? 'Read: bounds unknown' : bounds.max < lo ? 'Skip: max below lower bound' : bounds.min > hi ? 'Skip: min above upper bound' : 'Read: ranges overlap';
    const matches = read ? group.filter(r => r.value !== null && r.value >= lo && r.value <= hi) : [];
    return { rows: group, bounds, read, reason, matches };
  });
}
