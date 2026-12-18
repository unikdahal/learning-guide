//! Article: "Parquet nested data: repetition and definition levels" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example rebuild

/// Arrow buffers for a nullable list of nullable elements, rebuilt from (R, D) with max_def 3.
#[derive(Debug, PartialEq)]
struct ListBuffers {
    offsets: Vec<i32>,
    list_valid: Vec<bool>,
    item_valid: Vec<bool>,
}

fn rebuild(rep: &[i16], def: &[i16]) -> ListBuffers {
    let mut b = ListBuffers {
        offsets: vec![0],
        list_valid: vec![],
        item_valid: vec![],
    };
    for (&r, &d) in rep.iter().zip(def) {
        if r == 0 {
            // A new record: its list starts where the previous one ended.
            b.offsets.push(*b.offsets.last().unwrap());
            b.list_valid.push(d >= 1);
        }
        if d >= 2 {
            // An element exists: extend the current list.
            *b.offsets.last_mut().unwrap() += 1;
            b.item_valid.push(d == 3);
        }
    }
    b
}

fn main() {
    // The tags column's levels, as read from the file.
    let rep = [0, 1, 0, 0, 0];
    let def = [3, 3, 2, 1, 0];
    let b = rebuild(&rep, &def);
    assert_eq!(b.offsets, [0, 2, 3, 3, 3]);
    assert_eq!(b.list_valid, [true, true, true, false]);
    assert_eq!(b.item_valid, [true, true, false]);
    println!("{b:?}");
}
