//! Article: "Lab: writing optimizer rules in DataFusion". Isolate SelfFilter and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example self_filter
use std::sync::Arc;

use datafusion::arrow::datatypes::DataType;
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::common::tree_node::Transformed;
use datafusion::error::Result;
use datafusion::execution::session_state::SessionStateBuilder;
use datafusion::logical_expr::{ExprSchemable, Filter, LogicalPlan, Operator};
use datafusion::optimizer::optimizer::{ApplyOrder, OptimizerConfig, OptimizerRule};
use datafusion::optimizer::{Optimizer, OptimizerContext};
use datafusion::prelude::*;

#[derive(Debug)]
struct SelfFilter;

impl OptimizerRule for SelfFilter {
    fn name(&self) -> &str {
        "int_self_filter"
    }

    fn apply_order(&self) -> Option<ApplyOrder> {
        Some(ApplyOrder::BottomUp)
    }

    fn rewrite(
        &self,
        plan: LogicalPlan,
        _config: &dyn OptimizerConfig,
    ) -> Result<Transformed<LogicalPlan>> {
        if let LogicalPlan::Filter(filter) = &plan
            && let Expr::BinaryExpr(eq) = &filter.predicate
            && eq.op == Operator::Eq
            && let Expr::Column(column) = eq.left.as_ref()
            && eq.left == eq.right
            && eq.left.get_type(filter.input.schema())? == DataType::Int32
        {
            let predicate = Expr::Column(column.clone()).is_not_null();
            let input = Arc::clone(&filter.input);
            let replacement = Filter::try_new(predicate, input)?;
            return Ok(Transformed::yes(LogicalPlan::Filter(replacement)));
        }
        Ok(Transformed::no(plan))
    }
}

const SETUP: &str = "CREATE TABLE tickets (id INT, fee INT) AS VALUES (1,7),(2,7),(3,NULL),(4,4)";

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    println!("{SETUP}");
    ctx.sql(SETUP).await?;
    let state = ctx.state();
    let isolated = SessionStateBuilder::new_from_existing(ctx.state())
        .with_optimizer_rules(vec![])
        .build();
    assert!(isolated.optimizers().is_empty());
    let optimizer = Optimizer::with_rules(vec![Arc::new(SelfFilter)]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        (
            "Same column",
            "SELECT id, fee FROM tickets WHERE fee = fee ORDER BY id",
        ),
        (
            "Explicit test",
            "SELECT id, fee FROM tickets WHERE fee IS NOT NULL ORDER BY id",
        ),
        (
            "Show truth",
            "SELECT id, fee = fee AS same_fee FROM tickets ORDER BY id",
        ),
        (
            "Two columns",
            "SELECT id FROM tickets WHERE fee = id ORDER BY id",
        ),
        (
            "Arithmetic",
            "SELECT id FROM tickets WHERE fee + 1 = fee + 1 ORDER BY id",
        ),
        (
            "Conjunction",
            "SELECT id FROM tickets WHERE fee = fee AND id > 1 ORDER BY id",
        ),
        (
            "Duplicates",
            "SELECT fee FROM tickets WHERE fee = fee ORDER BY fee",
        ),
        (
            "All missing",
            "SELECT id FROM (SELECT id, fee FROM tickets WHERE fee IS NULL) t WHERE fee = fee ORDER BY id",
        ),
    ] {
        let df = ctx.sql(sql).await?;
        let before = state.analyzer().execute_and_check(
            df.logical_plan().clone(),
            state.config_options(),
            |_, _| {},
        )?;
        println!("=== {label}\n{sql}\n-- before\n{}", before.display_indent());
        let after = optimizer.optimize(before.clone(), &config, |_, _| {})?;
        assert_eq!(before.schema(), after.schema());
        println!("-- after\n{}", after.display_indent());
        println!(
            "-- full\n{}",
            df.clone().into_optimized_plan()?.display_indent()
        );
        let result = DataFrame::new(isolated.clone(), before).collect().await?;
        let rewritten = DataFrame::new(isolated.clone(), after).collect().await?;
        let table = pretty_format_batches(&result)?.to_string();
        assert_eq!(table, pretty_format_batches(&rewritten)?.to_string());
        let rows: usize = result.iter().map(|b| b.num_rows()).sum();
        println!("-- result\n{rows} row(s)\n{table}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn plan(sql: &str) -> Result<LogicalPlan> {
        let ctx = SessionContext::new();
        ctx.sql(SETUP).await?;
        let state = ctx.state();
        state.analyzer().execute_and_check(
            ctx.sql(sql).await?.logical_plan().clone(),
            state.config_options(),
            |_, _| {},
        )
    }

    fn once(input: LogicalPlan) -> Result<LogicalPlan> {
        Optimizer::with_rules(vec![Arc::new(SelfFilter)]).optimize(
            input,
            &OptimizerContext::new().with_max_passes(1),
            |_, _| {},
        )
    }

    #[test]
    fn rewrites_once_and_preserves_schema() -> Result<()> {
        let runtime = tokio::runtime::Runtime::new()?;
        let input = runtime.block_on(plan("SELECT fee FROM tickets WHERE fee = fee"))?;
        let output = once(input.clone())?;
        assert_eq!(input.schema(), output.schema());
        assert_ne!(input, output);
        assert!(
            output
                .display_indent()
                .to_string()
                .contains("tickets.fee IS NOT NULL")
        );
        assert_eq!(once(output.clone())?, output);
        let LogicalPlan::Projection(root) = output else {
            panic!("expected projection")
        };
        let unchanged = SelfFilter.rewrite((*root.input).clone(), &OptimizerContext::new())?;
        assert!(!unchanged.transformed);
        Ok(())
    }

    #[tokio::test]
    async fn declines_unsafe_or_unsupported_shapes() -> Result<()> {
        for sql in [
            "SELECT fee = fee FROM tickets",
            "SELECT id FROM tickets WHERE fee = id",
            "SELECT id FROM tickets WHERE fee <> fee",
            "SELECT id FROM tickets WHERE fee + 1 = fee + 1",
            "SELECT id FROM tickets WHERE fee = fee AND id > 1",
            "SELECT id FROM tickets WHERE random() = random()",
            "SELECT f FROM (SELECT CAST(fee AS BIGINT) AS f FROM tickets) t WHERE f = f",
            "SELECT a.id FROM tickets a JOIN tickets b ON a.id = b.id WHERE a.fee = b.fee",
        ] {
            let input = plan(sql).await?;
            assert_eq!(once(input.clone())?, input, "{sql}");
        }
        Ok(())
    }

    #[tokio::test]
    async fn preserves_duplicate_fees_and_drops_null() -> Result<()> {
        use datafusion::arrow::array::Int32Array;

        let input = plan("SELECT fee FROM tickets WHERE fee = fee ORDER BY fee").await?;
        let state = SessionStateBuilder::new_from_existing(SessionContext::new().state())
            .with_optimizer_rules(vec![])
            .build();
        for candidate in [input.clone(), once(input)?] {
            let batches = DataFrame::new(state.clone(), candidate).collect().await?;
            let values: Vec<_> = batches
                .iter()
                .flat_map(|batch| {
                    batch
                        .column(0)
                        .as_any()
                        .downcast_ref::<Int32Array>()
                        .unwrap()
                        .iter()
                })
                .collect();
            assert_eq!(values, [Some(4), Some(7), Some(7)]);
        }
        Ok(())
    }
}
