// Scope chains for "Name resolution and binding".
// `scopes` follows PostgreSQL's documented rules, in the order a lookup tries them.
// `results` are recorded output: PostgreSQL 16.15 (psql), DuckDB 2.0.1 and SQLite 3.53.1 (Python),
// DataFusion 55.2 (lab example `binding`). Table t holds (x, y) = (1,10), (2,20), (3,30), (4,40).
// state: hit = the name binds here; miss = searched, not found; ambiguous = found twice;
//        alt = not searched by standard SQL, but DuckDB and SQLite fall back to it.

export const engines = ['PostgreSQL', 'DuckDB', 'SQLite', 'DataFusion'];

export const scopeCases = [
  {
    title: 'Alias in WHERE',
    parts: ['SELECT x * 10 AS z FROM t WHERE ', 'z', ' > 20'],
    scopes: [
      { label: 'FROM t', cols: 'x, y', state: 'miss' },
      { label: 'SELECT-list aliases', cols: 'z = x * 10', state: 'alt' },
    ],
    rule: 'WHERE runs before the SELECT list exists, so standard SQL searches only the FROM clause. z is not there.',
    results: [
      'ERROR: column "z" does not exist',
      '30 · 40',
      '30 · 40',
      'ERROR: No field named z. Valid fields are t.x, t.y.',
    ],
  },
  {
    title: 'Alias that shadows a column, in WHERE',
    parts: ['SELECT x AS y FROM t WHERE ', 'y', ' > 15'],
    scopes: [
      { label: 'FROM t', cols: 'x, y', state: 'hit' },
      { label: 'SELECT-list aliases', cols: 'y = x', state: 'alt' },
    ],
    rule: 't has a real column y, so every engine uses it. DuckDB and SQLite only fall back to aliases when FROM has no match.',
    results: ['2 · 3 · 4', '2 · 3 · 4', '2 · 3 · 4', '2 · 3 · 4'],
  },
  {
    title: 'GROUP BY a name that is both',
    parts: ['SELECT x % 2 AS x, count(*) FROM t GROUP BY ', 'x', ''],
    scopes: [
      { label: 'FROM t', cols: 'x, y', state: 'hit' },
      { label: 'SELECT-list aliases', cols: 'x = x % 2', state: 'miss' },
    ],
    rule: 'For GROUP BY, an input column wins over an output alias. So the query groups by the original x: four groups, not two.',
    results: ['0,1 · 0,1 · 1,1 · 1,1', '0,1 · 0,1 · 1,1 · 1,1', '0,1 · 0,1 · 1,1 · 1,1', '0,1 · 0,1 · 1,1 · 1,1'],
  },
  {
    title: 'ORDER BY a bare name',
    parts: ['SELECT -x AS x FROM t ORDER BY ', 'x', ''],
    scopes: [
      { label: 'SELECT-list aliases', cols: 'x = -x', state: 'hit' },
      { label: 'FROM t', cols: 'x, y', state: 'miss' },
    ],
    rule: 'For ORDER BY, a bare name that matches an output column means the output column: sort by -x.',
    results: ['-4 · -3 · -2 · -1', '-4 · -3 · -2 · -1', '-4 · -3 · -2 · -1', '-4 · -3 · -2 · -1'],
  },
  {
    title: 'ORDER BY the same name inside an expression',
    parts: ['SELECT -x AS x FROM t ORDER BY ', 'x', ' + 0'],
    scopes: [
      { label: 'FROM t', cols: 'x, y', state: 'hit' },
      { label: 'SELECT-list aliases', cols: 'x = -x', state: 'miss' },
    ],
    rule: 'PostgreSQL: names inside an ORDER BY expression are always input columns. So x + 0 sorts by the original x, the opposite order. DataFusion resolves it to the alias instead.',
    results: ['-1 · -2 · -3 · -4', '-1 · -2 · -3 · -4', '-1 · -2 · -3 · -4', '-4 · -3 · -2 · -1'],
  },
  {
    title: 'Ambiguous name',
    parts: ['SELECT ', 'id', ' FROM customers c JOIN customers d ON c.id = d.id'],
    scopes: [{ label: 'FROM c, d', cols: 'c.id, c.name, d.id, d.name', state: 'ambiguous' }],
    rule: 'Two tables in the same scope both have id. A binder must refuse rather than pick one.',
    results: [
      'ERROR: column reference "id" is ambiguous',
      "ERROR: Ambiguous reference to column name \"id\" (use: 'c.id' or 'd.id')",
      'ERROR: ambiguous column name: id',
      'ERROR: Ambiguous reference to unqualified field id',
    ],
  },
  {
    title: 'A typo that becomes a correlation',
    parts: ['SELECT name FROM customers WHERE id IN (SELECT ', 'id', ' FROM orders WHERE amount > 20)'],
    scopes: [
      { label: 'Subquery: FROM orders', cols: 'order_id, customer_id, amount', state: 'miss' },
      { label: 'Outer query: FROM customers', cols: 'id, name', state: 'hit' },
    ],
    rule: 'orders has no id, so the lookup moves out a scope and finds customers.id. The subquery now returns the outer row’s own id, and every customer matches.',
    results: [
      'Asha · Bo (every customer)',
      'Asha · Bo (every customer)',
      'Asha · Bo (every customer)',
      'Binds id to outer_ref(customers.id), then: “Physical plan does not support logical expression InSubquery”',
    ],
  },
  {
    title: 'Quoted name, different case',
    parts: ['SELECT ', '"X"', ' FROM t'],
    scopes: [{ label: 'FROM t', cols: 'x, y', state: 'miss' }],
    rule: 't’s columns are stored as lower-case x and y. A quoted "X" must match exactly in PostgreSQL and DataFusion; DuckDB and SQLite compare names case-insensitively.',
    results: [
      'ERROR: column "X" does not exist',
      '1 · 2 · 3 · 4',
      '1 · 2 · 3 · 4',
      "ERROR: No field named \"X\". Did you mean 't.x'?",
    ],
  },
];
