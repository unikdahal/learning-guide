// The plan is recorded output of lab/crates/m04-frontend/examples/lowering.rs (DataFusion 55.2,
// before optimization). Each step names the SQL clause and the plan lines (0 = top) it produced.

export const loweringSql =
  'SELECT c.region, sum(o.amount) AS total FROM orders o JOIN customers c ON o.customer_id = c.id WHERE o.amount > 5 GROUP BY c.region HAVING count(*) > 1 ORDER BY total DESC LIMIT 3';

export const loweringPlan = [
  'Limit: skip=0, fetch=3',
  '  Sort: total DESC NULLS FIRST',
  '    Projection: c.region, sum(o.amount) AS total',
  '      Filter: count(Int64(1)) > Int64(1)',
  '        Aggregate: groupBy=[[c.region]], aggr=[[sum(o.amount), count(Int64(1))]]',
  '          Filter: o.amount > Int64(5)',
  '            Inner Join:  Filter: o.customer_id = c.id',
  '              SubqueryAlias: o',
  '                TableScan: orders',
  '              SubqueryAlias: c',
  '                TableScan: customers',
];

export const loweringSteps = [
  {
    clause: 'FROM orders o JOIN customers c ON o.customer_id = c.id',
    lines: [6, 7, 8, 9, 10],
    note: 'FROM comes first. Each table becomes a scan, each alias a SubqueryAlias that renames the qualifier, and the ON condition becomes the join’s filter.',
  },
  {
    clause: 'WHERE o.amount > 5',
    lines: [5],
    note: 'WHERE filters joined rows before any grouping, which is why it can’t mention an aggregate.',
  },
  {
    clause: 'GROUP BY c.region',
    lines: [4],
    note: 'The planner collects every aggregate call in SELECT, HAVING and ORDER BY: sum(o.amount) from SELECT and count(*) from HAVING. One Aggregate computes them all, and its output is the group keys plus one column per aggregate.',
  },
  {
    clause: 'HAVING count(*) > 1',
    lines: [3],
    note: 'HAVING becomes a Filter above the Aggregate. It reads count(Int64(1)), an aggregate column that the SELECT list never shows.',
  },
  {
    clause: 'SELECT c.region, sum(o.amount) AS total',
    lines: [2],
    note: 'The projection picks and names the output columns. sum(o.amount) is no longer a computation here, just a reference to the Aggregate’s column.',
  },
  {
    clause: 'ORDER BY total DESC',
    lines: [1],
    note: 'Sort goes above the projection, so it can use the alias total. DataFusion places NULLs first for DESC by default.',
  },
  {
    clause: 'LIMIT 3',
    lines: [0],
    note: 'LIMIT is the last operator: it can only count rows once their order is fixed.',
  },
];
