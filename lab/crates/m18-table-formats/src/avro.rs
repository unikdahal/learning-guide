//! Just enough Avro to read Iceberg manifest lists and manifests.
//!
//! An Avro file is a header (magic, a metadata map holding the writer schema and codec, a sync
//! marker) followed by blocks of rows. Rows carry no field names or types, so the schema drives
//! every read.

use serde_json::{Map, Value, json};
use std::io::{Error, ErrorKind, Read, Result};

fn bad(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidData, message.into())
}

struct Cursor<'a> {
    bytes: &'a [u8],
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.bytes.len() {
            return Err(bad("truncated Avro data"));
        }
        let (head, tail) = self.bytes.split_at(n);
        self.bytes = tail;
        Ok(head)
    }

    /// Zigzag varint: small magnitudes, positive or negative, take one byte.
    fn long(&mut self) -> Result<i64> {
        let (mut raw, mut shift) = (0_u64, 0);
        loop {
            let byte = self.take(1)?[0];
            raw |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok((raw >> 1) as i64 ^ -((raw & 1) as i64));
            }
            shift += 7;
            if shift > 63 {
                return Err(bad("varint too long"));
            }
        }
    }

    fn block(&mut self) -> Result<&'a [u8]> {
        let n = usize::try_from(self.long()?).map_err(|_| bad("negative length"))?;
        self.take(n)
    }

    fn text(&mut self) -> Result<String> {
        String::from_utf8(self.block()?.to_vec()).map_err(|e| bad(e.to_string()))
    }

    /// Array and map items arrive in counted runs. A negative count is followed by a byte size.
    fn runs(&mut self, mut item: impl FnMut(&mut Self) -> Result<()>) -> Result<()> {
        loop {
            let mut count = self.long()?;
            if count == 0 {
                return Ok(());
            }
            if count < 0 {
                count = -count;
                self.long()?;
            }
            for _ in 0..count {
                item(self)?;
            }
        }
    }

    fn value(&mut self, schema: &Value) -> Result<Value> {
        // A union writes the index of the branch it chose, then the value.
        if let Some(branches) = schema.as_array() {
            let branch = usize::try_from(self.long()?).unwrap_or(usize::MAX);
            let chosen = branches
                .get(branch)
                .ok_or_else(|| bad("bad union branch"))?;
            return self.value(chosen);
        }
        let kind = schema.as_str().or_else(|| schema["type"].as_str());
        Ok(match kind {
            Some("null") => Value::Null,
            Some("boolean") => json!(self.take(1)?[0] == 1),
            Some("int" | "long") => json!(self.long()?),
            Some("float") => json!(f32::from_le_bytes(self.take(4)?.try_into().unwrap())),
            Some("double") => json!(f64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            Some("string") => json!(self.text()?),
            Some("bytes") => json!(self.block()?),
            Some("fixed") => json!(self.take(schema["size"].as_u64().unwrap_or(0) as usize)?),
            Some("record") => {
                let mut row = Map::new();
                for field in schema["fields"].as_array().into_iter().flatten() {
                    let name = field["name"].as_str().unwrap_or_default().to_owned();
                    row.insert(name, self.value(&field["type"])?);
                }
                Value::Object(row)
            }
            Some("array") => {
                let mut items = vec![];
                self.runs(|c| {
                    items.push(c.value(&schema["items"])?);
                    Ok(())
                })?;
                Value::Array(items)
            }
            Some("map") => {
                let mut items = Map::new();
                self.runs(|c| {
                    let key = c.text()?;
                    items.insert(key, c.value(&schema["values"])?);
                    Ok(())
                })?;
                Value::Object(items)
            }
            // `{"type": {"type": "record", ...}}` nests one level deeper.
            _ if schema["type"].is_object() || schema["type"].is_array() => {
                self.value(&schema["type"])?
            }
            _ => return Err(bad(format!("unsupported Avro type: {schema}"))),
        })
    }
}

/// Decode every row of an Avro container file. `bytes` values become arrays of numbers.
pub fn read(file: &[u8]) -> Result<Vec<Value>> {
    let mut cursor = Cursor { bytes: file };
    if cursor.take(4)? != b"Obj\x01" {
        return Err(bad("not an Avro file"));
    }
    let (mut schema, mut codec) = (Value::Null, String::from("null"));
    cursor.runs(|c| {
        let (key, value) = (c.text()?, c.block()?);
        match key.as_str() {
            "avro.schema" => schema = serde_json::from_slice(value)?,
            "avro.codec" => codec = String::from_utf8_lossy(value).into_owned(),
            _ => {}
        }
        Ok(())
    })?;
    let sync = cursor.take(16)?;
    let mut rows = vec![];
    while !cursor.bytes.is_empty() {
        let count = cursor.long()?;
        let packed = cursor.block()?;
        let mut plain = vec![];
        match codec.as_str() {
            "null" => plain.extend_from_slice(packed),
            "deflate" => {
                flate2::read::DeflateDecoder::new(packed).read_to_end(&mut plain)?;
            }
            other => return Err(bad(format!("unsupported codec {other}"))),
        }
        let mut block = Cursor { bytes: &plain };
        for _ in 0..count {
            rows.push(block.value(&schema)?);
        }
        if cursor.take(16)? != sync {
            return Err(bad("sync marker mismatch"));
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zigzag_varints_round_trip_the_edges() {
        for (bytes, want) in [
            (&[0x00][..], 0),
            (&[0x01], -1),
            (&[0x02], 1),
            (&[0x80, 0x01], 64),
        ] {
            assert_eq!(Cursor { bytes }.long().unwrap(), want);
        }
        assert!(Cursor { bytes: &[0x80] }.long().is_err());
    }

    #[test]
    fn rejects_files_that_are_not_avro() {
        assert!(read(b"PAR1....").is_err());
    }
}
