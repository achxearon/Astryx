//! Uncompressed NBT reader and writer (big endian, Java modified UTF-8).
//! Unknown fields are kept, so a file can be edited and written back.

use anyhow::{bail, Result};

const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    /// Element type id and the elements; an empty list keeps its type id.
    List(u8, Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List(..) => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Sets a field of a compound, replacing an existing one in place.
    pub fn set(&mut self, key: &str, value: Tag) {
        if let Tag::Compound(items) = self {
            match items.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => items.push((key.to_string(), value)),
            }
        }
    }
}

// ----- Java modified UTF-8 -------------------------------------------------

fn encode_mutf8(s: &str, out: &mut Vec<u8>) -> Result<()> {
    let mut bytes = Vec::with_capacity(s.len());
    for unit in s.encode_utf16() {
        match unit {
            0 => bytes.extend_from_slice(&[0xC0, 0x80]),
            1..=0x7F => bytes.push(unit as u8),
            0x80..=0x7FF => {
                bytes.push(0xC0 | (unit >> 6) as u8);
                bytes.push(0x80 | (unit & 0x3F) as u8);
            }
            _ => {
                bytes.push(0xE0 | (unit >> 12) as u8);
                bytes.push(0x80 | ((unit >> 6) & 0x3F) as u8);
                bytes.push(0x80 | (unit & 0x3F) as u8);
            }
        }
    }
    let len = u16::try_from(bytes.len()).map_err(|_| anyhow::anyhow!("string too long for NBT"))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes);
    Ok(())
}

fn decode_mutf8(bytes: &[u8]) -> Result<String> {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let cont = |j: usize| -> Result<u16> {
            match bytes.get(j) {
                Some(c) if c & 0xC0 == 0x80 => Ok(u16::from(c & 0x3F)),
                _ => bail!("invalid string in NBT"),
            }
        };
        if b & 0x80 == 0 {
            units.push(u16::from(b));
            i += 1;
        } else if b & 0xE0 == 0xC0 {
            units.push((u16::from(b & 0x1F) << 6) | cont(i + 1)?);
            i += 2;
        } else if b & 0xF0 == 0xE0 {
            units.push((u16::from(b & 0x0F) << 12) | (cont(i + 1)? << 6) | cont(i + 2)?);
            i += 3;
        } else {
            bail!("invalid string in NBT");
        }
    }
    Ok(String::from_utf16_lossy(&units))
}

// ----- Reader --------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        let Some(end) = end else { bail!("NBT data ends early") };
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("length checked"))
    }

    fn len(&mut self, element_size: usize) -> Result<usize> {
        let n = i32::from_be_bytes(self.array()?);
        let n = usize::try_from(n).map_err(|_| anyhow::anyhow!("negative length in NBT"))?;
        // The elements must fit in what is left of the data.
        if n.saturating_mul(element_size) > self.data.len() - self.pos {
            bail!("NBT length is larger than the data");
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String> {
        let n = usize::from(u16::from_be_bytes(self.array()?));
        decode_mutf8(self.take(n)?)
    }

    fn payload(&mut self, id: u8, depth: usize) -> Result<Tag> {
        if depth > MAX_DEPTH {
            bail!("NBT is nested too deeply");
        }
        Ok(match id {
            1 => Tag::Byte(i8::from_be_bytes(self.array()?)),
            2 => Tag::Short(i16::from_be_bytes(self.array()?)),
            3 => Tag::Int(i32::from_be_bytes(self.array()?)),
            4 => Tag::Long(i64::from_be_bytes(self.array()?)),
            5 => Tag::Float(f32::from_be_bytes(self.array()?)),
            6 => Tag::Double(f64::from_be_bytes(self.array()?)),
            7 => {
                let n = self.len(1)?;
                Tag::ByteArray(self.take(n)?.iter().map(|&b| b as i8).collect())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let element = self.u8()?;
                let min = match element {
                    0 => 0,
                    1 => 1,
                    2 => 2,
                    3 | 5 | 7 | 11 => 4,
                    4 | 6 | 12 => 8,
                    8 => 2,
                    _ => 1,
                };
                let n = self.len(min)?;
                if element == 0 && n > 0 {
                    bail!("NBT list has no element type");
                }
                let mut items = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    items.push(self.payload(element, depth + 1)?);
                }
                Tag::List(element, items)
            }
            10 => {
                let mut items = Vec::new();
                loop {
                    let child = self.u8()?;
                    if child == 0 {
                        break;
                    }
                    let name = self.string()?;
                    items.push((name, self.payload(child, depth + 1)?));
                }
                Tag::Compound(items)
            }
            11 => {
                let n = self.len(4)?;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(i32::from_be_bytes(self.array()?));
                }
                Tag::IntArray(v)
            }
            12 => {
                let n = self.len(8)?;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(i64::from_be_bytes(self.array()?));
                }
                Tag::LongArray(v)
            }
            _ => bail!("unknown NBT tag type {id}"),
        })
    }
}

/// Reads a file whose root is a named compound. Returns the root name and tag.
pub fn read(data: &[u8]) -> Result<(String, Tag)> {
    let mut r = Reader { data, pos: 0 };
    if r.u8()? != 10 {
        bail!("NBT root is not a compound");
    }
    let name = r.string()?;
    let tag = r.payload(10, 0)?;
    Ok((name, tag))
}

// ----- Writer --------------------------------------------------------------

fn write_len(out: &mut Vec<u8>, n: usize) -> Result<()> {
    let n = i32::try_from(n).map_err(|_| anyhow::anyhow!("NBT array too long"))?;
    out.extend_from_slice(&n.to_be_bytes());
    Ok(())
}

fn write_payload(tag: &Tag, out: &mut Vec<u8>, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        bail!("NBT is nested too deeply");
    }
    match tag {
        Tag::Byte(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::ByteArray(v) => {
            write_len(out, v.len())?;
            out.extend(v.iter().map(|&b| b as u8));
        }
        Tag::String(s) => encode_mutf8(s, out)?,
        Tag::List(element, items) => {
            let element = if items.is_empty() { *element } else { items[0].id() };
            if items.iter().any(|t| t.id() != element) {
                bail!("NBT list mixes tag types");
            }
            out.push(element);
            write_len(out, items.len())?;
            for item in items {
                write_payload(item, out, depth + 1)?;
            }
        }
        Tag::Compound(items) => {
            for (name, child) in items {
                out.push(child.id());
                encode_mutf8(name, out)?;
                write_payload(child, out, depth + 1)?;
            }
            out.push(0);
        }
        Tag::IntArray(v) => {
            write_len(out, v.len())?;
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            write_len(out, v.len())?;
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
    Ok(())
}

/// Writes a file whose root is a named compound.
pub fn write(name: &str, root: &Tag) -> Result<Vec<u8>> {
    if !matches!(root, Tag::Compound(_)) {
        bail!("NBT root must be a compound");
    }
    let mut out = vec![10];
    encode_mutf8(name, &mut out)?;
    write_payload(root, &mut out, 0)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Tag {
        Tag::Compound(vec![
            ("byte".into(), Tag::Byte(-3)),
            ("short".into(), Tag::Short(1234)),
            ("int".into(), Tag::Int(-70000)),
            ("long".into(), Tag::Long(1 << 40)),
            ("float".into(), Tag::Float(1.5)),
            ("double".into(), Tag::Double(-2.25)),
            ("bytes".into(), Tag::ByteArray(vec![1, -2, 3])),
            ("text".into(), Tag::String("héllo \u{0} 😀".into())),
            ("empty".into(), Tag::List(8, vec![])),
            (
                "list".into(),
                Tag::List(10, vec![Tag::Compound(vec![("a".into(), Tag::Int(1))]), Tag::Compound(vec![])]),
            ),
            ("ints".into(), Tag::IntArray(vec![1, 2, 3])),
            ("longs".into(), Tag::LongArray(vec![i64::MIN, i64::MAX])),
        ])
    }

    #[test]
    fn round_trips_every_type() {
        let bytes = write("", &sample()).unwrap();
        let (name, tag) = read(&bytes).unwrap();
        assert_eq!(name, "");
        assert_eq!(tag, sample());
    }

    #[test]
    fn nul_and_emoji_use_modified_utf8() {
        let mut out = Vec::new();
        encode_mutf8("\u{0}😀", &mut out).unwrap();
        // length, C0 80, then a surrogate pair as two 3-byte sequences.
        assert_eq!(&out[2..4], &[0xC0, 0x80]);
        assert_eq!(out.len(), 2 + 2 + 6);
        assert_eq!(decode_mutf8(&out[2..]).unwrap(), "\u{0}😀");
    }

    #[test]
    fn rejects_truncated_data() {
        let bytes = write("", &sample()).unwrap();
        for cut in [1, 5, bytes.len() / 2, bytes.len() - 1] {
            assert!(read(&bytes[..cut]).is_err());
        }
    }

    #[test]
    fn rejects_huge_lengths() {
        // Root compound with an int array that claims 2 billion elements.
        let mut data = vec![10, 0, 0, 11, 0, 1, b'a'];
        data.extend_from_slice(&i32::MAX.to_be_bytes());
        assert!(read(&data).is_err());
        let mut neg = vec![10, 0, 0, 7, 0, 1, b'a'];
        neg.extend_from_slice(&(-1i32).to_be_bytes());
        assert!(read(&neg).is_err());
    }

    #[test]
    fn rejects_deep_nesting() {
        let mut data = vec![10, 0, 0];
        for _ in 0..100 {
            data.extend_from_slice(&[10, 0, 1, b'a']);
        }
        data.extend(std::iter::repeat(0).take(101));
        assert!(read(&data).is_err());
    }

    #[test]
    fn rejects_non_compound_root_and_unknown_tag() {
        assert!(read(&[9, 0, 0]).is_err());
        assert!(read(&[10, 0, 0, 99, 0, 1, b'a', 0]).is_err());
    }

    #[test]
    fn set_replaces_and_adds_fields() {
        let mut tag = sample();
        tag.set("int", Tag::Int(5));
        tag.set("new", Tag::Byte(1));
        assert_eq!(tag.get("int"), Some(&Tag::Int(5)));
        assert_eq!(tag.get("new"), Some(&Tag::Byte(1)));
        assert!(tag.get("long").is_some());
    }
}
