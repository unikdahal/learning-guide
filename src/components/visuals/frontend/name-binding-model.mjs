// Pure lexical scope chain and correlated column resolver model.
export const bindingScenarios = {
  unqualified: {
    title: 'Unqualified single-table reference',
    sql: 'SELECT amount FROM orders;',
    scopes: [{ level: 'Inner FROM', tables: [{ alias: 'orders', cols: ['id', 'cust_id', 'amount'] }] }],
    target: 'amount',
    outcome: { ok: true, resolved: 'orders.amount (col #2)', depth: 0, note: 'Unique match in local FROM scope.' },
  },
  ambiguous: {
    title: 'Ambiguous column across JOIN',
    sql: 'SELECT id FROM orders JOIN customers ON orders.cust_id = customers.id;',
    scopes: [
      {
        level: 'Inner FROM',
        tables: [
          { alias: 'orders', cols: ['id', 'cust_id', 'amount'] },
          { alias: 'customers', cols: ['id', 'name'] },
        ],
      },
    ],
    target: 'id',
    outcome: { ok: false, error: 'Ambiguous column "id": matches both orders.id and customers.id. Qualify with table alias.' },
  },
  shadowing: {
    title: 'Alias hides original table name',
    sql: 'SELECT orders.amount FROM orders AS o;',
    scopes: [{ level: 'Inner FROM', tables: [{ alias: 'o', cols: ['id', 'cust_id', 'amount'] }] }],
    target: 'orders.amount',
    outcome: { ok: false, error: 'Unknown qualifier "orders": once aliased AS o, SQL hides the original table name in this scope.' },
  },
  correlated: {
    title: 'Correlated outer reference in subquery',
    sql: 'SELECT c.name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.cust_id = c.id);',
    scopes: [
      { level: 'Inner subquery FROM', tables: [{ alias: 'o', cols: ['id', 'cust_id', 'amount'] }] },
      { level: 'Outer query FROM', tables: [{ alias: 'c', cols: ['id', 'name'] }] },
    ],
    target: 'c.id',
    outcome: { ok: true, resolved: 'outer(1): c.id (correlated parameter)', depth: 1, note: 'Not found in inner scope (o); binder walks up to outer scope (c) and records a correlated outer reference.' },
  },
};
