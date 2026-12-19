// Pure simulation models for Module 06 (2 remaining expression-evaluation articles).

export function jitBreakeven({ rows = 1_000_000, compileMs = 35, interpNsPerRow = 12, jitNsPerRow = 2 } = {}) {
  const interpMs = Number(((rows * interpNsPerRow) / 1e6).toFixed(2));
  const jitMs = Number((compileMs + (rows * jitNsPerRow) / 1e6).toFixed(2));
  const breakevenRows = Math.ceil((compileMs * 1e6) / Math.max(1, interpNsPerRow - jitNsPerRow));
  return { interpMs, jitMs, breakevenRows, winner: jitMs < interpMs ? 'JIT Compiled' : 'Vectorized Interpreter' };
}

export function udfBoundaryCost({ rows = 1_000_000, mode = 'python_row' } = {}) {
  const map = {
    python_row: { calls: rows, ms: Math.round(rows * 0.0018), note: 'Per-row Python UDF crosses FFI + GIL + object boxing 1,000,000 times.' },
    arrow_vec: { calls: Math.ceil(rows / 8192), ms: Math.round(rows * 0.00008), note: 'Vectorized Arrow/Pandas UDF crosses boundary once per 8,192-row batch via C Data Interface.' },
    native_rust: { calls: Math.ceil(rows / 8192), ms: Math.round(rows * 0.000012), note: 'Native Rust/C++ scalar UDF runs in-process SIMD with zero serialization or GIL.' },
  };
  return map[mode] || map.python_row;
}
