//! Capture SQL plans and results from the same DataFusion session.
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::physical_plan::{ExecutionPlan, collect, displayable};
use datafusion::prelude::*;
use std::sync::Arc;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub async fn record(ctx: &SessionContext, name: &str, sql: &str) -> Result<Arc<dyn ExecutionPlan>> {
    let df = ctx.sql(sql).await?;
    let plan = df.create_physical_plan().await?;
    println!(
        "=== {name}\n{sql}\n-- before\n{}",
        df.logical_plan().display_indent()
    );
    println!("-- after\n{}", df.into_optimized_plan()?.display_indent());
    println!("-- physical\n{}", displayable(plan.as_ref()).indent(false));
    let batches = collect(plan.clone(), ctx.task_ctx()).await?;
    let result = if batches.iter().all(|b| b.num_rows() == 0) {
        "No rows".to_string()
    } else {
        pretty_format_batches(&batches)?.to_string()
    };
    println!("-- result\n{result}\n-- full");
    Ok(plan)
}
