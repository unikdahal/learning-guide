//! Article: "Type checking, coercion and function resolution" (program from the "Costs and trade-offs" section).
//! Where the binder puts a cast decides whether Parquet statistics can skip row groups.
//! Run: cargo run -p m04-frontend --example coercion_pruning
use datafusion::error::Result;
use datafusion::prelude::*;

/// Run EXPLAIN ANALYZE and keep the scan's filter and pruning counters.
async fn scan_report(ctx: &SessionContext, sql: &str) -> Result<()> {
    println!("\n-- {sql}");
    let batches = ctx
        .sql(&format!("EXPLAIN ANALYZE {sql}"))
        .await?
        .collect()
        .await?;
    let text = datafusion::arrow::util::pretty::pretty_format_batches(&batches)?.to_string();
    for line in text.lines().filter(|l| l.contains("DataSourceExec")) {
        let line = line.trim_matches(|c| c == '|' || c == ' ');
        if let Some(p) = line.find("predicate=") {
            let pred = &line[p..];
            println!(
                "   {}",
                &pred[..pred.find(", metrics").unwrap_or(pred.len())]
            );
        }
        for key in ["row_groups_pruned_statistics", "output_rows"] {
            if let Some(i) = line.find(key) {
                let rest = &line[i..];
                println!("   {}", &rest[..rest.find(',').unwrap_or(rest.len())]);
            }
        }
    }
    let rows = ctx.sql(sql).await?.count().await?;
    println!("   rows returned: {rows}");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let dir = std::env::temp_dir().join("m04_coercion_pruning");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("codes.parquet");

    // 100,000 rows in 10 row groups. `id` is an integer; `code` is the same number as
    // zero-padded text, so sorting by either gives the same order and min/max work for both.
    let ctx = SessionContext::new();
    ctx.sql(&format!(
        "COPY (SELECT CAST(value AS INT) AS id, lpad(CAST(value AS VARCHAR), 6, '0') AS code \
         FROM generate_series(0, 99999) ORDER BY value) TO '{}' STORED AS PARQUET \
         OPTIONS ('format.max_row_group_size' '10000')",
        path.display()
    ))
    .await?
    .collect()
    .await?;
    ctx.register_parquet("t", path.to_str().unwrap(), ParquetReadOptions::default())
        .await?;

    scan_report(&ctx, "SELECT * FROM t WHERE id = 42").await?;
    scan_report(&ctx, "SELECT * FROM t WHERE id = '42'").await?;
    scan_report(&ctx, "SELECT * FROM t WHERE code = '000042'").await?;
    scan_report(&ctx, "SELECT * FROM t WHERE code = 42").await?;
    Ok(())
}
