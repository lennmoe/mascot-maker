use std::io::Read;

use serde_json::{json, Map, Value};

const MAX_DEPTH: usize = 256;

struct Psb<'a> {
    data: &'a [u8],
    names: Vec<String>,
    strings: Vec<u32>,
    strings_at: usize,
}

fn uint(data: &[u8], at: usize, size: usize) -> Result<u64, String> {
    let bytes = data.get(at..at.checked_add(size).ok_or("Bad offset.")?).ok_or("The PSB file ends early.")?;
    Ok(bytes.iter().rev().fold(0u64, |value, byte| (value << 8) | *byte as u64))
}

fn array(data: &[u8], at: usize) -> Result<(Vec<u64>, usize), String> {
    let kind = *data.get(at).ok_or("The PSB file ends early.")?;
    if !(0x0D..=0x14).contains(&kind) {
        return Err("A PSB array was expected.".into());
    }
    let width = (kind - 0x0C) as usize;
    let count = uint(data, at + 1, width)? as usize;
    let size = data.get(at + 1 + width).ok_or("The PSB file ends early.")?.wrapping_sub(0x0C) as usize;
    if size == 0 || size > 8 {
        return Err("A PSB array has a bad item size.".into());
    }
    let start = at + 2 + width;
    if count.checked_mul(size).and_then(|bytes| start.checked_add(bytes)).is_none_or(|end| end > data.len()) {
        return Err("A PSB array runs past the end.".into());
    }
    let items = (0..count).map(|index| uint(data, start + index * size, size)).collect::<Result<Vec<_>, _>>()?;
    Ok((items, start + count * size))
}

fn names(data: &[u8], at: usize) -> Result<Vec<String>, String> {
    let (charset, at) = array(data, at)?;
    let (tree, at) = array(data, at)?;
    let (indexes, _) = array(data, at)?;
    let mut names = Vec::with_capacity(indexes.len());
    for index in indexes {
        let mut bytes = Vec::new();
        let mut node = *tree.get(index as usize).ok_or("Bad PSB name.")?;
        let mut steps = 0;
        while node != 0 {
            let code = *tree.get(node as usize).ok_or("Bad PSB name.")?;
            let base = *charset.get(code as usize).ok_or("Bad PSB name.")?;
            bytes.push(node.wrapping_sub(base) as u8);
            node = code;
            steps += 1;
            if steps > 4096 {
                return Err("Bad PSB name.".into());
            }
        }
        bytes.reverse();
        names.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    Ok(names)
}

impl Psb<'_> {
    fn string(&self, index: u64) -> Result<Value, String> {
        let offset = *self.strings.get(index as usize).ok_or("Bad PSB string.")? as usize;
        let start = self.strings_at + offset;
        let rest = self.data.get(start..).ok_or("Bad PSB string.")?;
        let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
        Ok(Value::String(String::from_utf8_lossy(&rest[..end]).into_owned()))
    }

    fn value(&self, at: usize, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("The PSB file nests too deep.".into());
        }
        let data = self.data;
        let kind = *data.get(at).ok_or("The PSB file ends early.")?;
        Ok(match kind {
            0x00 | 0x01 => Value::Null,
            0x02 => Value::Bool(false),
            0x03 => Value::Bool(true),
            0x04 => json!(0),
            0x05..=0x0C => {
                let size = (kind - 0x04) as usize;
                let raw = uint(data, at + 1, size)?;
                let shift = 64 - 8 * size as u32;
                json!(if shift == 0 { raw as i64 } else { ((raw << shift) as i64) >> shift })
            }
            0x0D..=0x14 => json!(array(data, at)?.0),
            0x15..=0x18 => self.string(uint(data, at + 1, (kind - 0x14) as usize)?)?,
            0x19..=0x1C => json!({ "resource": uint(data, at + 1, (kind - 0x18) as usize)? }),
            0x1D => json!(0.0),
            0x1E => {
                let bits = uint(data, at + 1, 4)? as u32;
                json!(f32::from_bits(bits) as f64)
            }
            0x1F => json!(f64::from_bits(uint(data, at + 1, 8)?)),
            0x20 => {
                let (offsets, base) = array(data, at + 1)?;
                Value::Array(offsets.iter().map(|offset| self.value(base + *offset as usize, depth + 1)).collect::<Result<_, _>>()?)
            }
            0x21 => {
                let (keys, next) = array(data, at + 1)?;
                let (offsets, base) = array(data, next)?;
                let mut map = Map::new();
                for (key, offset) in keys.iter().zip(offsets.iter()) {
                    let name = self.names.get(*key as usize).cloned().unwrap_or_default();
                    map.insert(name, self.value(base + *offset as usize, depth + 1)?);
                }
                Value::Object(map)
            }
            0x22..=0x25 => json!({ "extra": uint(data, at + 1, (kind - 0x21) as usize)? }),
            _ => return Err(format!("Unknown PSB value type 0x{kind:02x}.")),
        })
    }
}

pub fn is_psb(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PSB\0") || bytes.starts_with(b"mdf\0")
}

pub fn load(bytes: &[u8]) -> Result<Value, String> {
    let unpacked;
    let data = if let Some(rest) = bytes.strip_prefix(b"mdf\0") {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(rest.get(4..).ok_or("The MDF file ends early.")?)
            .read_to_end(&mut out)
            .map_err(|_| "The MDF file won't unpack.")?;
        unpacked = out;
        &unpacked[..]
    } else {
        bytes
    };
    if !data.starts_with(b"PSB\0") {
        return Err("That isn't a PSB file.".into());
    }
    if uint(data, 6, 2)? != 0 {
        return Err("That PSB file is encrypted.".into());
    }
    let offset = |index: usize| uint(data, 8 + index * 4, 4).map(|value| value as usize);
    let (names_at, strings_at, strings_data, root) = (offset(1)?, offset(2)?, offset(3)?, offset(7)?);
    let strings = array(data, strings_at)?.0.into_iter().map(|value| value as u32).collect();
    let psb = Psb { data, names: names(data, names_at)?, strings, strings_at: strings_data };
    psb.value(root, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arr(items: &[u64]) -> Vec<u8> {
        let mut out = vec![0x0D, items.len() as u8, 0x0D];
        out.extend(items.iter().map(|item| *item as u8));
        out
    }

    #[test]
    fn reads_an_object_with_a_string() {
        let charset = arr(&[1]);
        let mut nodes = vec![0u64; 100];
        nodes[99] = 98;
        let tree = arr(&nodes);
        let indexes = arr(&[99]);
        let mut names = Vec::new();
        names.extend(charset);
        names.extend(tree);
        names.extend(indexes);
        let strings = arr(&[0]);
        let strings_data = b"hi\0".to_vec();
        let root = [vec![0x21], arr(&[0]), arr(&[0]), vec![0x15, 0]].concat();
        let header_len = 4 + 2 + 2 + 4 * 9;
        let names_at = header_len;
        let strings_at = names_at + names.len();
        let data_at = strings_at + strings.len();
        let root_at = data_at + strings_data.len();
        let mut file = b"PSB\0".to_vec();
        file.extend(3u16.to_le_bytes());
        file.extend(0u16.to_le_bytes());
        for value in [header_len, names_at, strings_at, data_at, root_at, root_at, root_at, root_at, 0] {
            file.extend((value as u32).to_le_bytes());
        }
        file.extend(names);
        file.extend(strings);
        file.extend(strings_data);
        file.extend(root);
        let value = load(&file).unwrap();
        assert_eq!(value.as_object().unwrap().values().next().unwrap(), "hi");
    }
}
