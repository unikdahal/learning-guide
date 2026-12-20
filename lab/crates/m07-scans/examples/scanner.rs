//! Article: Lab: a Parquet scanner with pruning. Verify custom group and page selections against SQL.
//! Run from lab/: cargo run -p m07-scans --example scanner
mod common;
#[path = "common/counters.rs"]
mod counters;
#[path = "common/prune.rs"]
mod prune;
use array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use common::{Fixture, Result, observe};
use datafusion::{arrow::array, parquet, prelude::*};
use parquet::file::properties::WriterProperties;
use std::{fs::File, sync::Arc};

fn input() -> RecordBatch {
    let n = 262144;
    let ids = Int64Array::from_iter_values(0..n);
    let keys = Int64Array::from_iter((0..n).map(|i| (i % 4096 != 0).then_some(i / 2 * 2)));
    let notes = StringArray::from_iter_values((0..n).map(|i| format!("{i:0128}")));
    RecordBatch::try_from_iter(vec![
        ("id", Arc::new(ids) as ArrayRef),
        ("key_id", Arc::new(keys) as _),
        ("note", Arc::new(notes) as _),
    ])
    .unwrap()
}

#[tokio::main]
async fn main() -> Result<()> {
    let props = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_max_row_group_row_count(Some(32768))
        .set_write_batch_size(2048)
        .set_data_page_row_count_limit(2048)
        .build();
    let file = Fixture::new(input(), props)?;
    let ctx = file.session(SessionConfig::new()).await?;
    for (name, mode, lo, hi) in prune::CASES {
        let predicate = format!("key_id BETWEEN {lo} AND {hi}");
        let sql = format!(
            "SELECT count(*) AS n, coalesce(sum(id), 0) AS total FROM orders WHERE {predicate}"
        );
        let summary = observe(&ctx, name, &sql, counters::counters).await?;
        let selected = prune::scan(File::open(&file.path)?, mode, lo, hi)?;
        let query = format!("SELECT id FROM orders WHERE {predicate} ORDER BY id");
        let batches = ctx.sql(&query).await?.collect().await?;
        let expected = batches
            .iter()
            .flat_map(|b| {
                b.column(0)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .values()
                    .iter()
                    .copied()
            })
            .collect::<Vec<_>>();
        assert_eq!(selected.ids, expected);
        let total = expected.iter().sum::<i64>();
        for (i, value) in [expected.len() as i64, total].into_iter().enumerate() {
            assert_eq!(
                summary[0]
                    .column(i)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .value(0),
                value
            );
        }
        println!("Scanner mode: {mode:?}");
        println!("Groups: {:?}", selected.groups);
        println!("Candidate rows: {}", selected.decoded);
        println!("Matched rows: {}", expected.len());
        println!("ID sum: {total}");
        if expected.len() <= 10 {
            println!("Verified IDs: {expected:?}");
        }
        println!("File bytes: {}", file.path.metadata()?.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use parquet::file::properties::EnabledStatistics;
    use prune::Mode;

    #[test]
    fn range_edges_and_nulls_survive_group_rebasing() -> Result<()> {
        let props = WriterProperties::builder()
            .set_max_row_group_row_count(Some(32768))
            .set_write_batch_size(2048)
            .set_data_page_row_count_limit(2048)
            .build();
        let file = Fixture::new(input(), props)?;
        let scan = |lo, hi| prune::scan(File::open(&file.path).unwrap(), Mode::Pages, lo, hi);
        let edge = scan(65532, 65538)?;
        assert_eq!(edge.groups, [1, 2]);
        assert_eq!(edge.decoded, 4096);
        assert_eq!(edge.ids, [65532, 65533, 65534, 65535, 65537, 65538, 65539]);
        let gap = scan(71001, 71001)?;
        assert_eq!(gap.decoded, 2048);
        assert!(gap.ids.is_empty());
        assert!(scan(-10, -1)?.ids.is_empty());
        Ok(())
    }

    #[test]
    fn no_statistics_falls_back_to_exact_filter() -> Result<()> {
        let props = WriterProperties::builder()
            .set_statistics_enabled(EnabledStatistics::None)
            .set_offset_index_disabled(true)
            .build();
        let file = Fixture::new(input().slice(0, 8), props)?;
        let result = prune::scan(File::open(&file.path)?, Mode::Pages, 0, 2)?;
        assert_eq!(result.decoded, 8);
        assert_eq!(result.ids, [1, 2, 3]);
        Ok(())
    }
}
