// Recorded parser output for "Lexing and parsing SQL". Nothing here is computed.
// - tokens: sqlparser 0.62 Tokenizer, Generic dialect (lab example `precedence`)
// - postgres: PostgreSQL 16's own grammar, read through pglast 8.9 (libpg_query)
// - sqlparserPg / sqlparserGeneric: sqlparser 0.62 (lab example `precedence`)
// - values: PostgreSQL 16.15 via psql; DataFusion 55.2 with each dialect selected (x = 2 where x appears)
// `power` and `xor` are both written `^` in SQL; the label names the operator each parser chose.

export const parsers = [
  { key: 'postgres', name: 'PostgreSQL 16, its own parser' },
  { key: 'sqlparserPg', name: 'sqlparser 0.62, PostgreSQL dialect' },
  { key: 'sqlparserGeneric', name: 'sqlparser 0.62, Generic dialect (DataFusion default)' },
];

export const parseCases = [
  {
    expr: '2 + 3 * 4',
    tokens: ['number:2', 'op:+', 'number:3', 'op:*', 'number:4'],
    trees: { postgres: '(+ 2 (* 3 4))', sqlparserPg: '(+ 2 (* 3 4))', sqlparserGeneric: '(+ 2 (* 3 4))' },
    values: { postgres: '14', sqlparserPg: '14', sqlparserGeneric: '14' },
    verdict: 'All three agree: * binds tighter than +.',
  },
  {
    expr: 'a OR b AND c',
    tokens: ['ident:a', 'keyword:OR', 'ident:b', 'keyword:AND', 'ident:c'],
    trees: { postgres: '(OR a (AND b c))', sqlparserPg: '(OR a (AND b c))', sqlparserGeneric: '(OR a (AND b c))' },
    verdict: 'All three agree: AND binds tighter than OR.',
  },
  {
    expr: 'NOT a = b',
    tokens: ['keyword:NOT', 'ident:a', 'op:=', 'ident:b'],
    trees: { postgres: '(NOT (= a b))', sqlparserPg: '(NOT (= a b))', sqlparserGeneric: '(NOT (= a b))' },
    verdict: 'All three agree: NOT applies to the whole comparison, not to a.',
  },
  {
    expr: '- x ^ 2',
    tokens: ['op:-', 'ident:x', 'op:^', 'number:2'],
    trees: { postgres: '(power (- x) 2)', sqlparserPg: '(- (power x 2))', sqlparserGeneric: '(xor (- x) 2)' },
    values: { postgres: '4', sqlparserPg: '-4.0', sqlparserGeneric: '-4' },
    verdict:
      'Three different trees. PostgreSQL negates first, then squares. sqlparser’s PostgreSQL dialect squares first. The Generic dialect reads ^ as bitwise XOR.',
  },
  {
    expr: '2 ^ 3 ^ 2',
    tokens: ['number:2', 'op:^', 'number:3', 'op:^', 'number:2'],
    trees: { postgres: '(power (power 2 3) 2)', sqlparserPg: '(power (power 2 3) 2)', sqlparserGeneric: '(xor (xor 2 3) 2)' },
    values: { postgres: '64', sqlparserPg: '64.0', sqlparserGeneric: '3' },
    verdict: 'Same shape, different operator: PostgreSQL’s ^ is left-associative power (64, not 512); the Generic dialect’s ^ is XOR (3).',
  },
  {
    expr: 'a = b LIKE c',
    tokens: ['ident:a', 'op:=', 'ident:b', 'keyword:LIKE', 'ident:c'],
    trees: { postgres: '(= a (LIKE b c))', sqlparserPg: '(= a (LIKE b c))', sqlparserGeneric: '(LIKE (= a b) c)' },
    verdict: 'PostgreSQL ranks LIKE above =, and sqlparser’s PostgreSQL dialect matches it. The Generic dialect ranks LIKE below =.',
  },
  {
    expr: 'x::int + 1',
    tokens: ['ident:x', 'op:::', 'keyword:int', 'op:+', 'number:1'],
    trees: { postgres: '(+ (CAST x int4) 1)', sqlparserPg: '(+ (CAST x INT) 1)', sqlparserGeneric: '(+ (CAST x INT) 1)' },
    verdict: 'Same shape. PostgreSQL’s grammar already rewrites the type name int to its internal name int4.',
  },
];
