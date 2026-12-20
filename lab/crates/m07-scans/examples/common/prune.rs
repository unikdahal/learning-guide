//! Shared implementation for Lab: a Parquet scanner with pruning.
//! Run from lab/: cargo run -p m07-scans --example scanner
use super::array::Int64Array;
use super::parquet::{
    arrow::{
        ProjectionMask,
        arrow_reader::{ArrowReaderOptions, ParquetRecordBatchReaderBuilder, RowSelection},
    },
    errors::Result,
    file::{
        metadata::PageIndexPolicy, page_index::column_index::ColumnIndexMetaData,
        reader::ChunkReader, statistics::Statistics,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Full,
    Project,
    Groups,
    Pages,
}

pub const CASES: [(&str, Mode, i64, i64); 7] = [
    ("Full", Mode::Full, 71000, 71006),
    ("Project", Mode::Project, 71000, 71006),
    ("Groups", Mode::Groups, 71000, 71006),
    ("Pages", Mode::Pages, 71000, 71006),
    ("Boundary", Mode::Pages, 65532, 65538),
    ("Gap", Mode::Pages, 71001, 71001),
    ("Broad", Mode::Pages, 0, 262143),
];

pub struct Selection {
    pub groups: Vec<usize>,
    pub decoded: usize,
    pub ids: Vec<i64>,
}

fn possible(min: Option<&i64>, max: Option<&i64>, lo: i64, hi: i64) -> bool {
    !min.is_some_and(|&v| v > hi) && !max.is_some_and(|&v| v < lo)
}

/// The fixture has three flat columns: id, key_id and note, in that order.
pub fn scan<R: ChunkReader + 'static>(file: R, mode: Mode, lo: i64, hi: i64) -> Result<Selection> {
    let policy = if mode == Mode::Pages {
        PageIndexPolicy::Optional
    } else {
        PageIndexPolicy::Skip
    };
    let options = ArrowReaderOptions::new().with_page_index_policy(policy);
    let mut builder = ParquetRecordBatchReaderBuilder::try_new_with_options(file, options)?;
    if mode != Mode::Full {
        let mask = ProjectionMask::roots(builder.parquet_schema(), [0, 1]);
        builder = builder.with_projection(mask);
    }
    let mut groups = vec![];
    let mut intervals = vec![];
    let mut base = 0;
    for (g, group) in builder.metadata().row_groups().iter().enumerate() {
        if matches!(mode, Mode::Groups | Mode::Pages)
            && let Some(Statistics::Int64(stats)) = group.column(1).statistics()
            && !possible(stats.min_opt(), stats.max_opt(), lo, hi)
        {
            continue;
        }
        groups.push(g);
        let rows = group.num_rows() as usize;
        let index = builder.metadata().page_index_for_row_group(g);
        if mode == Mode::Pages
            && let (Some(ColumnIndexMetaData::INT64(bounds)), Some(offsets)) =
                (index.column_index(1), index.offset_index(1))
            && bounds.num_pages() as usize == offsets.page_locations().len()
            && !offsets.page_locations().is_empty()
        {
            let pages = offsets.page_locations();
            for (p, page) in pages.iter().enumerate() {
                if possible(bounds.min_value(p), bounds.max_value(p), lo, hi) {
                    let start = page.first_row_index as usize;
                    let end = pages
                        .get(p + 1)
                        .map_or(rows, |next| next.first_row_index as usize);
                    intervals.push(base + start..base + end);
                }
            }
        } else {
            intervals.push(base..base + rows);
        }
        base += rows;
    }
    builder = builder.with_row_groups(groups.clone());
    if mode == Mode::Pages {
        let selection = RowSelection::from_consecutive_ranges(intervals.into_iter(), base);
        builder = builder.with_row_selection(selection);
    }
    let mut ids = vec![];
    let mut decoded = 0;
    for batch in builder.build()? {
        let batch = batch?;
        decoded += batch.num_rows();
        let column = |i| {
            batch
                .column(i)
                .as_any()
                .downcast_ref::<Int64Array>()
                .unwrap()
        };
        for (i, key) in column(1).iter().enumerate() {
            if key.is_some_and(|v| (lo..=hi).contains(&v)) {
                ids.push(column(0).value(i));
            }
        }
    }
    Ok(Selection {
        groups,
        decoded,
        ids,
    })
}
