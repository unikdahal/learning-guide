//! Article: Schema evolution. Read an old file through a newer schema, by field ID and by name.
//! Run from lab/: cargo run -p m18-table-formats --example schema
#[derive(Clone, Debug, PartialEq)]
enum Cell {
    Null,
    Int(i32),
    Long(i64),
    Double(f64),
    Text(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Type {
    Int,
    Long,
    Double,
    Text,
}

#[derive(Clone, Copy)]
struct Field {
    id: u32,
    name: &'static str,
    ty: Type,
}

const fn field(id: u32, name: &'static str, ty: Type) -> Field {
    Field { id, name, ty }
}

/// Only changes that keep every old value exact are allowed.
fn widen(cell: &Cell, ty: Type) -> Option<Cell> {
    match (cell, ty) {
        (Cell::Null, _) => Some(Cell::Null),
        (Cell::Int(v), Type::Long) => Some(Cell::Long((*v).into())),
        (Cell::Int(_), Type::Int)
        | (Cell::Long(_), Type::Long)
        | (Cell::Double(_), Type::Double)
        | (Cell::Text(_), Type::Text) => Some(cell.clone()),
        _ => None,
    }
}

/// Build one output row in table order. A column the file lacks reads as null.
fn project(
    file: &[Field],
    row: &[Cell],
    table: &[Field],
    same: fn(&Field, &Field) -> bool,
) -> Vec<Cell> {
    table
        .iter()
        .map(|want| {
            let at = file.iter().position(|have| same(have, want));
            at.and_then(|i| widen(&row[i], want.ty))
                .unwrap_or(Cell::Null)
        })
        .collect()
}

const FILE: [Field; 4] = [
    field(1, "id", Type::Long),
    field(2, "price", Type::Double),
    field(3, "note", Type::Text),
    field(4, "units", Type::Int),
];
const TABLE: [Field; 4] = [
    field(4, "units", Type::Long),
    field(1, "id", Type::Long),
    field(2, "amount", Type::Double),
    field(5, "note", Type::Text),
];

fn old_row() -> Vec<Cell> {
    vec![
        Cell::Long(1),
        Cell::Double(9.5),
        Cell::Text("gift"),
        Cell::Int(1),
    ]
}

fn main() {
    println!(
        "by ID   {:?}",
        project(&FILE, &old_row(), &TABLE, |a, b| a.id == b.id)
    );
    println!(
        "by name {:?}",
        project(&FILE, &old_row(), &TABLE, |a, b| a.name == b.name)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_keep_renamed_values_and_hide_dropped_ones() {
        let by_id = project(&FILE, &old_row(), &TABLE, |a, b| a.id == b.id);
        assert_eq!(
            by_id,
            [Cell::Long(1), Cell::Long(1), Cell::Double(9.5), Cell::Null]
        );
        let by_name = project(&FILE, &old_row(), &TABLE, |a, b| a.name == b.name);
        assert_eq!(
            by_name,
            [Cell::Long(1), Cell::Long(1), Cell::Null, Cell::Text("gift")]
        );
    }
}
