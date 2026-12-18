//! Article: "The catalog" (programs from the "Worked example" and "In Rust" sections).
//! A schema provider that logs every question the planner asks it, with an optional
//! artificial delay standing in for a remote catalog service.
//! Run: cargo run -p m04-frontend --example catalog
use async_trait::async_trait;
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::catalog::{MemorySchemaProvider, SchemaProvider, TableProvider};
use datafusion::error::Result;
use datafusion::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct LoggingSchema {
    inner: MemorySchemaProvider,
    delay: Duration,
    lookups: AtomicU64,
}

#[async_trait]
impl SchemaProvider for LoggingSchema {
    fn table_names(&self) -> Vec<String> {
        println!("    catalog: table_names()");
        self.inner.table_names()
    }
    async fn table(&self, name: &str) -> Result<Option<Arc<dyn TableProvider>>> {
        self.lookups.fetch_add(1, Ordering::Relaxed);
        println!("    catalog: table({name:?})");
        tokio::time::sleep(self.delay).await; // simulated network round trip
        self.inner.table(name).await
    }
    fn register_table(
        &self,
        name: String,
        table: Arc<dyn TableProvider>,
    ) -> Result<Option<Arc<dyn TableProvider>>> {
        self.inner.register_table(name, table)
    }
    fn table_exist(&self, name: &str) -> bool {
        println!("    catalog: table_exist({name:?})");
        self.inner.table_exist(name)
    }
}

/// Time only the planning step: parse + resolve names against the catalog + build the logical plan.
async fn plan_only(ctx: &SessionContext, sql: &str) -> Result<Duration> {
    let state = ctx.state();
    let start = Instant::now();
    let _plan = state.create_logical_plan(sql).await?;
    Ok(start.elapsed())
}

#[tokio::main]
async fn main() -> Result<()> {
    // information_schema is off by default in DataFusion; it is itself a view over the catalog.
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_information_schema(true));
    // Build three tables in the default in-memory schema, then move them behind the logging schema.
    ctx.sql("CREATE TABLE customers (id INT, name VARCHAR) AS VALUES (1,'Asha'),(2,'Bo')")
        .await?;
    ctx.sql(
        "CREATE TABLE orders (id INT, customer_id INT, amount INT) AS VALUES (10,1,25),(11,2,8)",
    )
    .await?;
    ctx.sql("CREATE TABLE items (order_id INT, sku VARCHAR) AS VALUES (10,'A'),(11,'B')")
        .await?;
    let shop = Arc::new(LoggingSchema {
        inner: MemorySchemaProvider::new(),
        delay: Duration::ZERO,
        lookups: AtomicU64::new(0),
    });
    for name in ["customers", "orders", "items"] {
        shop.register_table(name.into(), ctx.table_provider(name).await?)?;
    }
    ctx.catalog("datafusion")
        .unwrap()
        .register_schema("shop", shop.clone())?;

    println!("== Which questions does planning ask the catalog?");
    for sql in [
        "SELECT name FROM shop.customers",
        "SELECT c.name, o.amount FROM shop.customers c JOIN shop.orders o ON o.customer_id = c.id \
         WHERE o.id IN (SELECT order_id FROM shop.items)",
        "WITH orders AS (SELECT 1 AS id) SELECT * FROM orders",
        "SELECT * FROM shop.orderz",
    ] {
        println!("  {sql}");
        if let Err(e) = ctx.state().create_logical_plan(sql).await {
            println!("    -> {}", e.strip_backtrace());
        }
    }

    println!("\n== The catalog is also queryable: information_schema");
    let cols = ctx
        .sql(
            "SELECT table_name, column_name, data_type FROM information_schema.columns \
              WHERE table_schema = 'shop' ORDER BY table_name, ordinal_position",
        )
        .await?
        .collect()
        .await?;
    println!("{}", pretty_format_batches(&cols)?);

    // Same tables, same queries, but every table() call now waits 20 ms like a remote service.
    let remote = Arc::new(LoggingSchema {
        inner: MemorySchemaProvider::new(),
        delay: Duration::from_millis(20),
        lookups: AtomicU64::new(0),
    });
    for name in ["customers", "orders", "items"] {
        remote.register_table(name.into(), shop.inner.table(name).await?.unwrap())?;
    }
    ctx.catalog("datafusion")
        .unwrap()
        .register_schema("remote", remote.clone())?;
    println!("== Planning time with a 20 ms (simulated) catalog round trip");
    for (label, sql) in [
        ("1 table ", "SELECT * FROM remote.customers"),
        (
            "2 tables",
            "SELECT * FROM remote.customers c JOIN remote.orders o ON o.customer_id = c.id",
        ),
        (
            "3 tables",
            "SELECT * FROM remote.customers c JOIN remote.orders o ON o.customer_id = c.id \
             JOIN remote.items i ON i.order_id = o.id",
        ),
        (
            "1 table, named 3 times",
            "SELECT * FROM remote.orders a JOIN remote.orders b ON a.id = b.id \
             JOIN remote.orders c ON c.id = b.id",
        ),
    ] {
        let before = remote.lookups.load(Ordering::Relaxed);
        let took = plan_only(&ctx, sql).await?;
        let calls = remote.lookups.load(Ordering::Relaxed) - before;
        println!(
            "  {label}: {calls} lookup(s), planned in {:.1} ms",
            took.as_secs_f64() * 1e3
        );
    }

    // Statistics: for a Parquet table, DataFusion reads them from the file footer, not from ANALYZE.
    let dir = std::env::temp_dir().join("m04_catalog_stats");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("events.parquet");
    ctx.sql(&format!(
        "COPY (SELECT value AS id, value % 100 AS bucket FROM generate_series(1, 100000)) TO '{}' STORED AS PARQUET",
        file.display()
    ))
    .await?
    .collect()
    .await?;
    ctx.register_parquet(
        "events",
        file.to_str().unwrap(),
        ParquetReadOptions::default(),
    )
    .await?;
    ctx.sql("SET datafusion.explain.show_statistics = true")
        .await?
        .collect()
        .await?;
    ctx.sql("SET datafusion.explain.physical_plan_only = true")
        .await?
        .collect()
        .await?;
    println!("\n== Statistics the planner sees for a Parquet table");
    for sql in [
        "EXPLAIN SELECT id FROM events WHERE bucket < 5",
        "EXPLAIN SELECT count(*) FROM events",
    ] {
        println!("-- {sql}");
        let batches = ctx.sql(sql).await?.collect().await?;
        let text = pretty_format_batches(&batches)?.to_string();
        // Keep only the plan column, one operator per line, without table borders.
        for line in text.lines().skip(3) {
            let cell = line.trim_matches('|').trim();
            let plan = cell
                .strip_prefix("physical_plan")
                .unwrap_or(cell)
                .trim_start_matches(" |")
                .trim_end();
            if !plan.trim().is_empty() && !plan.starts_with('+') {
                println!(
                    "   {}",
                    plan.trim_start_matches(' ')
                        .trim_start_matches('|')
                        .trim_end()
                );
            }
        }
    }
    Ok(())
}
