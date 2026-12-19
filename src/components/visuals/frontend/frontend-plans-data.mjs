// Recorded plans for "DataFrame APIs as plan builders": the same query written in SQL and with each
// engine's DataFrame API. DataFusion 55.2 (lab example `dataframes`), Spark 4.3.0 (PySpark, local mode),
// Polars 2.2.0 (LazyFrame and SQLContext). Generated from the programs' output.
export const frontendEngines = [
 {
  "engine": "DataFusion 55.2",
  "first": "bound plan",
  "sqlFirst": [
   "Sort: total DESC NULLS FIRST",
   "  Projection: orders.customer_id, sum(orders.amount) AS total, count(Int64(1)) AS count(*) AS n",
   "    Aggregate: groupBy=[[orders.customer_id]], aggr=[[sum(orders.amount), count(Int64(1))]]",
   "      Filter: orders.amount > Int64(10)",
   "        TableScan: orders"
  ],
  "apiFirst": [
   "Sort: total DESC NULLS FIRST",
   "  Aggregate: groupBy=[[orders.customer_id]], aggr=[[sum(orders.amount) AS total, count(Int32(1)) AS n]]",
   "    Filter: orders.amount > Int32(10)",
   "      TableScan: orders"
  ],
  "sqlOpt": [
   "Sort: total DESC NULLS FIRST",
   "  Projection: orders.customer_id, sum(orders.amount) AS total, count(Int64(1)) AS count(*) AS n",
   "    Aggregate: groupBy=[[orders.customer_id]], aggr=[[sum(CAST(orders.amount AS Int64)), count(Int64(1))]]",
   "      Filter: orders.amount > Int32(10)",
   "        TableScan: orders projection=[customer_id, amount]"
  ],
  "apiOpt": [
   "Sort: total DESC NULLS FIRST",
   "  Aggregate: groupBy=[[orders.customer_id]], aggr=[[sum(CAST(orders.amount AS Int64)) AS total, count(Int32(1)) AS n]]",
   "    Filter: orders.amount > Int32(10)",
   "      TableScan: orders projection=[customer_id, amount]"
  ],
  "verdict": "Same operators and filters. The DataFrame puts aliases inside the Aggregate instead of adding a Projection, and its literals are Int32 because a Rust 10 is an i32; SQL types them Int64. A misspelled column fails at the select() call."
 },
 {
  "engine": "Spark 4.3",
  "first": "parsed plan",
  "sqlFirst": [
   "'Sort ['total DESC NULLS LAST], true",
   "+- 'Aggregate ['customer_id], ['customer_id, 'sum('amount) AS total#3, 'count(1) AS n#4]",
   "   +- 'Filter ('amount > 10)",
   "      +- 'UnresolvedRelation [orders], [], false"
  ],
  "apiFirst": [
   "'Sort ['total DESC NULLS LAST], true",
   "+- Aggregate [customer_id#1], [customer_id#1, sum(amount#2) AS total#7L, count(1) AS n#8L]",
   "   +- Filter (amount#2 > 10)",
   "      +- LogicalRDD [id#0, customer_id#1, amount#2], false"
  ],
  "sqlOpt": [
   "Sort [total#3L DESC NULLS LAST], true",
   "+- Aggregate [customer_id#1], [customer_id#1, sum(amount#2) AS total#3L, count(1) AS n#4L]",
   "   +- Project [customer_id#1, amount#2]",
   "      +- Filter (isnotnull(amount#2) AND (amount#2 > 10))",
   "         +- LogicalRDD [id#0, customer_id#1, amount#2], false"
  ],
  "apiOpt": [
   "Sort [total#7L DESC NULLS LAST], true",
   "+- Aggregate [customer_id#1], [customer_id#1, sum(amount#2) AS total#7L, count(1) AS n#8L]",
   "   +- Project [customer_id#1, amount#2]",
   "      +- Filter (isnotnull(amount#2) AND (amount#2 > 10))",
   "         +- LogicalRDD [id#0, customer_id#1, amount#2], false"
  ],
  "verdict": "Identical after optimization, apart from expression ids (#3 vs #7). The SQL plan starts unresolved (the ' marks); the DataFrame plan is already resolved, because Spark analyzes every DataFrame call immediately. A misspelled column fails at the select() call."
 },
 {
  "engine": "Polars 2.2",
  "first": "unoptimized plan",
  "sqlFirst": [
   "SELECT [col(\"customer_id\"), col(\"total\"), col(\"n\")]",
   "  SORT BY [descending: [true]] [col(\"total\")]",
   "    SELECT [col(\"customer_id\"), col(\"total\"), col(\"n\")]",
   "      AGGREGATE[maintain_order: false]",
   "        [col(\"amount\").sum(null_on_empty=true).alias(\"total\"), len().cast(Int64).alias(\"n\")] BY [col(\"customer_id\")]",
   "        FROM",
   "        FILTER col(\"amount\") > 10",
   "        FROM",
   "          DF [\"id\", \"customer_id\", \"amount\"]; PROJECT */3 COLUMNS"
  ],
  "apiFirst": [
   "SORT BY [descending: [true]] [col(\"total\")]",
   "  AGGREGATE[maintain_order: false]",
   "    [col(\"amount\").sum().alias(\"total\"), len().alias(\"n\")] BY [col(\"customer_id\")]",
   "    FROM",
   "    FILTER col(\"amount\") > 10",
   "    FROM",
   "      DF [\"id\", \"customer_id\", \"amount\"]; PROJECT */3 COLUMNS"
  ],
  "sqlOpt": [
   "SORT BY [descending: [true]] [col(\"total\")]",
   "  AGGREGATE[maintain_order: false]",
   "    [col(\"amount\").sum(null_on_empty=true).alias(\"total\"), len().cast(Int64).alias(\"n\")] BY [col(\"customer_id\")]",
   "    FROM",
   "    FILTER col(\"amount\") > 10",
   "    FROM",
   "      DF [\"id\", \"customer_id\", \"amount\"]; PROJECT[\"customer_id\", \"amount\"] 2/3 COLUMNS"
  ],
  "apiOpt": [
   "SORT BY [descending: [true]] [col(\"total\")]",
   "  AGGREGATE[maintain_order: false]",
   "    [col(\"amount\").sum().alias(\"total\"), len().alias(\"n\")] BY [col(\"customer_id\")]",
   "    FROM",
   "    FILTER col(\"amount\") > 10",
   "    FROM",
   "      DF [\"id\", \"customer_id\", \"amount\"]; PROJECT[\"customer_id\", \"amount\"] 2/3 COLUMNS"
  ],
  "verdict": "Same shape, different semantics: the SQL front end asks for sum(null_on_empty=true) and casts the count to Int64, so over no rows SQL returns NULL where the DataFrame returns 0. A misspelled column is only caught at collect()."
 }
];
