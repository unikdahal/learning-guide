// Pure comparison scenarios showing what a SQL AST knows vs what a bound Logical Plan knows.
export const astPlanScenarios = {
  wildcard: {
    title: 'Wildcard expansion (SELECT *)',
    sql: 'SELECT * FROM orders WHERE amount > 50;',
    ast: ['Select { projection: [*], from: "orders", filter: amount > 50 }'],
    plan: [
      'Projection(orders.id: i64, orders.amount: i64, orders.status: utf8)',
      '  Filter(orders.amount > 50)',
      '    TableScan(sales.orders [id=42])',
    ],
    gaps: [
      'AST does not know how many columns * expands to.',
      'AST does not know whether orders is a table, view, or missing.',
      'AST does not know the data type of amount or whether 50 needs coercion.',
    ],
  },
  aliasOrder: {
    title: 'Alias visibility: ORDER BY vs WHERE',
    sql: 'SELECT amount * 2 AS doubled FROM orders WHERE amount > 10 ORDER BY doubled DESC;',
    ast: ['Select { projection: [amount * 2 AS doubled], where: amount > 10, order_by: [doubled DESC] }'],
    plan: [
      'Sort(doubled DESC)',
      '  Projection(orders.amount * 2 AS doubled)',
      '    Filter(orders.amount > 10)',
      '      TableScan(sales.orders)',
    ],
    gaps: [
      'AST stores clauses in written order (SELECT before WHERE).',
      'Logical plan evaluates Filter BEFORE Projection — which is why WHERE cannot see doubled, while Sort (above Projection) can!',
    ],
  },
  having: {
    title: 'Grouped filtering (WHERE vs HAVING)',
    sql: 'SELECT region, SUM(amount) FROM orders WHERE status = \'paid\' GROUP BY region HAVING SUM(amount) > 100;',
    ast: ['Select { proj: [region, SUM(amount)], where: status=\'paid\', group_by: [region], having: SUM(amount) > 100 }'],
    plan: [
      'Projection(region, sum_amount)',
      '  Filter(sum_amount > 100)  ← HAVING lowered above Aggregate',
      '    Aggregate(group=[region], aggr=[SUM(amount) AS sum_amount])',
      '      Filter(status = \'paid\')  ← WHERE lowered below Aggregate',
      '        TableScan(sales.orders)',
    ],
    gaps: [
      'AST treats WHERE and HAVING as separate syntax slots.',
      'Logical plan uses ONE Filter operator placed below or above Aggregate.',
    ],
  },
};
