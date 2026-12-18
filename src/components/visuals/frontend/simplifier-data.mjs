// Recorded rewrites for "Expression trees and canonical form".
// DataFusion 55.2: ExprSimplifier on one expression (lab example `canonical`).
// PostgreSQL 16.15: the Output line of EXPLAIN VERBOSE, after its constant-folding pass.
// Columns: a, b bigint NULL-able; n bigint NOT NULL; f float NULL-able; flag boolean NULL-able.

export const simplifierCases = [
  {
    expr: '1 + 2 * 3',
    datafusion: 'Int64(7)',
    postgres: '7',
    why: 'Constant folding: anything computable without reading a row is computed once, at planning time.',
  },
  {
    expr: 'a * 1',
    datafusion: 'a',
    postgres: '(a * 1)',
    why: 'Multiplying by one is safe for every value, NULL included. DataFusion applies the identity. PostgreSQL never does arithmetic identities, because an operator is just a function a user could redefine.',
  },
  {
    expr: 'a + 0',
    datafusion: 'a + Int64(0)',
    postgres: '(a + 0)',
    why: 'Equally safe, but DataFusion 55.2 simply has no rule for it. Simplifiers are a list of rules someone wrote, not a theorem prover.',
  },
  {
    expr: 'a * 0',
    datafusion: 'a * Int64(0)',
    postgres: '(a * 0)',
    why: 'Not zero when a is NULL: NULL * 0 is NULL. Rewriting it to 0 would change results.',
  },
  {
    expr: 'n * 0',
    datafusion: 'Int64(0)',
    postgres: '(n * 0)',
    why: 'n is declared NOT NULL and is an integer, so the result really is always 0. DataFusion checks both facts before rewriting.',
  },
  {
    expr: 'f * 0',
    datafusion: 'f * Int64(0)',
    postgres: "(f * '0'::double precision)",
    why: 'Floats have NaN and infinity: NaN * 0 is NaN. DataFusion’s rule excludes floating-point types even when non-null.',
  },
  {
    expr: 'a = a',
    datafusion: 'a IS NOT NULL OR Boolean(NULL)',
    postgres: '(a = a)',
    why: 'True for every non-NULL a, NULL when a is NULL. DataFusion writes exactly that; the result is not simply true.',
  },
  {
    expr: 'n = n',
    datafusion: 'Boolean(true)',
    postgres: '(n = n)',
    why: 'With NULL ruled out by the schema, it is always true.',
  },
  {
    expr: 'flag AND false',
    datafusion: 'Boolean(false)',
    postgres: 'false',
    why: 'Three-valued logic still makes this false: NULL AND false is false. Both engines fold boolean constants.',
  },
  {
    expr: 'NOT NOT flag',
    datafusion: 'flag',
    postgres: 'flag',
    why: 'Double negation is safe in three-valued logic: NOT NOT NULL is NULL.',
  },
  {
    expr: 'NOT (a > 1)',
    datafusion: 'a <= Int64(1)',
    postgres: '(a <= 1)',
    why: 'Pushing NOT into a comparison. PostgreSQL can do it because > declares <= as its negator in the catalog.',
  },
  {
    expr: 'a IN (3, 1, 3)',
    datafusion: 'a = Int64(3) OR a = Int64(1) OR a = Int64(3)',
    postgres: "(a = ANY ('{3,1,3}'::bigint[]))",
    why: 'Two different canonical forms for the same predicate. Neither removes the duplicate 3 here; DataFusion’s full optimizer does when it appears in a filter.',
  },
  {
    expr: 'a BETWEEN 1 AND 5',
    datafusion: 'a >= Int64(1) AND a <= Int64(5)',
    postgres: '((a >= 1) AND (a <= 5))',
    why: 'Syntactic sugar is removed so that later rules only need to understand comparisons.',
  },
  {
    expr: 'a > 5 AND a > 3',
    datafusion: 'a > Int64(5) AND a > Int64(3)',
    postgres: '((a > 5) AND (a > 3))',
    why: 'Not simplified as an expression. In a WHERE clause, DataFusion’s full optimizer reduces it to a > 5; PostgreSQL leaves it.',
  },
  {
    expr: '1 = a',
    datafusion: 'a = Int64(1)',
    postgres: '(1 = a)',
    why: 'DataFusion moves the literal to the right so later rules see one shape. PostgreSQL keeps the order written.',
  },
  {
    expr: 'a + b = b + a',
    datafusion: 'a + b = b + a',
    postgres: '((a + b) = (b + a))',
    why: 'Always true for non-NULL inputs, but neither engine proves it. Recognizing it needs commutativity, and neither simplifier reorders operands.',
  },
];
