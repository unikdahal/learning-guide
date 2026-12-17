// Pure deterministic simulation models for Module 20 (Capstone engine, all 20 articles).

export function capstoneArchSim({ milestone = 3 } = {}) {
  const names = ['1: Arrow Scan & Filter', '2: SQL Frontend & Optimizer', '3: Joins, Agg & Top-K', '4: Parallelism, Spill & TPC-H'];
  return { milestone, label: names[Math.min(3, Math.max(0, milestone - 1))], crates: milestone + 3, note: `Milestone ${milestone} (${names[Math.min(3, Math.max(0, milestone - 1))]}) integrates ${milestone + 3} modular Rust workspace crates.` };
}

export function crateTraitsSim({ asyncStream = true } = {}) {
  return { asyncStream, note: asyncStream ? 'PhysicalPlan::execute() returns SendableRecordBatchStream for pull-based async backpressure across Tokio tasks.' : 'Synchronous Iterator<Item=RecordBatch> simplifies single-threaded execution but blocks async object-store I/O.' };
}

export function arrowBatchSim({ rows = 8192, cols = 6 } = {}) {
  const kb = Math.round((rows * cols * 8) / 1024);
  return { rows, cols, kb, note: `${rows}-row × ${cols}-column Arrow RecordBatch occupies ~${kb} KB — sized to stay resident in L2/L3 CPU cache.` };
}

export function scanProjSim({ totalCols = 20, projCols = 3 } = {}) {
  const savedPct = Math.round((1 - projCols / Math.max(1, totalCols)) * 100);
  return { projCols, savedPct, note: `Parquet projection pushdown decodes only ${projCols}/${totalCols} columns (-${savedPct}% I/O and decode CPU).` };
}

export function filterProjSim({ rows = 8192, keepPct = 15 } = {}) {
  const outRows = Math.round((rows * keepPct) / 100);
  return { outRows, note: `Arrow filter_record_batch compacts ${rows} → ${outRows} rows (${keepPct}% selectivity) before projecting downstream expressions.` };
}

export function exprEvalSim({ mode = 'vectorized', rows = 8192 } = {}) {
  const dispatches = mode === 'vectorized' ? 1 : rows;
  return { mode, dispatches, note: mode === 'vectorized' ? `Vectorized Arrow kernel evaluates ${rows} rows in 1 dispatch using SIMD lanes.` : `Row-at-a-time interpreter triggers ${rows} virtual trait dispatches per expression node.` };
}

export function sqlFrontendSim({ stage = 'bind' } = {}) {
  const map = {
    'parse': 'sqlparser-rs turns SQL text into an untyped AST.',
    'bind': 'Binder resolves table/column names against CatalogProvider and checks types.',
    'plan': 'SqlToRel translates bound AST into a LogicalPlan tree.',
  };
  return { stage, note: map[stage] || map['bind'] };
}

export function logicalPlanSim({ api = 'dataframe' } = {}) {
  return { api, note: api === 'dataframe' ? 'DataFrame builder constructs the exact same immutable LogicalPlan enum as the SQL frontend.' : 'SQL parser + binder lowers SELECT/JOIN/GROUP BY into the shared LogicalPlan enum.' };
}

export function physPlannerSim({ hasLimit = true, joinSmallMB = 12 } = {}) {
  const joinOp = joinSmallMB <= 32 ? 'HashJoinExec (build right)' : 'GraceHashJoinExec (spillable)';
  const sortOp = hasLimit ? 'TopKExec (bounded heap)' : 'SortExec (external merge)';
  return { joinOp, sortOp, note: `Physical planner lowers LogicalPlan → ${joinOp} + ${sortOp}.` };
}

export function capstoneAggSim({ groups = 500, rows = 100000 } = {}) {
  return { groups, reductionX: Number((rows / Math.max(1, groups)).toFixed(1)), note: `Partial HashAggregateExec collapses ${rows.toLocaleString()} rows → ${groups} group accumulators (${(rows / Math.max(1, groups)).toFixed(1)}× reduction).` };
}

export function capstoneJoinSim({ joinType = 'left' } = {}) {
  const tracksVisited = joinType === 'left' || joinType === 'full' || joinType === 'anti';
  return { joinType, tracksVisited, note: `${joinType.toUpperCase()} HashJoinExec ${tracksVisited ? 'tracks a build-side visited bitmap to emit unmatched rows' : 'streams probe matches directly without a visited bitmap'}.` };
}

export function capstoneSortSim({ rows = 1000000, limit = 100 } = {}) {
  const heapKB = Math.max(1, Math.round((limit * 32) / 1024));
  return { heapKB, note: `Top-K heap keeps only ${limit} rows (~${heapKB} KB) in memory instead of sorting all ${rows.toLocaleString()} rows.` };
}

export function capstoneOpsSim({ op = 'union' } = {}) {
  const map = {
    'limit': 'LocalLimitExec stops polling upstream stream as soon as K rows are emitted.',
    'union': 'UnionExec concatenates child partitions with zero data copy when schemas match.',
    'values': 'ValuesExec emits literal Arrow RecordBatches directly for constant tables.',
  };
  return { op, note: map[op] || map['union'] };
}

export function rboSim({ rules = 3 } = {}) {
  const scanPct = Math.max(10, 100 - rules * 28);
  return { rules, scanPct, note: `Applying ${rules} fixed-point RBO passes (constant folding, predicate pushdown, projection pruning) cuts scan work to ~${scanPct}%.` };
}

export function capstoneCboSim({ joinTables = 4 } = {}) {
  const plansEvaluated = joinTables <= 3 ? 6 : 24;
  return { joinTables, plansEvaluated, note: `Simple DP join-order optimizer scores ${plansEvaluated} candidate trees using table row-count & NDV stats.` };
}

export function parallelExecSim({ threads = 8, partitions = 16 } = {}) {
  const speedup = Number((Math.min(threads, partitions) * 0.85).toFixed(1));
  return { threads, partitions, speedup, note: `RepartitionExec fans ${partitions} partitions across ${threads} Tokio worker threads (~${speedup}× parallel speedup).` };
}

export function capstoneSpillSim({ memBudgetMB = 64, stateMB = 256 } = {}) {
  const spillRuns = Math.max(0, Math.ceil((stateMB - memBudgetMB) / Math.max(1, memBudgetMB)));
  return { spillRuns, note: spillRuns > 0 ? `MemoryPool triggers ${spillRuns} Arrow IPC spill runs to disk so ${stateMB} MB completes safely inside ${memBudgetMB} MB RAM.` : `${stateMB} MB fits completely inside ${memBudgetMB} MB MemoryPool (0 spills).` };
}

export function tpchRunSim({ sf = 1, passed = 22 } = {}) {
  return { sf, passed, note: `TPC-H SF=${sf} (~${sf} GB): ${passed}/22 queries pass exact floating-point & row-order verification against DuckDB reference answers.` };
}

export function capstoneProfileSim({ bottleneck = 'hash-agg' } = {}) {
  const map = {
    'hash-agg': 'Flame graph shows 58% CPU in RowConverter/hash lookup → replace HashMap<Vec<u8>> with flat open-addressing u64 table (3.2× faster).',
    'parquet-decode': 'Flame graph shows 62% CPU in UTF-8 string decode → push dictionary filter into Parquet reader (2.8× faster).',
    'alloc': 'Flame graph shows 40% CPU in malloc/free → reuse Arrow builder buffers across batches (1.7× faster).',
  };
  return { bottleneck, note: map[bottleneck] || map['hash-agg'] };
}

export function ossContribSim({ project = 'datafusion' } = {}) {
  const map = {
    'datafusion': 'Start with good-first-issue scalar functions, optimizer rules, or sqllogictest coverage in apache/datafusion.',
    'iceberg-rust': 'Tackle expression pushdown, catalog REST endpoints, or Parquet delete-file readers in apache/iceberg-rust.',
    'comet': 'Add native Spark expression compatibility or fallback diagnostics in apache/datafusion-comet.',
  };
  return { project, note: map[project] || map['datafusion'] };
}
