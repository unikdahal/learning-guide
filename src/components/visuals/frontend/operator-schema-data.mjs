// Recorded output of lab/crates/m04-frontend/examples/operators.rs (DataFusion 55.2): each operator of the
// bound (unoptimized) plan with the schema it produces. Generated from the program's output.
export const operatorCases = [
 {
  "title": "Scan, Filter, Projection",
  "sql": "SELECT id, amount * 2 AS doubled FROM orders WHERE amount > 10",
  "nodes": [
   {
    "depth": 0,
    "op": "Projection: orders.id, orders.amount * Int64(2) AS doubled",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "doubled",
      "Decimal128(31, 2)",
      true,
      "doubled"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Filter: orders.amount > Int64(10)",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 },
 {
  "title": "Inner join",
  "sql": "SELECT c.name, o.amount FROM customers c JOIN orders o ON o.customer_id = c.id",
  "nodes": [
   {
    "depth": 0,
    "op": "Projection: c.name, o.amount",
    "fields": [
     [
      "c.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "o.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Inner Join:  Filter: o.customer_id = c.id",
    "fields": [
     [
      "c.id",
      "Int32",
      false,
      "id"
     ],
     [
      "c.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "c.region",
      "Utf8View",
      true,
      "region"
     ],
     [
      "o.id",
      "Int32",
      false,
      "id"
     ],
     [
      "o.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "o.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "SubqueryAlias: c",
    "fields": [
     [
      "c.id",
      "Int32",
      false,
      "id"
     ],
     [
      "c.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "c.region",
      "Utf8View",
      true,
      "region"
     ]
    ]
   },
   {
    "depth": 3,
    "op": "TableScan: customers",
    "fields": [
     [
      "customers.id",
      "Int32",
      false,
      "id"
     ],
     [
      "customers.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "customers.region",
      "Utf8View",
      true,
      "region"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "SubqueryAlias: o",
    "fields": [
     [
      "o.id",
      "Int32",
      false,
      "id"
     ],
     [
      "o.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "o.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 3,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 },
 {
  "title": "Left join",
  "sql": "SELECT c.name, o.id, o.amount FROM customers c LEFT JOIN orders o ON o.customer_id = c.id",
  "nodes": [
   {
    "depth": 0,
    "op": "Projection: c.name, o.id, o.amount",
    "fields": [
     [
      "c.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "o.id",
      "Int32",
      true,
      "id"
     ],
     [
      "o.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Left Join:  Filter: o.customer_id = c.id",
    "fields": [
     [
      "c.id",
      "Int32",
      false,
      "id"
     ],
     [
      "c.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "c.region",
      "Utf8View",
      true,
      "region"
     ],
     [
      "o.id",
      "Int32",
      true,
      "id"
     ],
     [
      "o.customer_id",
      "Int32",
      true,
      "customer_id"
     ],
     [
      "o.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "SubqueryAlias: c",
    "fields": [
     [
      "c.id",
      "Int32",
      false,
      "id"
     ],
     [
      "c.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "c.region",
      "Utf8View",
      true,
      "region"
     ]
    ]
   },
   {
    "depth": 3,
    "op": "TableScan: customers",
    "fields": [
     [
      "customers.id",
      "Int32",
      false,
      "id"
     ],
     [
      "customers.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "customers.region",
      "Utf8View",
      true,
      "region"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "SubqueryAlias: o",
    "fields": [
     [
      "o.id",
      "Int32",
      false,
      "id"
     ],
     [
      "o.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "o.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 3,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 },
 {
  "title": "Aggregate",
  "sql": "SELECT customer_id, count(*) AS n, sum(amount) AS total FROM orders GROUP BY customer_id",
  "nodes": [
   {
    "depth": 0,
    "op": "Projection: orders.customer_id, count(Int64(1)) AS count(*) AS n, sum(orders.amount) AS total",
    "fields": [
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "n",
      "Int64",
      false,
      "n"
     ],
     [
      "total",
      "Decimal128(20, 2)",
      true,
      "total"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Aggregate: groupBy=[[orders.customer_id]], aggr=[[count(Int64(1)), sum(orders.amount)]]",
    "fields": [
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "count(Int64(1))",
      "Int64",
      false,
      "count(Int64(1))"
     ],
     [
      "sum(orders.amount)",
      "Decimal128(20, 2)",
      true,
      "sum(orders.amount)"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 },
 {
  "title": "Sort and Limit",
  "sql": "SELECT id, amount FROM orders ORDER BY amount DESC NULLS LAST LIMIT 2",
  "nodes": [
   {
    "depth": 0,
    "op": "Limit: skip=0, fetch=2",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Sort: orders.amount DESC NULLS LAST",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "Projection: orders.id, orders.amount",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   },
   {
    "depth": 3,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 },
 {
  "title": "Union",
  "sql": "SELECT id FROM customers UNION ALL SELECT customer_id FROM orders",
  "nodes": [
   {
    "depth": 0,
    "op": "Union",
    "fields": [
     [
      "id",
      "Int32",
      false,
      "id"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Projection: customers.id",
    "fields": [
     [
      "customers.id",
      "Int32",
      false,
      "id"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "TableScan: customers",
    "fields": [
     [
      "customers.id",
      "Int32",
      false,
      "id"
     ],
     [
      "customers.name",
      "Utf8View",
      false,
      "name"
     ],
     [
      "customers.region",
      "Utf8View",
      true,
      "region"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "Projection: orders.customer_id",
    "fields": [
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 },
 {
  "title": "Window",
  "sql": "SELECT id, amount, rank() OVER (PARTITION BY customer_id ORDER BY amount DESC) AS r FROM orders",
  "nodes": [
   {
    "depth": 0,
    "op": "Projection: orders.id, orders.amount, rank() PARTITION BY [orders.customer_id] ORDER BY [orders.amount DESC NULLS FIRST] RANGE BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW AS r",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ],
     [
      "r",
      "UInt64",
      false,
      "r"
     ]
    ]
   },
   {
    "depth": 1,
    "op": "WindowAggr: windowExpr=[[rank() PARTITION BY [orders.customer_id] ORDER BY [orders.amount DESC NULLS FIRST] RANGE BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW]]",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ],
     [
      "rank() PARTITION BY [orders.customer_id] ORDER BY [orders.amount DESC NULLS FIRST] RANGE BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW",
      "UInt64",
      false,
      "rank() PARTITION BY [orders.customer_id] ORDER BY [orders.amount DESC NULLS FIRST] RANGE BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW"
     ]
    ]
   },
   {
    "depth": 2,
    "op": "TableScan: orders",
    "fields": [
     [
      "orders.id",
      "Int32",
      false,
      "id"
     ],
     [
      "orders.customer_id",
      "Int32",
      false,
      "customer_id"
     ],
     [
      "orders.amount",
      "Decimal128(10, 2)",
      true,
      "amount"
     ]
    ]
   }
  ]
 }
];
