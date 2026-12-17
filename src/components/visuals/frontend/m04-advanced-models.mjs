// Pure simulation models for Module 04 (articles 10–14):
// Decorrelation, DataFrame builders, Substrait portability, EXPLAIN bottlenecks, and end-to-end Frontend pipeline.

export const decorrelationSteps = [
  {
    step: '1. Correlated SQL',
    plan: 'Filter(orders.amount > ScalarSubquery(SELECT AVG(o2.amount) FROM orders o2 WHERE o2.region = orders.region))',
    cost: 'O(N × M) nested loop — inner scan runs once per outer row',
    bugNote: 'Naive execution re-scans orders for every row.',
  },
  {
    step: '2. Lift into Dependent Join (Apply)',
    plan: 'Filter(amount > avg_amt) ← Apply(orders, Aggregate(AVG(o2.amount), Filter(o2.region = outer.region, orders o2)))',
    cost: 'Still dependent, but now an algebraic relational operator',
    bugNote: 'Enables systematic Neumann & Kemper unnesting rules.',
  },
  {
    step: '3. Extract Domain D = Distinct(orders.region)',
    plan: 'D = Distinct(region) ← orders; compute Inner(D) = Aggregate(group=[d.region], AVG(o2.amount)) ← LeftJoin(D, orders o2)',
    cost: 'One hash aggregate over orders (O(N))',
    bugNote: 'COUNT(*) BUG TRAP: LeftJoin preserves empty groups so COUNT(o2.id) = 0 instead of dropping the group!',
  },
  {
    step: '4. Replace Apply with HashJoin',
    plan: 'Filter(o.amount > s.avg_amt) ← InnerJoin(orders o, Inner s ON o.region = s.region)',
    cost: 'O(N) linear time — fully decorrelated!',
    bugNote: 'For nullable join keys, use IS NOT DISTINCT FROM so NULL groups match properly.',
  },
];

export const dataframeMappings = {
  sql: {
    label: 'SQL Query',
    code: 'SELECT region, SUM(amount) AS total\nFROM orders\nWHERE amount > 100\nGROUP BY region\nORDER BY total DESC\nLIMIT 5;',
    plan: [
      'Limit(5)',
      '└─ Sort(total DESC)',
      '   └─ Projection(region, sum_amount AS total)',
      '      └─ Aggregate(group=[region], aggr=[SUM(amount)])',
      '         └─ Filter(amount > 100)',
      '            └─ TableScan(orders)',
    ],
    note: 'SQL parses text into an AST, then lowers clauses bottom-up into the LogicalPlan.',
  },
  datafusion: {
    label: 'DataFusion / Polars LazyFrame',
    code: 'ctx.table("orders")\n  .filter(col("amount").gt(lit(100)))\n  .aggregate(vec![col("region")], vec![sum(col("amount")).alias("total")])\n  .sort(vec![col("total").sort(false, true)])\n  .limit(0, Some(5))',
    plan: [
      'Limit(5)',
      '└─ Sort(total DESC)',
      '   └─ Projection(region, sum_amount AS total)',
      '      └─ Aggregate(group=[region], aggr=[SUM(amount)])',
      '         └─ Filter(amount > 100)',
      '            └─ TableScan(orders)',
    ],
    note: 'Each chained DataFrame method appends a LogicalPlan node directly—skipping lexing/parsing while feeding the exact same optimizer.',
  },
  spark: {
    label: 'PySpark DataFrame',
    code: 'spark.table("orders")\n  .where(F.col("amount") > 100)\n  .groupBy("region").agg(F.sum("amount").alias("total"))\n  .orderBy(F.col("total").desc())\n  .limit(5)',
    plan: [
      'GlobalLimit(5) / LocalLimit(5)',
      '└─ Sort(total DESC)',
      '   └─ Aggregate(group=[region], aggr=[SUM(amount) AS total])',
      '      └─ Filter(amount > 100)',
      '         └─ Relation(orders)',
    ],
    note: 'Nothing executes until an action (.collect()/.write()); Catalyst optimizes SQL and DataFrame plans identically.',
  },
};

export const substraitFeatures = [
  { id: 'rel', name: 'Core Relational Ops (Scan, Filter, Join, Agg, Sort)', portable: true, reason: 'First-class protobuf messages in Substrait PlanRel.' },
  { id: 'types', name: 'Standard Types (i32, i64, fp64, string, decimal, struct, list)', portable: true, reason: 'Unified Substrait type system maps cleanly to Arrow/Parquet.' },
  { id: 'func', name: 'Dialect-specific UDFs & overflow/NaN semantics', portable: false, reason: 'Function URIs + overflow/rounding modes (ANSI vs Spark legacy vs DuckDB) leak across engines.' },
  { id: 'hints', name: 'Physical hints & catalog auth / Iceberg snapshot resolution', portable: false, reason: 'Substrait encodes logical intent; physical execution & table catalog resolution stay engine-specific.' },
];

export function analyzeExplainScenario(scenario) {
  const map = {
    bad_est: {
      title: '1000× Cardinality Misestimation → Spill / Nested Loop',
      plan: 'HashJoin (est=500 rows, act=520,000 rows, time=4,180ms)\n  ├─ TableScan(orders) (est=1,000,000, act=1,000,000)\n  └─ Filter(region="US" AND tier="VIP") (est=500, act=520,000)',
      diagnosis: 'Correlated predicates caused independence assumption to underestimate build side by 1,040×, picking the wrong build side and spilling.',
      fix: 'Refresh multi-column statistics / histograms or enable adaptive join switching (AQE).',
    },
    missing_pushdown: {
      title: 'Filter Above Cast Blocks Parquet Row-Group Pruning',
      plan: 'Filter(CAST(ts_str AS DATE) >= 2026-01-01) (act=12,000 rows, time=1,920ms)\n  └─ ParquetExec(orders.parquet: 128/128 row groups scanned, 0 pruned)',
      diagnosis: 'Wrapping the column in CAST() prevented min/max pruning, forcing a full scan of all 128 row groups.',
      fix: 'Store native DATE/TIMESTAMP or rewrite predicate to compare column directly against a cast literal.',
    },
    skew_exchange: {
      title: 'Partition Skew on Hash Exchange',
      plan: 'HashAggregate (max_task=8,400ms, median_task=95ms)\n  └─ Exchange(hash=[customer_id], partitions=64)',
      diagnosis: 'One hot key (e.g., NULL or guest customer_id=0) landed on a single partition—88× slower than median task.',
      fix: 'Filter NULLs before shuffle or use two-stage salted partial aggregation.',
    },
  };
  return map[scenario] || map.bad_est;
}

export function runMiniFrontend(sql) {
  const s = (sql || '').trim();
  const m = s.match(/^SELECT\s+(.+?)\s+FROM\s+(\w+)(?:\s+WHERE\s+(.+?))?;?$/i);
  const catalog = {
    orders: { id: 'INT64', region: 'VARCHAR', amount: 'INT64' },
    customers: { id: 'INT64', name: 'VARCHAR', tier: 'VARCHAR' },
  };
  if (!m) {
    return { ok: false, stage: 'Parser', error: 'Expected: SELECT <cols> FROM <table> [WHERE <col> > <num>]' };
  }
  const [, rawCols, rawTbl, rawWhere] = m;
  const tbl = rawTbl.toLowerCase();
  if (!catalog[tbl]) {
    return { ok: false, stage: 'Binder', error: `Unknown table "${rawTbl}". Try orders or customers.` };
  }
  const schema = catalog[tbl];
  const cols = rawCols.trim() === '*' ? Object.keys(schema) : rawCols.split(',').map((c) => c.trim());
  const boundCols = [];
  for (const c of cols) {
    if (!schema[c]) return { ok: false, stage: 'Binder', error: `Unknown column "${c}" in ${tbl}.` };
    boundCols.push(`${tbl}.${c}:${schema[c]}`);
  }
  const plan = [`TableScan(${tbl})`];
  if (rawWhere) {
    const wm = rawWhere.trim().match(/^(\w+)\s*(>|<|=|>=|<=)\s*(\d+)$/);
    if (!wm) return { ok: false, stage: 'TypeChecker', error: `Unsupported WHERE "${rawWhere}". Try amount > 100.` };
    const [, wcol, wop, wval] = wm;
    if (!schema[wcol]) return { ok: false, stage: 'Binder', error: `Unknown WHERE column "${wcol}" in ${tbl}.` };
    if (schema[wcol] !== 'INT64') {
      return { ok: false, stage: 'TypeChecker', error: `Type mismatch: cannot compare ${schema[wcol]} (${wcol}) with INT64 (${wval}).` };
    }
    plan.unshift(`Filter(${tbl}.${wcol} ${wop} ${wval})`);
  }
  plan.unshift(`Projection(${boundCols.join(', ')})`);
  return { ok: true, stage: 'LogicalPlan', plan, outputSchema: boundCols };
}
