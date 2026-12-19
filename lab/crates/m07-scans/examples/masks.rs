//! Article: Bitmaps and selection vectors in filters. Compare SQL with Arrow filter and take.
//! Run from lab/: cargo run -p m07-scans --example masks
#[allow(dead_code)]
mod common;
use common::{Result, record};
use datafusion::arrow::array::{Array, BooleanArray, Int64Array, RecordBatch, UInt32Array};
use datafusion::arrow::buffer::{BooleanBuffer, NullBuffer};
use datafusion::arrow::compute::{filter, take};
use datafusion::prelude::*;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new();
    let ids = Int64Array::from_iter_values(100..110);
    let flags = BooleanArray::new(
        BooleanBuffer::from(vec![
            true, true, true, true, true, false, true, false, true, false, true, true, true,
        ]),
        Some(NullBuffer::from(vec![
            true, true, true, true, false, true, true, true, false, true, true, false, true,
        ])),
    )
    .slice(3, 10);
    let batch = RecordBatch::try_from_iter(vec![
        ("id", Arc::new(ids.clone()) as _),
        ("flag", Arc::new(flags.clone()) as _),
    ])?;
    ctx.register_batch("orders", batch)?;
    for (label, test) in [
        ("True", "flag"),
        ("False", "NOT flag"),
        ("Unknown", "flag IS NULL"),
        ("Either", "flag IS NOT FALSE"),
        ("Empty", "flag AND NOT flag"),
    ] {
        let sql = format!("SELECT id FROM orders WHERE {test} ORDER BY id");
        let out = record(&ctx, label, &sql).await?;
        let pred = ctx
            .sql(&format!("SELECT {test} AS p FROM orders"))
            .await?
            .collect()
            .await?;
        let mask = if label == "True" {
            &flags
        } else {
            pred[0]
                .column(0)
                .as_any()
                .downcast_ref::<BooleanArray>()
                .unwrap()
        };
        let keep = BooleanBuffer::from_iter(mask.iter().map(|v| v == Some(true)));
        let indices = UInt32Array::from_iter_values(keep.set_indices_u32());
        let gathered = take(&ids, &indices, None)?;
        let filtered = filter(&ids, mask)?;
        assert_eq!(gathered.as_ref(), filtered.as_ref());
        let selected = out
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
        assert_eq!(
            Int64Array::from(selected),
            *filtered.as_any().downcast_ref::<Int64Array>().unwrap()
        );
        println!("Flag offset: {} bits", flags.values().offset());
        println!("Raw flag bytes: {:?}", flags.values().values());
        println!(
            "Raw validity: {:?}",
            flags.nulls().unwrap().inner().values()
        );
        println!(
            "Input value bits: {}",
            flags
                .values()
                .iter()
                .map(|v| if v { '1' } else { '0' })
                .collect::<String>()
        );
        println!(
            "Input valid bits: {}",
            flags
                .nulls()
                .unwrap()
                .iter()
                .map(|v| if v { '1' } else { '0' })
                .collect::<String>()
        );
        println!(
            "Predicate: {}",
            mask.iter()
                .map(|v| match v {
                    Some(true) => 'T',
                    Some(false) => 'F',
                    None => '?',
                })
                .collect::<String>()
        );
        println!(
            "Keep bits: {}",
            keep.iter()
                .map(|v| if v { '1' } else { '0' })
                .collect::<String>()
        );
        println!("Packed bytes: {:?}", keep.values());
        println!("Positions: {:?}", indices.values().as_ref());
        println!("Index bytes: {}", indices.values().len() * 4);
    }
    Ok(())
}
