// Pure AST-to-Logical-Plan lowering sequence model.
export const loweringSteps = [
  {
    clause: '1. FROM / JOIN',
    planNode: 'TableScan(orders) ⋈ TableScan(customers)',
    visible: 'orders.{id, cust_id, region, amount}, customers.{id, tier}',
    note: 'Builds the base relation tree first—even though SELECT appears first in SQL text.',
  },
  {
    clause: '2. WHERE',
    planNode: 'Filter(orders.amount > 0)',
    visible: 'Base table columns only (SELECT aliases like total do NOT exist yet!)',
    note: 'Row-level predicate rejects non-matching rows before grouping.',
  },
  {
    clause: '3. GROUP BY + Aggregates',
    planNode: 'Aggregate(group=[region], aggr=[SUM(amount) AS __agg0])',
    visible: 'Grouping keys + computed aggregate expressions',
    note: 'Collapses raw rows into one row per distinct group key; non-grouped columns vanish.',
  },
  {
    clause: '4. HAVING',
    planNode: 'Filter(__agg0 > 100)',
    visible: 'Grouping keys + aggregate results',
    note: 'A normal Filter operator placed ABOVE Aggregate.',
  },
  {
    clause: '5. SELECT Projection',
    planNode: 'Projection(region, __agg0 AS total)',
    visible: 'region, total (aliases now materialized in output schema)',
    note: 'Binds output names and expressions, creating the alias total.',
  },
  {
    clause: '6. ORDER BY',
    planNode: 'Sort(total DESC)',
    visible: 'Projection aliases (total) + input columns if needed',
    note: 'Because Sort sits above Projection, ORDER BY total DESC resolves cleanly.',
  },
  {
    clause: '7. LIMIT / OFFSET',
    planNode: 'Limit(fetch=10, skip=0)',
    visible: 'Unchanged schema (region, total)',
    note: 'Caps the ordered stream last so Top-10 sees the globally sorted result.',
  },
];
