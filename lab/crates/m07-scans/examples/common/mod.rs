//! Create a private Parquet fixture and collect plans and batches from the same scan.
use datafusion::arrow::array::{Int64Array, RecordBatch, StringArray};
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::physical_plan::{collect, displayable};
use datafusion::prelude::*;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Fixture {
    pub path: PathBuf,
    owned: bool,
}

impl Fixture {
    pub fn new(batch: RecordBatch, props: WriterProperties) -> Result<Self> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let supplied = std::env::var_os("M07_DIR");
        let owned = supplied.is_none();
        let dir = supplied.map(PathBuf::from).unwrap_or_else(|| {
            std::env::temp_dir().join(format!("scan-{}-{sequence}", std::process::id()))
        });
        if owned {
            fs::create_dir(&dir)?;
        }
        let path = dir.join("orders.parquet");
        let mut writer =
            ArrowWriter::try_new(File::create_new(&path)?, batch.schema(), Some(props))?;
        writer.write(&batch)?;
        writer.close()?;
        println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
        Ok(Self { path, owned })
    }

    pub async fn session(&self, config: SessionConfig) -> Result<SessionContext> {
        let ctx = SessionContext::new_with_config(config.with_target_partitions(1));
        ctx.register_parquet(
            "orders",
            self.path.to_str().unwrap(),
            ParquetReadOptions::default(),
        )
        .await?;
        Ok(ctx)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.owned {
            let _ = fs::remove_file(&self.path);
            let _ = fs::remove_dir(self.path.parent().unwrap());
        }
    }
}

#[allow(dead_code)]
pub fn orders() -> RecordBatch {
    RecordBatch::try_from_iter(vec![
        ("id", Arc::new(Int64Array::from_iter_values(1..=10)) as _),
        (
            "units",
            Arc::new(Int64Array::from(vec![
                Some(2),
                None,
                Some(2),
                Some(0),
                Some(5),
                Some(3),
                None,
                Some(9),
                Some(9),
                Some(1),
            ])) as _,
        ),
        (
            "city",
            Arc::new(StringArray::from(vec![
                "Oslo", "Lima", "Oslo", "Rome", "Lima", "Oslo", "Rome", "Lima", "Lima", "Rome",
            ])) as _,
        ),
    ])
    .unwrap()
}

// Each standalone example compiles this module separately.
#[allow(dead_code)]
pub async fn record(ctx: &SessionContext, name: &str, sql: &str) -> Result<Vec<RecordBatch>> {
    observe(ctx, name, sql, |_| {}).await
}

pub async fn observe(
    ctx: &SessionContext,
    name: &str,
    sql: &str,
    inspect: impl FnOnce(&dyn datafusion::physical_plan::ExecutionPlan),
) -> Result<Vec<RecordBatch>> {
    let df = ctx.sql(sql).await?;
    let plan = df.create_physical_plan().await?;
    println!(
        "=== {name}\n{sql}\n-- before\n{}",
        df.logical_plan().display_indent()
    );
    println!("-- after\n{}", df.into_optimized_plan()?.display_indent());
    println!("-- physical\n{}", displayable(plan.as_ref()).indent(false));
    let batches = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
    println!("-- result\n{}\n-- full", pretty_format_batches(&batches)?);
    inspect(plan.as_ref());
    Ok(batches)
}
