// Pure subquery representation model: Scalar, EXISTS (Semi), IN, and NOT IN (Anti vs Mark Join NULL trap).
export const outerRows = [
  { id: 'c1', dept: 10 },
  { id: 'c2', dept: 20 },
  { id: 'c3', dept: null },
];

export function evaluateSubquery({ kind = 'not_in', innerHasNull = true, innerEmpty = false } = {}) {
  const baseInner = innerEmpty ? [] : innerHasNull ? [10, null] : [10];

  if (kind === 'exists') {
    // EXISTS (SELECT 1 FROM d WHERE d.id = c.dept)
    const rows = outerRows.map((o) => {
      const match = o.dept !== null && baseInner.some((d) => d !== null && d === o.dept);
      return { ...o, mark: match ? 'TRUE' : 'FALSE', kept: match };
    });
    return {
      kind,
      inner: baseInner,
      operator: 'LeftSemiJoin (or Apply + EXISTS)',
      rows,
      note: 'EXISTS checks row presence, never returning UNKNOWN. NULL in inner rows cannot poison EXISTS.',
    };
  }

  if (kind === 'in') {
    const rows = outerRows.map((o) => {
      if (baseInner.length === 0) return { ...o, mark: 'FALSE', kept: false };
      if (o.dept === null) return { ...o, mark: 'UNKNOWN', kept: false };
      if (baseInner.includes(o.dept)) return { ...o, mark: 'TRUE', kept: true };
      if (baseInner.includes(null)) return { ...o, mark: 'UNKNOWN', kept: false };
      return { ...o, mark: 'FALSE', kept: false };
    });
    return {
      kind,
      inner: baseInner,
      operator: 'LeftSemiJoin (in WHERE) or LeftMarkJoin (in SELECT/OR)',
      rows,
      note: 'In a top-level WHERE clause, UNKNOWN is rejected just like FALSE, so IN behaves like a Semi Join.',
    };
  }

  // NOT IN — classic 3VL NULL trap!
  const rows = outerRows.map((o) => {
    if (baseInner.length === 0) return { ...o, mark: 'TRUE', kept: true };
    if (o.dept === null) return { ...o, mark: 'UNKNOWN', kept: false };
    if (baseInner.includes(o.dept)) return { ...o, mark: 'FALSE', kept: false };
    if (baseInner.includes(null)) return { ...o, mark: 'UNKNOWN (NULL trap!)', kept: false };
    return { ...o, mark: 'TRUE', kept: true };
  });
  return {
    kind: 'not_in',
    inner: baseInner,
    operator: 'LeftMarkJoin (NULL-aware Anti Join)',
    rows,
    note: innerHasNull && !innerEmpty
      ? 'NULL TRAP: Because inner contains NULL, 20 != NULL evaluates to UNKNOWN, so NOT IN returns ZERO rows! An ordinary Anti Join would be WRONG here without NULL-aware Mark Join semantics.'
      : 'With no NULLs in inner (or empty inner), non-matching non-NULL outer rows evaluate to TRUE.',
  };
}
