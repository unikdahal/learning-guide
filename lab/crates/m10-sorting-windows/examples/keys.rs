//! Normalized keys and row formats for sorting. Compare Arrow bytes with SQL order.
//! Run from lab/: cargo run -p m10-sorting-windows --example keys
mod common;
use common::{Result, record};
use datafusion::arrow::{
    array::{Array, Int32Array, StringArray},
    compute::SortOptions,
    row::{RowConverter, SortField},
};
use datafusion::prelude::*;
#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let p = Int32Array::from(vec![
        Some(0),
        Some(-1),
        Some(0),
        Some(0),
        Some(0),
        None,
        Some(0),
        Some(-1),
        Some(0),
    ]);
    let tag = StringArray::from(vec![
        Some("abcdefghX"),
        Some("b"),
        None,
        Some("abcdefgh"),
        Some(""),
        Some("z"),
        Some("a"),
        Some("aa"),
        Some("é"),
    ]);
    ctx.register_batch(
        "queue",
        datafusion::arrow::record_batch::RecordBatch::try_from_iter([
            (
                "id",
                std::sync::Arc::new(Int32Array::from_iter_values(1..=9))
                    as datafusion::arrow::array::ArrayRef,
            ),
            ("p", std::sync::Arc::new(p.clone())),
            ("tag", std::sync::Arc::new(tag.clone())),
        ])?,
    )?;
    for (name, rev, first) in [
        ("Ascending", false, false),
        ("Mixed", true, false),
        ("Nulls", true, true),
    ] {
        let direction = if rev { "DESC" } else { "ASC" };
        let nulls = if first { "FIRST" } else { "LAST" };
        let sql = format!(
            "SELECT id,p,tag FROM queue ORDER BY p ASC NULLS LAST, tag {direction} NULLS {nulls}"
        );
        record(&ctx, name, &sql).await?;
        let converter = RowConverter::new(vec![
            SortField::new_with_options(
                p.data_type().clone(),
                SortOptions {
                    descending: false,
                    nulls_first: false,
                },
            ),
            SortField::new_with_options(
                tag.data_type().clone(),
                SortOptions {
                    descending: rev,
                    nulls_first: first,
                },
            ),
        ])?;
        let rows = converter.convert_columns(&[
            std::sync::Arc::new(p.clone()),
            std::sync::Arc::new(tag.clone()),
        ])?;
        let mut ids: Vec<_> = (0..p.len()).collect();
        ids.sort_by(|&i, &j| rows.row(i).as_ref().cmp(rows.row(j).as_ref()));
        println!("Arrow: id | p | tag");
        for &i in &ids {
            let row = rows.row(i);
            let (a, b) = row.as_ref().split_at(5);
            println!("{} | {} | {}", i + 1, hex(a), hex(b));
        }
        let expected = ctx.sql(&sql).await?.collect().await?;
        let mut sql_ids = Vec::new();
        for batch in expected {
            for i in 0..batch.num_rows() {
                sql_ids.push(
                    datafusion::arrow::util::display::array_value_to_string(batch.column(0), i)?
                        .parse::<usize>()?,
                );
            }
        }
        assert_eq!(sql_ids, ids.iter().map(|i| i + 1).collect::<Vec<_>>());
        println!("SQL matches byte order");
    }
    Ok(())
}
fn hex(b: &[u8]) -> String {
    use std::fmt::Write;
    b.iter().fold(String::new(), |mut s, x| {
        write!(s, "{x:02X}").unwrap();
        s
    })
}
