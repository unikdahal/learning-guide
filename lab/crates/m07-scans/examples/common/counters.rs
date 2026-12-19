//! Inspect only metrics attached to the executed scan.
use datafusion::physical_plan::ExecutionPlan;

pub fn counters(plan: &dyn ExecutionPlan) {
    if plan.name() == "DataSourceExec" {
        if let Some(metrics) = plan.metrics() {
            for metric in metrics.aggregate_by_name().iter() {
                let value = metric.value();
                match value.name() {
                    "bytes_scanned"
                    | "output_rows"
                    | "pushdown_rows_pruned"
                    | "pushdown_rows_matched" => println!("{}: {}", value.name(), value.as_usize()),
                    name if name.contains("row_groups") || name.starts_with("page_index_rows") => {
                        println!("{name}: {value}")
                    }
                    _ => {}
                }
            }
        }
    } else {
        for child in plan.children() {
            counters(child.as_ref());
        }
    }
}
