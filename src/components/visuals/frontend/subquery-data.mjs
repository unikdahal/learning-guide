// Recorded output for the subquery articles. DataFusion 55.2: lab example `subqueries` (bound and optimized
// plans, result). PostgreSQL 16.15: EXPLAIN (COSTS OFF) node outline and result. DuckDB 2.0.1: join types in
// its optimized plan. Generated from the programs' output.
export const subqueryCases = [
 {
  "title": "Correlated EXISTS",
  "sql": "SELECT name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)",
  "bound": [
   "Projection: c.name",
   "  Filter: EXISTS (<subquery>)",
   "    Subquery:",
   "      Projection: Int64(1)",
   "        Filter: o.customer_id = outer_ref(c.id)",
   "          SubqueryAlias: o",
   "            TableScan: orders",
   "    SubqueryAlias: c",
   "      TableScan: customers"
  ],
  "optimized": [
   "Projection: c.name",
   "  LeftSemi Join: c.id = __correlated_sq_1.customer_id",
   "    SubqueryAlias: c",
   "      TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __correlated_sq_1",
   "      SubqueryAlias: o",
   "        TableScan: orders projection=[customer_id]"
  ],
  "datafusion": "Asha \u00b7 Bo",
  "postgres": "Hash Join \u203a Seq Scan on customers c \u203a Hash \u203a HashAggregate \u203a Seq Scan on orders o",
  "postgresResult": "Asha \u00b7 Bo",
  "duckdb": "joins: SEMI"
 },
 {
  "title": "NOT EXISTS",
  "sql": "SELECT name FROM customers c WHERE NOT EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)",
  "bound": [
   "Projection: c.name",
   "  Filter: NOT EXISTS (<subquery>)",
   "    Subquery:",
   "      Projection: Int64(1)",
   "        Filter: o.customer_id = outer_ref(c.id)",
   "          SubqueryAlias: o",
   "            TableScan: orders",
   "    SubqueryAlias: c",
   "      TableScan: customers"
  ],
  "optimized": [
   "Projection: c.name",
   "  LeftAnti Join: c.id = __correlated_sq_1.customer_id",
   "    SubqueryAlias: c",
   "      TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __correlated_sq_1",
   "      SubqueryAlias: o",
   "        TableScan: orders projection=[customer_id]"
  ],
  "datafusion": "Cy",
  "postgres": "Hash Anti Join \u203a Seq Scan on customers c \u203a Hash \u203a Seq Scan on orders o",
  "postgresResult": "Cy",
  "duckdb": "joins: ANTI"
 },
 {
  "title": "IN subquery",
  "sql": "SELECT name FROM customers WHERE id IN (SELECT customer_id FROM orders WHERE amount > 20)",
  "bound": [
   "Projection: customers.name",
   "  Filter: customers.id IN (<subquery>)",
   "    Subquery:",
   "      Projection: orders.customer_id",
   "        Filter: orders.amount > Int64(20)",
   "          TableScan: orders",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: customers.name",
   "  LeftSemi Join: customers.id = __correlated_sq_1.customer_id",
   "    TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __correlated_sq_1",
   "      Projection: orders.customer_id",
   "        Filter: orders.amount > Int32(20)",
   "          TableScan: orders projection=[customer_id, amount]"
  ],
  "datafusion": "Asha \u00b7 Bo",
  "postgres": "Hash Join \u203a Seq Scan on customers \u203a Hash \u203a HashAggregate \u203a Seq Scan on orders",
  "postgresResult": "Asha \u00b7 Bo",
  "duckdb": "joins: SEMI"
 },
 {
  "title": "NOT IN, no NULLs in the subquery",
  "sql": "SELECT name FROM customers WHERE id NOT IN (SELECT customer_id FROM orders)",
  "bound": [
   "Projection: customers.name",
   "  Filter: customers.id NOT IN (<subquery>)",
   "    Subquery:",
   "      Projection: orders.customer_id",
   "        TableScan: orders",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: customers.name",
   "  LeftAnti Join: customers.id = __correlated_sq_1.customer_id null_aware",
   "    TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __correlated_sq_1",
   "      TableScan: orders projection=[customer_id]"
  ],
  "datafusion": "Cy",
  "postgres": "Seq Scan on customers \u203a SubPlan 1 \u203a Seq Scan on orders",
  "postgresResult": "Cy",
  "duckdb": "joins: MARK"
 },
 {
  "title": "NOT IN, a NULL in the subquery",
  "sql": "SELECT name FROM customers WHERE id NOT IN (SELECT customer_id FROM orders_n)",
  "bound": [
   "Projection: customers.name",
   "  Filter: customers.id NOT IN (<subquery>)",
   "    Subquery:",
   "      Projection: orders_n.customer_id",
   "        TableScan: orders_n",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: customers.name",
   "  LeftAnti Join: customers.id = __correlated_sq_1.customer_id null_aware",
   "    TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __correlated_sq_1",
   "      TableScan: orders_n projection=[customer_id]"
  ],
  "datafusion": "(no rows)",
  "postgres": "Seq Scan on customers \u203a SubPlan 1 \u203a Seq Scan on orders_n",
  "postgresResult": "(no rows)",
  "duckdb": "joins: MARK"
 },
 {
  "title": "Scalar subquery, uncorrelated",
  "sql": "SELECT name FROM customers WHERE id = (SELECT max(customer_id) FROM orders)",
  "bound": [
   "Projection: customers.name",
   "  Filter: customers.id = (<subquery>)",
   "    Subquery:",
   "      Projection: max(orders.customer_id)",
   "        Aggregate: groupBy=[[]], aggr=[[max(orders.customer_id)]]",
   "          TableScan: orders",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: customers.name",
   "  Filter: customers.id = (<subquery>)",
   "    Subquery:",
   "      Aggregate: groupBy=[[]], aggr=[[max(orders.customer_id)]]",
   "        TableScan: orders projection=[customer_id]",
   "    TableScan: customers projection=[id, name]"
  ],
  "datafusion": "Bo",
  "postgres": "Seq Scan on customers \u203a InitPlan 1 (returns $0) \u203a Aggregate \u203a Seq Scan on orders",
  "postgresResult": "Bo",
  "duckdb": "joins: INNER"
 },
 {
  "title": "Correlated scalar aggregate (sum)",
  "sql": "SELECT name, (SELECT sum(amount) FROM orders o WHERE o.customer_id = c.id) AS total FROM customers c",
  "bound": [
   "Projection: c.name, (<subquery>) AS total",
   "  Subquery:",
   "    Projection: sum(o.amount)",
   "      Aggregate: groupBy=[[]], aggr=[[sum(o.amount)]]",
   "        Filter: o.customer_id = outer_ref(c.id)",
   "          SubqueryAlias: o",
   "            TableScan: orders",
   "  SubqueryAlias: c",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: c.name, __scalar_sq_1.sum(o.amount) AS total",
   "  Left Join: c.id = __scalar_sq_1.customer_id",
   "    SubqueryAlias: c",
   "      TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __scalar_sq_1",
   "      Projection: sum(o.amount), o.customer_id",
   "        Aggregate: groupBy=[[o.customer_id]], aggr=[[sum(CAST(o.amount AS Int64))]]",
   "          SubqueryAlias: o",
   "            TableScan: orders projection=[customer_id, amount]"
  ],
  "datafusion": "Asha, 33 \u00b7 Bo, 40 \u00b7 Cy, NULL",
  "postgres": "Seq Scan on customers c \u203a SubPlan 1 \u203a Aggregate \u203a Seq Scan on orders o",
  "postgresResult": "Asha|33 \u00b7 Bo|40 \u00b7 Cy|",
  "duckdb": "joins: LEFT"
 },
 {
  "title": "Correlated scalar aggregate (count)",
  "sql": "SELECT name, (SELECT count(*) FROM orders o WHERE o.customer_id = c.id) AS n FROM customers c",
  "bound": [
   "Projection: c.name, (<subquery>) AS n",
   "  Subquery:",
   "    Projection: count(Int64(1)) AS count(*)",
   "      Aggregate: groupBy=[[]], aggr=[[count(Int64(1))]]",
   "        Filter: o.customer_id = outer_ref(c.id)",
   "          SubqueryAlias: o",
   "            TableScan: orders",
   "  SubqueryAlias: c",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: c.name, CASE WHEN __scalar_sq_1.__always_true IS NULL THEN Int64(0) ELSE __scalar_sq_1.count(*) END AS n",
   "  Left Join: c.id = __scalar_sq_1.customer_id",
   "    SubqueryAlias: c",
   "      TableScan: customers projection=[id, name]",
   "    SubqueryAlias: __scalar_sq_1",
   "      Projection: count(Int64(1)) AS count(*), o.customer_id, Boolean(true) AS __always_true",
   "        Aggregate: groupBy=[[o.customer_id]], aggr=[[count(Int64(1))]]",
   "          SubqueryAlias: o",
   "            TableScan: orders projection=[customer_id]"
  ],
  "datafusion": "Asha, 2 \u00b7 Bo, 1 \u00b7 Cy, 0",
  "postgres": "Seq Scan on customers c \u203a SubPlan 1 \u203a Aggregate \u203a Seq Scan on orders o",
  "postgresResult": "Asha|2 \u00b7 Bo|1 \u00b7 Cy|0",
  "duckdb": "joins: SINGLE, LEFT, RIGHT"
 },
 {
  "title": "EXISTS inside OR",
  "sql": "SELECT name FROM customers c WHERE region = 'west' OR EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id AND o.amount > 20)",
  "bound": [
   "Projection: c.name",
   "  Filter: c.region = Utf8(\"west\") OR EXISTS (<subquery>)",
   "    Subquery:",
   "      Projection: Int64(1)",
   "        Filter: o.customer_id = outer_ref(c.id) AND o.amount > Int64(20)",
   "          SubqueryAlias: o",
   "            TableScan: orders",
   "    SubqueryAlias: c",
   "      TableScan: customers"
  ],
  "optimized": [
   "Projection: c.name",
   "  Filter: c.region = Utf8View(\"west\") OR __correlated_sq_1.mark",
   "    Projection: c.name, c.region, __correlated_sq_1.mark",
   "      LeftMark Join: c.id = __correlated_sq_1.customer_id",
   "        SubqueryAlias: c",
   "          TableScan: customers projection=[id, name, region]",
   "        SubqueryAlias: __correlated_sq_1",
   "          SubqueryAlias: o",
   "            Projection: orders.customer_id",
   "              Filter: orders.amount > Int32(20)",
   "                TableScan: orders projection=[customer_id, amount]"
  ],
  "datafusion": "Asha \u00b7 Bo",
  "postgres": "Seq Scan on customers c \u203a SubPlan 2 \u203a Seq Scan on orders o",
  "postgresResult": "Asha \u00b7 Bo",
  "duckdb": "joins: MARK"
 },
 {
  "title": "Correlated comparison with an aggregate",
  "sql": "SELECT o.id FROM orders o WHERE o.amount > (SELECT avg(o2.amount) FROM orders o2 WHERE o2.customer_id = o.customer_id)",
  "bound": [
   "Projection: o.id",
   "  Filter: o.amount > (<subquery>)",
   "    Subquery:",
   "      Projection: avg(o2.amount)",
   "        Aggregate: groupBy=[[]], aggr=[[avg(o2.amount)]]",
   "          Filter: o2.customer_id = outer_ref(o.customer_id)",
   "            SubqueryAlias: o2",
   "              TableScan: orders",
   "    SubqueryAlias: o",
   "      TableScan: orders"
  ],
  "optimized": [
   "Projection: o.id",
   "  LeftSemi Join: o.customer_id = __scalar_sq_1.customer_id Filter: CAST(o.amount AS Float64) > __scalar_sq_1.avg(o2.amount)",
   "    SubqueryAlias: o",
   "      TableScan: orders projection=[id, customer_id, amount]",
   "    SubqueryAlias: __scalar_sq_1",
   "      Projection: avg(o2.amount), o2.customer_id",
   "        Aggregate: groupBy=[[o2.customer_id]], aggr=[[avg(CAST(o2.amount AS Float64))]]",
   "          SubqueryAlias: o2",
   "            TableScan: orders projection=[customer_id, amount]"
  ],
  "datafusion": "10",
  "postgres": "Seq Scan on orders o \u203a SubPlan 1 \u203a Aggregate \u203a Seq Scan on orders o2",
  "postgresResult": "10",
  "duckdb": "joins: INNER"
 },
 {
  "title": "Correlated subquery with LIMIT",
  "sql": "SELECT name, (SELECT o.amount FROM orders o WHERE o.customer_id = c.id ORDER BY o.amount DESC LIMIT 1) AS top FROM customers c",
  "bound": [
   "Projection: c.name, (<subquery>) AS top",
   "  Subquery:",
   "    Limit: skip=0, fetch=1",
   "      Sort: o.amount DESC NULLS FIRST",
   "        Projection: o.amount",
   "          Filter: o.customer_id = outer_ref(c.id)",
   "            SubqueryAlias: o",
   "              TableScan: orders",
   "  SubqueryAlias: c",
   "    TableScan: customers"
  ],
  "optimized": [
   "Projection: c.name, (<subquery>) AS top",
   "  Subquery:",
   "    Sort: o.amount DESC NULLS FIRST, fetch=1",
   "      Projection: o.amount",
   "        SubqueryAlias: o",
   "          Filter: orders.customer_id = outer_ref(c.id)",
   "            TableScan: orders",
   "  SubqueryAlias: c",
   "    TableScan: customers projection=[id, name]"
  ],
  "datafusion": "ERROR: This feature is not implemented: Physical plan does not support logical expression ScalarSubquery(<subquery>)",
  "postgres": "Seq Scan on customers c \u203a SubPlan 1 \u203a Limit \u203a Sort \u203a Seq Scan on orders o",
  "postgresResult": "Asha|25 \u00b7 Bo|40 \u00b7 Cy|",
  "duckdb": "joins: SINGLE"
 }
];
