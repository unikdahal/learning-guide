// Recorded results for "Type checking, coercion and function resolution".
// PostgreSQL 16.15 (psql, pg_typeof), DuckDB 2.0.1 and SQLite 3.53.1 (Python, typeof),
// DataFusion 55.2 (lab example `coercion`, arrow_typeof). Errors are shortened to their first line.
// `codes` holds the text values '9', '10', '100'.

export const coercionEngines = ['PostgreSQL', 'DuckDB', 'SQLite', 'DataFusion'];

export const coercionCases = [
  {
    expr: '1 + 1.5',
    results: ['2.5 (numeric)', '2.5 (DECIMAL(12,1))', '2.5 (real)', '2.5 (Float64)'],
    note: 'Everyone agrees on the value, not the type: an exact decimal in PostgreSQL and DuckDB, a binary float in SQLite and DataFusion (whose parser reads 1.5 as Float64 unless parse_float_as_decimal is on).',
  },
  {
    expr: '7 / 2',
    results: ['3 (integer)', '3.5 (DOUBLE)', '3 (integer)', '3 (Int64)'],
    note: 'Integer division truncates in three engines. DuckDB’s / always returns a DOUBLE; it has // for integer division.',
  },
  {
    expr: "'1' + 1",
    results: ['2 (integer)', 'ERROR: Could not choose a best candidate function for "+(STRING_LITERAL, INTEGER_LITERAL)"', '2 (integer)', 'ERROR: Cannot coerce arithmetic expression Utf8 + Int64 to valid types'],
    note: 'PostgreSQL treats a quoted literal as type unknown and lets the other side decide. DuckDB and DataFusion refuse to guess.',
  },
  {
    expr: "'abc' + 1",
    results: ['ERROR: invalid input syntax for type integer: "abc"', 'ERROR: Could not choose a best candidate function for "+(STRING_LITERAL, INTEGER_LITERAL)"', '1 (integer)', 'ERROR: Cannot coerce arithmetic expression Utf8 + Int64 to valid types'],
    note: 'SQLite converts the longest numeric prefix of the text, here none, so "abc" counts as 0. Nothing tells you.',
  },
  {
    expr: '2147483647 + 1',
    results: ['ERROR: integer out of range', 'ERROR: Overflow in addition of INT32 (2147483647 + 1)!', '2147483648 (integer)', '2147483648 (Int64)'],
    note: 'PostgreSQL and DuckDB type the literal as 32-bit and refuse to overflow. SQLite integers are 64-bit, and DataFusion types integer literals as Int64.',
  },
  {
    expr: "CAST('a' AS INT)",
    results: ['ERROR: invalid input syntax for type integer: "a"', "ERROR: Could not convert string 'a' to INT32", '0 (integer)', "ERROR: Cannot cast string 'a' to value of Int32 type"],
    note: 'An explicit cast of bad text: an error everywhere except SQLite. DataFusion’s error is raised by the optimizer, which folds the constant cast at planning time.',
  },
  {
    expr: '0.1 + 0.2 = 0.3',
    results: ['t (boolean)', 'True (BOOLEAN)', '0 (integer)', 'false (Boolean)'],
    note: 'The literal’s type decides the answer: exact decimals make it true, binary floats make it false.',
  },
  {
    expr: "'10' < '9'",
    results: ['t (boolean)', 'True (BOOLEAN)', '1 (integer)', 'true (Boolean)'],
    note: 'Two strings compare as strings everywhere, character by character: "1" sorts before "9".',
  },
  {
    expr: 'substr(1234, 3)',
    results: ['ERROR: function substr(integer, integer) does not exist', "ERROR: No function matches the given name and argument types 'substr(INTEGER_LITERAL, INTEGER_LITERAL)'", "34 (text)", "ERROR: Function 'substr' requires String, but received Int64"],
    note: 'No engine but SQLite will turn a number into text implicitly. DuckDB stopped doing so in version 0.10.',
  },
  {
    expr: 'round(4, 4)',
    results: ['4.0000 (numeric)', '4 (INTEGER)', '4.0 (real)', '4 (Int64)'],
    note: 'Function resolution picks a different overload in each: PostgreSQL has only round(numeric, integer) for two arguments, so it converts 4 to numeric.',
  },
  {
    expr: 'code > 9  (code is text)',
    results: ['ERROR: operator does not exist: text > integer', 'ERROR: Cannot compare values of type VARCHAR and type INTEGER_LITERAL - an explicit cast is required', 'no rows', "'10', '100' (casts code to Int64; fails on a row like 'n/a')"],
    note: 'The dangerous one. SQLite compares as text and silently returns nothing, although 10 and 100 are greater than 9.',
  },
];
