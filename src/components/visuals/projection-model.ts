export const columns = [
  { name: 'id', bytes: 8 },
  { name: 'amount', bytes: 8 },
  { name: 'status', bytes: 4 },
  { name: 'note', bytes: 40 },
] as const;
export type Column = typeof columns[number]['name'];
export type Query = 'filtered' | 'reordered' | 'count';
type Row = { id: number; amount: number | null; status: string | null; note: string };
export const groups: readonly (readonly Row[])[] = [
  [{ id: 11, amount: 90, status: 'paid', note: 'alpha' },
   { id: 12, amount: 90, status: null, note: 'beta' }],
  [{ id: 13, amount: null, status: 'paid', note: 'gamma' },
   { id: 14, amount: 90, status: 'paid', note: 'delta' }],
] as const;
export const queries: Record<Query, { sql: string; output: readonly string[]; needed: readonly Column[] }> = {
  filtered: { sql: "SELECT amount FROM orders WHERE status = 'paid'", output: ['amount'], needed: ['amount', 'status'] },
  reordered: { sql: 'SELECT amount, id, amount FROM orders', output: ['amount', 'id', 'amount'], needed: ['amount', 'id'] },
  count: { sql: 'SELECT COUNT(*) FROM orders', output: ['count'], needed: [] },
};
export function projectionScan(query: Query, push: boolean, step: number) {
  const q = queries[query];
  const done = Math.max(0, Math.min(groups.length, step));
  let offset = 4;
  const chunks = groups.map((rows, group) => columns.map(c => {
    const start = offset;
    offset += c.bytes;
    const required = q.needed.includes(c.name);
    return { ...c, start, end: offset, required, read: !push || required,
      processed: group < done, values: rows.map(r => r[c.name]) };
  }));
  const rows = groups.slice(0, done).flatMap(g => [...g]);
  const output: (number | null)[][] = query === 'count' ? (step >= 3 ? [[rows.length]] : [])
    : rows.flatMap(r => query === 'filtered'
      ? r.status === 'paid' ? [[r.amount]] : []
      : [[r.amount, r.id, r.amount]]);
  return { chunks, bytes: chunks.flat().filter(c => c.processed && c.read).reduce((n,c) => n + c.bytes, 0),
    output, count: rows.length, fullBytes: chunks.flat().reduce((n,c) => n+c.bytes,0) };
}
