//! Record logical, optimized and physical plans and return the ordered SQL output.
use datafusion::arrow::array::RecordBatch;
use datafusion::arrow::compute::concat_batches;
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::physical_plan::displayable;
use datafusion::prelude::*;

pub async fn record(ctx: &SessionContext, name: &str, sql: &str) -> Result<RecordBatch> {
    let df = ctx.sql(sql).await?;
    let physical = df.create_physical_plan().await?;
    let schema = physical.schema();
    println!(
        "=== {name}\n{sql}\n-- before\n{}",
        df.logical_plan().display_indent()
    );
    println!(
        "-- after\n{}",
        df.clone().into_optimized_plan()?.display_indent()
    );
    println!(
        "-- physical\n{}",
        displayable(physical.as_ref()).indent(false)
    );
    let output = concat_batches(&schema, &df.collect().await?)?;
    println!(
        "-- result\n{}",
        pretty_format_batches(std::slice::from_ref(&output))?
    );
    println!("-- full");
    Ok(output)
}
