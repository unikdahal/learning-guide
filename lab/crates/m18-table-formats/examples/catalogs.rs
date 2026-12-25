//! Article: Catalogs. Check a commit's requirements the way a REST catalog does.
//! Run from lab/: cargo run -p m18-table-formats --example catalogs

#[derive(Clone, Debug, PartialEq)]
struct Table {
    uuid: &'static str,
    main: Option<u64>,
    schema_id: u32,
    columns: Vec<&'static str>,
}

/// What the client needs to be true. It says nothing about parts it does not depend on.
#[derive(Clone, Copy)]
enum Requirement {
    Uuid(&'static str),
    MainIs(Option<u64>),
    SchemaIs(u32),
}

#[derive(Clone, Copy)]
enum Update {
    SetMain(u64),
    AddColumn(&'static str),
}

/// All requirements hold and every update applies, or nothing changes (HTTP 409).
fn commit(
    table: &mut Table,
    requirements: &[Requirement],
    updates: &[Update],
) -> Result<(), &'static str> {
    for requirement in requirements {
        match *requirement {
            Requirement::Uuid(uuid) if uuid != table.uuid => return Err("409: another table"),
            Requirement::MainIs(id) if id != table.main => return Err("409: main has moved"),
            Requirement::SchemaIs(id) if id != table.schema_id => {
                return Err("409: schema has changed");
            }
            _ => {}
        }
    }
    for update in updates {
        match *update {
            Update::SetMain(id) => table.main = Some(id),
            Update::AddColumn(name) => {
                table.columns.push(name);
                table.schema_id += 1;
            }
        }
    }
    Ok(())
}

fn orders() -> Table {
    Table {
        uuid: "orders-1",
        main: Some(1),
        schema_id: 0,
        columns: vec!["id", "amount"],
    }
}

fn main() {
    use Requirement::{MainIs, SchemaIs, Uuid};
    let mut table = orders();
    let mut send = |what: &str, r: &[Requirement], u: &[Update]| {
        println!("{what:<30}{:?}", commit(&mut table, r, u));
    };
    send(
        "append, based on 1",
        &[Uuid("orders-1"), MainIs(Some(1))],
        &[Update::SetMain(2)],
    );
    send(
        "append, still based on 1",
        &[Uuid("orders-1"), MainIs(Some(1))],
        &[Update::SetMain(3)],
    );
    send(
        "add a column, based on 1",
        &[Uuid("orders-1"), SchemaIs(0)],
        &[Update::AddColumn("city")],
    );
    send(
        "append, rebased on 2",
        &[Uuid("orders-1"), MainIs(Some(2))],
        &[Update::SetMain(3)],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_requirement_changes_nothing() {
        let mut table = orders();
        let updates = [Update::AddColumn("city"), Update::SetMain(9)];
        let requirements = [Requirement::Uuid("orders-1"), Requirement::MainIs(None)];
        assert!(commit(&mut table, &requirements, &updates).is_err());
        assert_eq!(table, orders());
        // A schema change does not depend on where main points.
        assert!(commit(&mut table, &[Requirement::SchemaIs(0)], &updates[..1]).is_ok());
        assert_eq!((table.main, table.schema_id), (Some(1), 1));
    }
}
