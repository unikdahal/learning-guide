// Recorded output of lab/crates/m04-frontend/examples/catalog.rs (DataFusion 55.2): every call the
// planner made to a schema provider that logs them. Timings are from one run on a two-core cloud VM,
// with a simulated 20 ms delay per table lookup standing in for a remote catalog service.

export const traceCases = [
  {
    title: 'One table',
    sql: 'SELECT name FROM shop.customers',
    calls: ['table("customers")'],
    outcome: 'Planned. One lookup: the planner needs the table’s schema before it can bind name.',
  },
  {
    title: 'Join and subquery',
    sql: 'SELECT c.name, o.amount FROM shop.customers c JOIN shop.orders o ON o.customer_id = c.id WHERE o.id IN (SELECT order_id FROM shop.items)',
    calls: ['table("customers")', 'table("items")', 'table("orders")'],
    outcome: 'Planned. All three tables are fetched before planning starts, the subquery’s table included, in sorted order rather than query order.',
  },
  {
    title: 'CTE named like a table',
    sql: 'WITH orders AS (SELECT 1 AS id) SELECT * FROM orders',
    calls: [],
    outcome: 'Planned with no catalog calls: the CTE shadows any table called orders, so there was nothing to look up.',
  },
  {
    title: 'Misspelled table',
    sql: 'SELECT * FROM shop.orderz',
    calls: ['table("orderz")'],
    outcome: "Error during planning: table 'datafusion.shop.orderz' not found",
  },
  {
    title: 'information_schema',
    sql: "SELECT table_name, column_name, data_type FROM information_schema.columns WHERE table_schema = 'shop'",
    calls: ['table_names()', 'table("customers")', 'table("items")', 'table("orders")'],
    outcome: 'information_schema is a view over the catalog: listing columns means listing tables, then fetching each one.',
  },
];

export const timingCases = [
  { label: '1 table', lookups: 1, ms: 22.3 },
  { label: '2 tables', lookups: 2, ms: 44.0 },
  { label: '3 tables', lookups: 3, ms: 65.7 },
  { label: '1 table, named 3 times', lookups: 1, ms: 22.8 },
];
