//! Article: "Eager aggregation". Compare equivalent SQL formulations and test a weighting trap.
//! Run from lab/: cargo run -p m12-logical-opt --example eager
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for setup in [
        "CREATE TABLE buyers (id INT, active INT) AS VALUES (1,1),(2,1),(3,0),(4,1)",
        "CREATE TABLE sales (sid INT, buyer INT, fee INT) AS VALUES (10,1,7),(11,1,7),(12,2,1),(13,3,NULL),(14,NULL,9)",
    ] {
        println!("{setup}");
        ctx.sql(setup).await?;
    }
    for (label, sql, alternate) in [
        (
            "Totals",
            "SELECT active, sum(fee) AS total FROM buyers JOIN sales ON id = buyer GROUP BY active ORDER BY active",
            "SELECT active, sum(subtotal) AS total FROM buyers JOIN (SELECT buyer, sum(fee) AS subtotal FROM sales GROUP BY buyer) p ON id = buyer GROUP BY active ORDER BY active",
        ),
        (
            "Mean",
            "SELECT avg(fee) AS mean_fee FROM buyers JOIN sales ON id = buyer",
            "SELECT CAST(sum(subtotal) AS DOUBLE PRECISION) / sum(n) AS mean_fee FROM buyers JOIN (SELECT buyer, sum(fee) AS subtotal, count(fee) AS n FROM sales GROUP BY buyer) p ON id = buyer",
        ),
        (
            "Wrong weights",
            "SELECT avg(local_mean) AS mean_fee FROM buyers JOIN (SELECT buyer, avg(fee) AS local_mean FROM sales GROUP BY buyer) p ON id = buyer",
            "SELECT avg(local_mean) AS mean_fee FROM (SELECT buyer, avg(fee) AS local_mean FROM sales GROUP BY buyer) p JOIN buyers ON id = buyer",
        ),
        (
            "Missing",
            "SELECT id, count(*) AS joined, count(sid) AS sold, count(fee) AS priced, sum(fee) AS total FROM buyers LEFT JOIN sales ON id = buyer GROUP BY id ORDER BY id",
            "SELECT id, coalesce(n, 1) AS joined, coalesce(n, 0) AS sold, coalesce(k, 0) AS priced, subtotal AS total FROM buyers LEFT JOIN (SELECT buyer, count(*) AS n, count(fee) AS k, sum(fee) AS subtotal FROM sales GROUP BY buyer) p ON id = buyer ORDER BY id",
        ),
        (
            "Duplicate key",
            "SELECT sum(fee) AS total FROM (SELECT id FROM buyers UNION ALL SELECT id FROM buyers WHERE id = 1) b JOIN sales ON id = buyer",
            "SELECT sum(subtotal) AS total FROM (SELECT id FROM buyers UNION ALL SELECT id FROM buyers WHERE id = 1) b JOIN (SELECT buyer, sum(fee) AS subtotal FROM sales GROUP BY buyer) p ON id = buyer",
        ),
        (
            "Threshold",
            "SELECT active, sum(fee) AS total FROM buyers JOIN sales ON id = buyer AND fee > active GROUP BY active ORDER BY active",
            "SELECT active, sum(subtotal) AS total FROM buyers JOIN (SELECT buyer, fee, sum(fee) AS subtotal FROM sales GROUP BY buyer, fee) p ON id = buyer AND fee > active GROUP BY active ORDER BY active",
        ),
    ] {
        let df = ctx.sql(sql).await?;
        let other = ctx.sql(alternate).await?;
        println!("=== {label}\n{sql}\n-- alternate\n{alternate}");
        println!("-- before\n{}", df.logical_plan().display_indent());
        println!(
            "-- full\n{}",
            df.clone().into_optimized_plan()?.display_indent()
        );
        println!(
            "-- after\n{}",
            other.clone().into_optimized_plan()?.display_indent()
        );
        let result = df.collect().await?;
        let rewritten = other.collect().await?;
        let table = pretty_format_batches(&result)?.to_string();
        assert_eq!(table, pretty_format_batches(&rewritten)?.to_string());
        let rows: usize = result.iter().map(|b| b.num_rows()).sum();
        println!("-- result\n{rows} row(s)\n{table}");
    }
    Ok(())
}
