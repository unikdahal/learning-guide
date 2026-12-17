// Pure logical plan operator schema & property transformation model.
export function transformSchema({ filter = true, leftJoin = false, aggregate = false, project = true, sort = false, limit = false } = {}) {
  let cols = [
    { name: 'o.id', type: 'INT64', nullable: false },
    { name: 'o.region', type: 'VARCHAR', nullable: false },
    { name: 'o.amount', type: 'INT64', nullable: true },
  ];
  let ordering = 'Unordered';
  let rowBound = 'N rows';
  const steps = [{ op: 'TableScan(orders)', cols: cols.map((c) => ({ ...c })), ordering, rowBound }];

  if (leftJoin) {
    // LEFT JOIN preserves all left rows and makes every right column NULLABLE!
    cols = [
      ...cols,
      { name: 'c.tier', type: 'VARCHAR', nullable: true },
    ];
    rowBound = '≥ N rows (fan-out possible)';
    steps.push({ op: 'LeftJoin(customers ON o.cust_id = c.id)', cols: cols.map((c) => ({ ...c })), ordering, rowBound });
  }

  if (filter) {
    rowBound = `≤ previous (${rowBound})`;
    steps.push({ op: 'Filter(o.amount > 0)', cols: cols.map((c) => ({ ...c })), ordering, rowBound });
  }

  if (aggregate) {
    cols = [
      { name: 'o.region', type: 'VARCHAR', nullable: false },
      { name: 'sum_amount', type: 'INT128', nullable: true },
      { name: 'cnt_rows', type: 'INT64', nullable: false },
    ];
    ordering = 'Unordered (hash agg)';
    rowBound = '≤ G distinct groups';
    steps.push({ op: 'Aggregate(group=[o.region], aggr=[SUM(o.amount), COUNT(*)])', cols: cols.map((c) => ({ ...c })), ordering, rowBound });
  }

  if (project) {
    cols = aggregate
      ? [cols[0], cols[1]]
      : [cols[0], cols[2]];
    steps.push({ op: `Projection(${cols.map((c) => c.name).join(', ')})`, cols: cols.map((c) => ({ ...c })), ordering, rowBound });
  }

  if (sort) {
    ordering = `Sorted by ${cols[cols.length - 1].name} DESC`;
    steps.push({ op: `Sort(${cols[cols.length - 1].name} DESC)`, cols: cols.map((c) => ({ ...c })), ordering, rowBound });
  }

  if (limit) {
    rowBound = '≤ 10 rows';
    steps.push({ op: 'Limit(10)', cols: cols.map((c) => ({ ...c })), ordering, rowBound });
  }

  return { steps, finalCols: cols, ordering, rowBound };
}
