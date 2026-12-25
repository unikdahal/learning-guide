//! Article: Deletion vectors. Encode and decode a deletion-vector-v1 blob from scratch.
//! Run from lab/: cargo run -p m18-table-formats --example vectors
use std::collections::BTreeMap;

const MAGIC: [u8; 4] = [0xD1, 0xD3, 0x39, 0x64];
/// Above this many values, 8 KB of plain bits is smaller than a list of 2-byte values.
const LIST_LIMIT: usize = 4096;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

/// Serialize sorted positions below 2^32 with list and bitmap containers (no run containers).
fn encode(positions: &[u32]) -> Vec<u8> {
    // Split each position: the high 16 bits pick a container, the low 16 go inside it.
    let mut containers: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
    for &p in positions {
        containers
            .entry((p >> 16) as u16)
            .or_default()
            .push(p as u16);
    }
    let mut body = MAGIC.to_vec();
    body.extend(1_u64.to_le_bytes()); // one 32-bit bitmap
    body.extend(0_u32.to_le_bytes()); // whose key, the high 32 bits, is 0
    let start = body.len();
    body.extend(12_346_u32.to_le_bytes()); // roaring cookie: no run containers
    body.extend((containers.len() as u32).to_le_bytes());
    for (key, values) in &containers {
        body.extend(key.to_le_bytes());
        body.extend((values.len() as u16 - 1).to_le_bytes());
    }
    let mut offset = body.len() - start + 4 * containers.len();
    for values in containers.values() {
        body.extend((offset as u32).to_le_bytes());
        offset += if values.len() > LIST_LIMIT {
            8192
        } else {
            2 * values.len()
        };
    }
    for values in containers.values() {
        if values.len() > LIST_LIMIT {
            let mut bits = [0_u8; 8192];
            for v in values {
                bits[usize::from(v >> 3)] |= 1 << (v & 7);
            }
            body.extend(bits);
        } else {
            body.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        }
    }
    // The frame is big-endian, the bitmap inside is little-endian.
    let mut blob = (body.len() as u32).to_be_bytes().to_vec();
    blob.extend(&body);
    blob.extend(crc32(&body).to_be_bytes());
    blob
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Read back what `encode` writes. Returns None for a damaged blob.
fn decode(blob: &[u8]) -> Option<Vec<u32>> {
    let length = u32::from_be_bytes(blob.get(..4)?.try_into().ok()?) as usize;
    let body = blob.get(4..4 + length)?;
    let stored = u32::from_be_bytes(blob.get(4 + length..8 + length)?.try_into().ok()?);
    if !body.starts_with(&MAGIC) || crc32(body) != stored {
        return None;
    }
    let bitmap = body.get(16..)?;
    if u32_at(bitmap, 0)? != 12_346 {
        return None; // run containers use another cookie
    }
    let count = u32_at(bitmap, 4)? as usize;
    let mut out = vec![];
    for i in 0..count {
        let high = u32::from(u16_at(bitmap, 8 + 4 * i)?) << 16;
        let size = usize::from(u16_at(bitmap, 10 + 4 * i)?) + 1;
        let at = u32_at(bitmap, 8 + 4 * count + 4 * i)? as usize;
        if size > LIST_LIMIT {
            let bits = bitmap.get(at..at + 8192)?;
            out.extend(
                (0..=u16::MAX)
                    .filter(|v| bits[usize::from(v >> 3)] >> (v & 7) & 1 == 1)
                    .map(|v| high | u32::from(v)),
            );
        } else {
            for j in 0..size {
                out.push(high | u32::from(u16_at(bitmap, at + 2 * j)?));
            }
        }
    }
    Some(out)
}

fn main() {
    let blob = encode(&[1, 3]);
    assert_eq!(decode(&blob), Some(vec![1, 3]));
    println!("rows 1 and 3: {} bytes", blob.len());
    println!(
        "{}",
        blob.iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    for step in [1000, 100, 10, 2] {
        let positions: Vec<u32> = (0..1_000_000).step_by(step).collect();
        println!(
            "every {step:>4}th row: {:>7} rows, {:>7} bytes",
            positions.len(),
            encode(&positions).len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blob pyroaring produced in recordings/vectors.txt, which PyIceberg and DuckDB read.
    #[test]
    fn matches_the_recorded_bytes() {
        let want = "00000024d1d3396401000000000000000000000\
                    03a3000000100000000000100100000000100030068 3497a9";
        let hex: String = encode(&[1, 3]).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, want.replace(char::is_whitespace, ""));
    }

    #[test]
    fn round_trips_both_container_kinds_and_detects_damage() {
        let mut positions: Vec<u32> = (0..10_000).collect(); // a bitmap container
        positions.extend([70_000, 200_000, 4_000_000_000]); // list containers
        let mut blob = encode(&positions);
        assert_eq!(decode(&blob).as_deref(), Some(&positions[..]));
        blob[40] ^= 1;
        assert_eq!(decode(&blob), None);
    }
}
