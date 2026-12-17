// Pure SQL type coercion and hazard detector model.
export function coerceTypes(left, op, right) {
  const pair = [left, right].sort().join('+');

  if (left === 'NULL' || right === 'NULL') {
    const other = left === 'NULL' ? right : left;
    return {
      resultType: other === 'NULL' ? 'NULL' : other,
      castExpr: other === 'NULL' ? `NULL ${op} NULL` : `CAST(NULL AS ${other}) ${op} ${other}`,
      hazard: null,
      note: 'Untyped NULL adopts the peer operand type so the operator signature resolves cleanly.',
    };
  }

  if (left === right) {
    const hazard =
      op === '/' && (left === 'INT32' || left === 'INT64')
        ? 'Integer division truncates toward zero in many engines (e.g. 5 / 2 = 2, not 2.5); cast to DECIMAL or FLOAT64 if fractional precision is needed.'
        : null;
    return {
      resultType: op === '=' ? 'BOOLEAN' : left,
      castExpr: `${left} ${op} ${right} (no cast)`,
      hazard,
      note: 'Exact type match requires no implicit coercion.',
    };
  }

  if (pair === 'INT32+INT64') {
    return {
      resultType: op === '=' ? 'BOOLEAN' : 'INT64',
      castExpr: `CAST(INT32 AS INT64) ${op} INT64`,
      hazard: null,
      note: 'Lossless widening promotion from 32-bit to 64-bit signed integer.',
    };
  }

  if (pair === 'FLOAT64+INT64') {
    return {
      resultType: op === '=' ? 'BOOLEAN' : 'FLOAT64',
      castExpr: `CAST(INT64 AS FLOAT64) ${op} FLOAT64`,
      hazard: 'PRECISION LOSS: IEEE-754 FLOAT64 has only 53 bits of significand; INT64 IDs above 2^53 (9,007,199,254,740,992) silently round and collide!',
      note: 'Promoting INT64 to FLOAT64 is lossy; equality on large 64-bit keys can falsely match.',
    };
  }

  if (pair === 'DECIMAL(10,2)+INT64') {
    return {
      resultType: op === '=' ? 'BOOLEAN' : 'DECIMAL(20,2)',
      castExpr: `CAST(INT64 AS DECIMAL(20,2)) ${op} DECIMAL(10,2)`,
      hazard: null,
      note: 'Exact decimal widening preserves fractional scale without binary floating-point rounding.',
    };
  }

  if (pair.includes('VARCHAR')) {
    return {
      resultType: op === '=' ? 'BOOLEAN' : 'ERROR (strict) / VARCHAR or NUMERIC (loose)',
      castExpr: `Implicit string↔numeric coercion rejected in strict SQL`,
      hazard: 'LOOSE COERCION BUG: Implicitly casting VARCHAR to number can fail at runtime on non-numeric rows ("abc"), while casting number to VARCHAR turns 10 > 2 into "10" > "2" (FALSE lexicographically)!',
      note: 'Modern engines (PostgreSQL, DataFusion) prefer explicit CAST() over implicit string-to-number coercion.',
    };
  }

  return {
    resultType: op === '=' ? 'BOOLEAN' : 'FLOAT64',
    castExpr: `CAST(${left} AS FLOAT64) ${op} CAST(${right} AS FLOAT64)`,
    hazard: 'Promoting DECIMAL to FLOAT64 drops exact base-10 rounding guarantees.',
    note: 'Fallback floating-point promotion.',
  };
}
