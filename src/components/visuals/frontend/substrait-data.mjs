// Recorded output of lab/crates/m04-frontend/python/substrait_roundtrip.py: DataFusion 55 (Python) produced each
// Substrait plan; DataFusion read it back; Apache Arrow Acero (pyarrow 26.0.1) tried to execute it.
// Relation trees decoded with the substrait Python package.
export const substraitCases = [
 {
  "title": "Filter and project",
  "sql": "SELECT id, amount FROM orders WHERE amount > 10",
  "bytes": 183,
  "rels": [
   "projectRel",
   "  filterRel",
   "    readRel orders"
  ],
  "functions": [
   "gt"
  ],
  "roundtrip": "same rows",
  "acero": "same rows"
 },
 {
  "title": "Arithmetic",
  "sql": "SELECT id, amount * 2 + 1 AS x FROM orders",
  "bytes": 207,
  "rels": [
   "projectRel",
   "  readRel orders"
  ],
  "functions": [
   "multiply",
   "add"
  ],
  "roundtrip": "same rows",
  "acero": "same rows"
 },
 {
  "title": "Aggregate",
  "sql": "SELECT customer_id, sum(amount) AS total, count(*) AS n FROM orders GROUP BY customer_id",
  "bytes": 262,
  "rels": [
   "projectRel",
   "  aggregateRel measures=2",
   "    readRel orders"
  ],
  "functions": [
   "count",
   "sum"
  ],
  "roundtrip": "same rows",
  "acero": "ERROR: Unsupported aggregation phase 'AGGREGATION_PHASE_UNSPECIFIED'.  Only INITIAL_TO_RESULT is supported"
 },
 {
  "title": "Join",
  "sql": "SELECT c.name, o.amount FROM customers c JOIN orders o ON o.customer_id = c.id",
  "bytes": 257,
  "rels": [
   "projectRel",
   "  joinRel type=JOIN_TYPE_INNER",
   "    readRel customers",
   "    readRel orders"
  ],
  "functions": [
   "equal"
  ],
  "roundtrip": "same rows",
  "acero": "ERROR: No match or multiple matches for key field reference FieldRef.FieldPath(4) on left side of the join"
 },
 {
  "title": "Sort and limit",
  "sql": "SELECT id, amount FROM orders ORDER BY amount DESC LIMIT 2",
  "bytes": 161,
  "rels": [
   "fetchRel {\"countExpr\":{\"literal\":{\"i64\":\"2\"}}}",
   "  sortRel",
   "    projectRel",
   "      readRel orders"
  ],
  "functions": [],
  "roundtrip": "same rows",
  "acero": "DIFFERENT: []"
 },
 {
  "title": "String function",
  "sql": "SELECT upper(name) AS u FROM customers",
  "bytes": 134,
  "rels": [
   "projectRel",
   "  readRel customers"
  ],
  "functions": [
   "upper"
  ],
  "roundtrip": "same rows",
  "acero": "ERROR: No conversion function exists to convert the Substrait function upper to an Arrow call expression"
 },
 {
  "title": "CASE",
  "sql": "SELECT id, CASE WHEN amount > 20 THEN 'big' ELSE 'small' END AS size FROM orders",
  "bytes": 191,
  "rels": [
   "projectRel",
   "  readRel orders"
  ],
  "functions": [
   "gt"
  ],
  "roundtrip": "same rows",
  "acero": "same rows"
 },
 {
  "title": "IS NULL",
  "sql": "SELECT name FROM customers WHERE region IS NULL",
  "bytes": 155,
  "rels": [
   "projectRel",
   "  filterRel",
   "    readRel customers"
  ],
  "functions": [
   "is_null"
  ],
  "roundtrip": "same rows",
  "acero": "same rows"
 },
 {
  "title": "Window function",
  "sql": "SELECT id, rank() OVER (ORDER BY amount DESC) AS r FROM orders",
  "bytes": 224,
  "rels": [
   "projectRel",
   "  projectRel",
   "    readRel orders"
  ],
  "functions": [
   "rank"
  ],
  "roundtrip": "same rows",
  "acero": "ERROR: conversion to arrow::compute::Expression from Substrait expression goo.gle/debugstr"
 }
];
