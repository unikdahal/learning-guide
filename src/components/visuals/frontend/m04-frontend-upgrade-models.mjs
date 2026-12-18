// Pure simulation models for Module 04 (Query Frontend) rich SVG visual labs.

export function planTreeSchemaModel({
  joinType = 'left',
} = {}) {
  const rightNullable = joinType === 'left' || joinType === 'full';
  const leftNullable = joinType === 'right' || joinType === 'full';
  const nodes = [
    { id: 'scan_l', label: 'TableScan(orders)', schema: `id:i64(NN), cid:i64(NN), amt:f64(NN)` },
    { id: 'scan_r', label: 'TableScan(customers)', schema: `id:i64(NN), tier:utf8(NN)` },
    {
      id: 'join',
      label: `${joinType.toUpperCase()} Join(cid=id)`,
      schema: `orders.*(${leftNullable ? 'NULLABLE' : 'NN'}), tier:utf8(${rightNullable ? 'NULLABLE' : 'NN'})`,
    },
    { id: 'agg', label: 'Aggregate(tier, SUM(amt))', schema: `tier:utf8(${rightNullable ? 'NULLABLE' : 'NN'}), sum_amt:f64(NULLABLE)` },
  ];
  return {
    joinType,
    leftNullable,
    rightNullable,
    nodes,
    note: rightNullable
      ? `${joinType.toUpperCase()} join flips right-side non-null columns to NULLABLE—pushing a right-side filter below this join would silently change query semantics!`
      : `INNER join preserves non-nullability on both inputs, allowing predicates to push down freely to either scan.`,
  };
}

export function decorrelationSvgModel({
  step = 0,
} = {}) {
  const steps = [
    {
      step: 0,
      title: 'Step 0: Correlated Dependent Join (Apply)',
      boxes: ['Outer: departments d', 'Apply (O(N*M) nested loop!)', 'Inner: SELECT COUNT(*) FROM emp WHERE dept=d.id'],
      complexity: 'O(|D| * |E|) — re-scans employees once per department row!',
      countBugSafe: true,
    },
    {
      step: 1,
      title: 'Step 1: Push Apply Past Aggregate (Domain D)',
      boxes: ['Magic Set: DISTINCT(d.id)', 'Left Join emp ON d.id = e.dept', 'GroupBy(d.id) -> COUNT(e.id) (0 for empty!)'],
      complexity: 'O(|D| + |E|) — single hash join + single hash aggregate!',
      countBugSafe: true,
    },
    {
      step: 2,
      title: 'Step 2: Naive Kim (1982) Inner Join — COUNT BUG!',
      boxes: ['departments d', 'INNER JOIN (GROUP BY dept) e', 'Empty dept DROPPED instead of returning count=0!'],
      complexity: 'O(|D| + |E|) — WRONG RESULT on empty departments!',
      countBugSafe: false,
    },
  ];
  return steps[step] ?? steps[0];
}

export function dataframeIrModel({
  mode = 'lazy-df',
  totalCols = 30,
  usedCols = 3,
} = {}) {
  const isLazy = mode !== 'eager-pandas';
  const readCols = isLazy ? usedCols : totalCols;
  const savedPct = Math.round((1 - readCols / Math.max(1, totalCols)) * 100);
  return {
    mode,
    isLazy,
    readCols,
    totalCols,
    savedPct,
    ir: isLazy
      ? 'Projection([region, sum_amt]) -> Aggregate(region) -> Filter(amt > 100) -> ParquetScan(proj=[region, amt])'
      : 'Eager Step 1: Read ALL 30 cols -> Step 2: Copy full DF on filter -> Step 3: Copy on groupby',
    note: isLazy
      ? `${mode} compiles into the exact same LogicalPlan IR, pushing projection pruning down to read only ${readCols}/${totalCols} columns (-${savedPct}% I/O).`
      : `Eager execution materializes all ${totalCols}/${totalCols} columns immediately (0% projection pruning).`,
  };
}

export function substraitBridgeModel({
  producer = 'spark-gluten',
  consumer = 'velox',
} = {}) {
  const leaks = {
    'spark-gluten:velox': {
      compatPct: 92,
      leak: 'Spark ANSI cast overflow & NaN sort order require custom Substrait extension URIs (fallback to JVM on Scala UDFs).',
    },
    'ibis:datafusion': {
      compatPct: 96,
      leak: 'DataFusion supports core Substrait Rel nodes cleanly; engine-specific window frames & regex dialects need extension functions.',
    },
    'duckdb:datafusion': {
      compatPct: 88,
      leak: 'DuckDB hugeint (i128) and default NULLS LAST vs DataFusion Decimal128/null-order conventions must be pinned explicitly.',
    },
  };
  const key = `${producer}:${consumer}`;
  const info = leaks[key] ?? {
    compatPct: 90,
    leak: 'Function URI namespaces, decimal precision/scale rules, and timezone semantics must agree between producer and consumer.',
  };
  return { producer, consumer, ...info };
}

export function explainTreeModel({
  scenario = 'flipped-join',
} = {}) {
  const cases = {
    'healthy': {
      title: 'Healthy Plan: Pruned Scan + Small Build HashJoin',
      ops: [
        { name: 'ParquetScan(orders)', est: 500000, act: 480000, ms: 120, bad: false },
        { name: 'HashJoin(build=cust 50K)', est: 480000, act: 475000, ms: 95, bad: false },
        { name: 'HashAggregate(region)', est: 10, act: 10, ms: 28, bad: false },
      ],
      diagnosis: 'Estimates match actuals within 5%, zero spill, small table on build side.',
    },
    'flipped-join': {
      title: 'Bug: Stale Stats Flipped HashJoin Build Side!',
      ops: [
        { name: 'ParquetScan(orders)', est: 10000, act: 48000000, ms: 940, bad: true },
        { name: 'HashJoin(build=orders 48M!)', est: 10000, act: 47500000, ms: 6820, bad: true },
        { name: 'HashAggregate(region)', est: 10, act: 10, ms: 310, bad: false },
      ],
      diagnosis: '4,800x cardinality underestimate on orders caused HashJoin to build on 48M rows instead of 50K rows -> massive disk spill!',
    },
    'late-filter': {
      title: 'Bug: Filter Not Pushed Below Join',
      ops: [
        { name: 'ParquetScan(orders)', est: 50000000, act: 50000000, ms: 1400, bad: false },
        { name: 'HashJoin(unfiltered 50M)', est: 50000000, act: 50000000, ms: 4900, bad: true },
        { name: 'Filter(status = VIP)', est: 500000, act: 420000, ms: 180, bad: true },
      ],
      diagnosis: 'Filter drops 99.2% of rows AFTER an expensive 50M-row join — push Filter below Join/Scan!',
    },
  };
  return cases[scenario] ?? cases['flipped-join'];
}
