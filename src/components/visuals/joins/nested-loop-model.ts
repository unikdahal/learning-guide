export type Row = { id: string; key: number | null };
export type Scenario = 'eq' | 'lt' | 'safe' | 'empty';
export type Truth = 'TRUE' | 'FALSE' | 'UNKNOWN';
export type PairStep = { i: number; j: number; block: number; result: Truth };

export function predicate(a: Row['key'], b: Row['key'], mode: Scenario): Truth {
  if (mode === 'safe') return a === b ? 'TRUE' : 'FALSE';
  if (a === null || b === null) return 'UNKNOWN';
  return (mode === 'lt' ? a < b : a === b) ? 'TRUE' : 'FALSE';
}

export function tracePairs(l: Row[], r: Row[], capacity: number, mode: Scenario): PairStep[] {
  if (!Number.isSafeInteger(capacity) || capacity < 1) throw new RangeError('positive block capacity required');
  const steps: PairStep[] = [];
  for (let start = 0; start < l.length; start += capacity) {
    for (let j = 0; j < r.length; j++) {
      for (let i = start; i < Math.min(start + capacity, l.length); i++) {
        steps.push({ i, j, block: Math.floor(start / capacity), result: predicate(l[i].key, r[j].key, mode) });
      }
    }
  }
  return steps;
}
