//! Article: "String functions at speed". Compare UTF-8 bytes, character counts and pattern rewrites.
//! Run from lab/: cargo run -p m06-expressions --example strings
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE labels (id BIGINT, tag VARCHAR) AS VALUES (1,'a'),(2,'aa'),(3,'abc'),(4,'café'),(5,'café'),(6,'猫'),(7,'CAB'),(8,''),(9,NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    for (label, expr) in [
        (
            "Lengths",
            "char_length(tag) AS chars, octet_length(tag) AS bytes",
        ),
        ("Slice", "substr(tag, 1, 4) AS piece"),
        ("Lower", "lower(tag) AS folded"),
        ("Prefix", "tag LIKE 'ca%' AS matched"),
        ("One more", "tag LIKE 'caf_' AS matched"),
        ("Both ends", "tag LIKE 'a%a' AS matched"),
        ("Inside", "tag LIKE '%ab%' AS matched"),
        ("Regex", "regexp_like(tag, '^ca') AS matched"),
    ] {
        let sql = format!("SELECT id, tag, {expr} FROM labels ORDER BY id");
        let output = common::record(&ctx, label, &sql).await?;
        let tag = output.column(1);
        println!("Input type: {}", tag.data_type());
        for i in 0..tag.len() {
            let s = datafusion::arrow::util::display::array_value_to_string(tag, i)?;
            if tag.is_null(i) {
                println!("{} NULL", i + 1);
            } else {
                println!("{} {s:?} {:02x?}", i + 1, s.as_bytes());
            }
        }
    }
    Ok(())
}
