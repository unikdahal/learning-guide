// Pure simulation models for Module 06 (8 remaining expression-evaluation articles).

export function vectorizedKernelTrace(a = [10, 20, 30, 40], b = [2, 3, 4, 5], c = [5, 1, 2, 0]) {
  const mul = a.map((v, i) => v * b[i]);
  const out = mul.map((v, i) => v + c[i]);
  return { a, b, c, mul, out, kernelCalls: 2, scalarCalls: a.length * 5 };
}

export function conditionalCaseEval({ rows = [0, 5, 0, 10], safeBranching = true } = {}) {
  // CASE WHEN x != 0 THEN 100 / x ELSE 0 END
  if (!safeBranching) {
    return {
      ok: false,
      error: 'DIVIDE BY ZERO on row 0! Eagerly evaluating both branches before selecting crashed on x=0.',
      results: [],
    };
  }
  const results = rows.map((x) => (x !== 0 ? Math.trunc(100 / x) : 0));
  const evaluatedDivs = rows.filter((x) => x !== 0).length;
  return {
    ok: true,
    results,
    evaluatedDivs,
    skippedDivs: rows.length - evaluatedDivs,
    note: `Masked/selection-vector evaluation ran 100/x only on ${evaluatedDivs} active rows and skipped ${rows.length - evaluatedDivs} zero rows safely.`,
  };
}

export function cseSavings({ rows = 100_000, repeatedOps = 4 } = {}) {
  // e.g. (price*qty) used 4 times in SELECT/WHERE
  const withoutCse = rows * repeatedOps;
  const withCse = rows;
  return {
    withoutCse,
    withCse,
    savedOps: withoutCse - withCse,
    reductionPct: Number((((withoutCse - withCse) / withoutCse) * 100).toFixed(1)),
  };
}

export function castKernelSim({ input = '42', target = 'INT32', mode = 'safe' } = {}) {
  const trimmed = String(input).trim();
  const num = Number(trimmed);
  const isInt = /^-?\d+$/.test(trimmed);
  if (target === 'INT32') {
    if (!isInt) {
      return mode === 'safe'
        ? { ok: true, out: 'NULL (TRY_CAST)', note: 'Invalid numeric string becomes NULL instead of aborting the query.' }
        : { ok: false, out: 'RUNTIME ERROR', note: `Strict CAST("${input}" AS INT32) aborts query on invalid syntax.` };
    }
    if (num > 2147483647 || num < -2147483648) {
      return mode === 'safe'
        ? { ok: true, out: 'NULL (overflow caught)', note: 'Value exceeds INT32 range [-2^31, 2^31-1]; TRY_CAST returns NULL.' }
        : { ok: false, out: 'OVERFLOW ERROR', note: `${num} overflows 32-bit signed integer!` };
    }
    return { ok: true, out: String(num), note: 'Exact fit in INT32.' };
  }
  return { ok: true, out: String(input), note: 'String cast always succeeds.' };
}

export function stringAccelPath(pattern = 'foo%') {
  if (!pattern.includes('%') && !pattern.includes('_')) {
    return { fastPath: 'Exact Equality (memcmp / prefix-4B check)', speedup: '15–30× vs NFA regex', note: 'No wildcards → compile LIKE into exact byte comparison.' };
  }
  if (/^[^%_]+%$/.test(pattern)) {
    return { fastPath: 'Prefix Match (starts_with / German-string 4B prefix)', speedup: '10–20× vs regex', note: 'Leading literal prefix avoids full string scan and regex engine.' };
  }
  if (/^%[^%_]+%$/.test(pattern)) {
    return { fastPath: 'SIMD Substring Search (memmem / AVX2 two-byte filter)', speedup: '6–12× vs regex', note: 'Vectorized substring scan skips regex automaton completely.' };
  }
  return { fastPath: 'Compiled DFA / NFA Regex Engine (RE2 / regex-automata)', speedup: '1× baseline', note: 'Complex multi-wildcard pattern falls back to compiled automaton.' };
}

export function timestampArithmetic({ epochSecs = 1767225600, addDays = 30, tzOffsetHours = 5.5 } = {}) {
  // 1767225600 = 2026-01-01T00:00:00Z
  const added = epochSecs + addDays * 86400;
  const utcIso = new Date(added * 1000).toISOString();
  const localMs = (added + tzOffsetHours * 3600) * 1000;
  const localIso = new Date(localMs).toISOString().replace('Z', tzOffsetHours >= 0 ? `+${tzOffsetHours}h` : `${tzOffsetHours}h`);
  return { epochSecs, added, utcIso, localIso };
}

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
