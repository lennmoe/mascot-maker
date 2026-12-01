use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::pickle::{self, Value};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub offset: u64,
    pub length: u64,
    pub prefix: Vec<u8>,
}

pub fn is_rpa(path: &Path) -> bool {
    let mut head = [0u8; 8];
    File::open(path).and_then(|mut file| file.read_exact(&mut head)).is_ok() && (head.starts_with(b"RPA-3.") || head.starts_with(b"RPA-2."))
}

fn hex(text: &str) -> Result<u64, String> {
    u64::from_str_radix(text, 16).map_err(|_| "That Ren'Py archive's header is damaged.".to_string())
}

pub fn index(path: &Path) -> Result<Vec<Entry>, String> {
    let mut reader = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let mut header = String::new();
    reader.read_line(&mut header).map_err(|e| e.to_string())?;
    let parts: Vec<&str> = header.split_whitespace().collect();
    let (offset, key) = match parts.first().copied() {
        Some("RPA-2.0") => (hex(parts.get(1).ok_or("Bad header.")?)?, 0),
        Some("RPA-3.0") => (hex(parts.get(1).ok_or("Bad header.")?)?, parts[2..].iter().try_fold(0, |key, part| hex(part).map(|part| key ^ part))?),
        Some("RPA-3.2") => (hex(parts.get(1).ok_or("Bad header.")?)?, parts.get(3..).unwrap_or_default().iter().try_fold(0, |key, part| hex(part).map(|part| key ^ part))?),
        _ => return Err("That isn't a Ren'Py archive this app knows.".into()),
    };
    reader.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut packed = Vec::new();
    reader.read_to_end(&mut packed).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&packed[..]).read_to_end(&mut raw).map_err(|_| "That Ren'Py archive's index won't unpack.")?;
    let index = pickle::load(&raw)?;
    let key = key as i64;
    let mut entries = Vec::new();
    for (name, pieces) in index.pairs() {
        let Some(name) = name.str() else {
            continue;
        };
        let Some(piece) = pieces.items().into_iter().next() else {
            continue;
        };
        let fields = piece.items();
        let (Some(offset), Some(length)) = (fields.first().and_then(Value::int), fields.get(1).and_then(Value::int)) else {
            continue;
        };
        let prefix = match fields.get(2) {
            Some(Value::Bytes(bytes)) => bytes.to_vec(),
            Some(Value::Str(text)) => text.chars().map(|c| c as u32 as u8).collect(),
            _ => Vec::new(),
        };
        entries.push(Entry { name: name.to_string(), offset: (offset ^ key) as u64, length: (length ^ key) as u64, prefix });
    }
    if overlaps(&entries, false) > overlaps(&entries, true) {
        for entry in &mut entries {
            std::mem::swap(&mut entry.offset, &mut entry.length);
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

fn overlaps(entries: &[Entry], swapped: bool) -> usize {
    let mut spans: Vec<(u64, u64)> = entries
        .iter()
        .map(|entry| if swapped { (entry.length, entry.offset) } else { (entry.offset, entry.length) })
        .map(|(offset, length)| (offset, offset.saturating_add(length)))
        .collect();
    spans.sort();
    spans.windows(2).filter(|pair| pair[1].0 < pair[0].1).count()
}

pub fn read(path: &Path, entry: &Entry) -> Result<Vec<u8>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let body = entry.length.saturating_sub(entry.prefix.len() as u64);
    file.seek(SeekFrom::Start(entry.offset)).map_err(|e| e.to_string())?;
    let mut bytes = entry.prefix.clone();
    file.take(body).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn extract(path: &Path, entry: &Entry, out: &Path) -> Result<(), String> {
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(out, read(path, entry)?).map_err(|e| e.to_string())
}
