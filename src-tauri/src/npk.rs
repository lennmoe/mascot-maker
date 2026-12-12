use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use aes::cipher::{BlockCipherDecrypt, KeyInit};
use aes::Aes256;

struct Game {
    name: &'static str,
    key: [u8; 32],
    sjis: bool,
    version: u8,
}

const GAMES: [Game; 21] = [
    Game { name: "You and Me and Her (JAST)", key: [0xE7, 0xE8, 0xA5, 0xF9, 0x9B, 0xAF, 0x7C, 0x73, 0xAE, 0x6B, 0xDF, 0x3D, 0x8C, 0x90, 0x26, 0x2F, 0xF2, 0x50, 0x25, 0xA1, 0x2D, 0xB5, 0x39, 0xF9, 0xCF, 0xD6, 0xE8, 0xE5, 0x79, 0x75, 0xB7, 0x98], sjis: false, version: 3 },
    Game { name: "You and Me and Her (Steam)", key: [0xF8, 0x37, 0x0F, 0x24, 0xCA, 0x4E, 0x84, 0x4C, 0x6E, 0xEB, 0xF8, 0xB8, 0x60, 0x19, 0x5B, 0x6D, 0x72, 0x26, 0xB0, 0x7D, 0x20, 0x1F, 0x40, 0x31, 0x9C, 0xBC, 0x11, 0x1D, 0x96, 0xE1, 0xC1, 0x31], sjis: false, version: 3 },
    Game { name: "Tokyo Necro", key: [0x96, 0x2C, 0x5F, 0x3A, 0x78, 0x9C, 0x84, 0x37, 0xB7, 0x12, 0x12, 0xA1, 0x15, 0xD6, 0xCA, 0x9F, 0x9A, 0xE3, 0xFD, 0x21, 0x0F, 0xF6, 0xAF, 0x70, 0xA8, 0xA8, 0xF8, 0xBB, 0xFE, 0x5E, 0x8A, 0xF5], sjis: true, version: 2 },
    Game { name: "Minikui Mojika no Ko", key: [0xAA, 0x45, 0x60, 0xF7, 0x83, 0xF7, 0x8A, 0x90, 0x20, 0x5D, 0xC1, 0x4E, 0x54, 0x09, 0x67, 0x04, 0x09, 0xBC, 0x00, 0x46, 0x39, 0x17, 0x5A, 0xD9, 0xC0, 0xB3, 0xD2, 0x97, 0xDA, 0x2F, 0x38, 0x68], sjis: false, version: 2 },
    Game { name: "SoniComi (JAST)", key: [0x65, 0xAB, 0xB4, 0xA8, 0xCD, 0xE0, 0xC8, 0x10, 0xBB, 0x4A, 0x26, 0x72, 0x37, 0x54, 0xC3, 0xA7, 0xE4, 0x3D, 0xE9, 0xEA, 0x7F, 0x5B, 0xB8, 0x43, 0x50, 0x1D, 0x05, 0xAB, 0xCF, 0x08, 0xD9, 0xC1], sjis: true, version: 2 },
    Game { name: "The Song of Saya (Steam)", key: [0x76, 0x3A, 0x14, 0x33, 0x8B, 0x0D, 0xAC, 0x04, 0x0A, 0xCC, 0xFC, 0x13, 0x85, 0x1C, 0xFA, 0xCB, 0xB2, 0x0B, 0x00, 0x0B, 0x01, 0xF8, 0x68, 0x48, 0x6B, 0x46, 0x0F, 0x8C, 0x34, 0xD4, 0x2A, 0x96], sjis: true, version: 2 },
    Game { name: "The Song of Saya (Steam, 18+)", key: [0xD0, 0xB7, 0x1F, 0x3C, 0x4E, 0x24, 0xCE, 0xCF, 0xDD, 0xEE, 0xA9, 0x1D, 0x24, 0xB0, 0x40, 0x32, 0x29, 0xA3, 0xE5, 0x33, 0x0D, 0x29, 0x51, 0x82, 0x60, 0x51, 0xD6, 0xC9, 0x4A, 0xF5, 0xAF, 0x54], sjis: true, version: 2 },
    Game { name: "Kishin Houkou Demonbane", key: [0xBE, 0x28, 0x02, 0xAD, 0x5E, 0x91, 0xDD, 0x8E, 0x26, 0xEA, 0xD6, 0xB1, 0x61, 0xFE, 0xDB, 0x8A, 0x17, 0xE2, 0x36, 0x2F, 0x53, 0x33, 0x6D, 0x1B, 0x17, 0xD8, 0x0A, 0xE9, 0x55, 0xC0, 0x5A, 0xED], sjis: false, version: 2 },
    Game { name: "DRAMAtical Murder (JAST)", key: [0x0F, 0x82, 0x31, 0x9A, 0x9C, 0xF6, 0xFB, 0x30, 0x36, 0xAA, 0x9F, 0x7E, 0x60, 0x29, 0xF3, 0x31, 0xA0, 0xC0, 0xE1, 0x5B, 0x05, 0xDB, 0xC9, 0xC4, 0xB6, 0x10, 0x3B, 0xB9, 0xA2, 0x5F, 0xDC, 0x9C], sjis: false, version: 3 },
    Game { name: "DRAMAtical Murder (Steam)", key: [0x75, 0x93, 0xFC, 0x9B, 0xA5, 0xA4, 0x83, 0x19, 0x03, 0x18, 0x92, 0xBC, 0x1A, 0xB1, 0x72, 0x37, 0x05, 0x6A, 0xAA, 0x63, 0xBA, 0xD7, 0x9C, 0xD4, 0x46, 0xB1, 0xF0, 0x41, 0x55, 0xF8, 0x70, 0xEB], sjis: false, version: 3 },
    Game { name: "Full Metal Daemon Muramasa (JAST)", key: [0x51, 0x83, 0x1A, 0x9E, 0x69, 0xEF, 0xA8, 0x5E, 0xE6, 0xC5, 0x51, 0xC2, 0x08, 0xDB, 0x18, 0x04, 0xB4, 0x37, 0x50, 0x23, 0x56, 0xAE, 0x1F, 0x5E, 0x29, 0xB1, 0x28, 0x88, 0x40, 0x3E, 0x78, 0xA8], sjis: false, version: 3 },
    Game { name: "Slow Damage (JAST)", key: [0xFD, 0x78, 0x2F, 0xE4, 0xA9, 0x8F, 0xD6, 0xB1, 0x44, 0x8E, 0x29, 0xF5, 0xB2, 0xEA, 0x44, 0xE9, 0x6B, 0x12, 0x66, 0xE5, 0x06, 0x96, 0x69, 0x8B, 0x8F, 0x6F, 0xEC, 0xA8, 0x2D, 0x7F, 0xD2, 0xDC], sjis: false, version: 3 },
    Game { name: "Tokyo Necro (JAST)", key: [0x92, 0x0A, 0x2C, 0xBD, 0x4A, 0xF0, 0x19, 0xC9, 0x5F, 0x4E, 0x94, 0x2D, 0x05, 0xF9, 0x06, 0xC7, 0xA6, 0x81, 0x26, 0xCD, 0x85, 0x84, 0x6E, 0x5A, 0x66, 0x92, 0xC7, 0xCA, 0x04, 0x83, 0xD1, 0x85], sjis: false, version: 2 },
    Game { name: "sweet pool (JAST)", key: [0x08, 0xAC, 0xDE, 0xE7, 0x6D, 0x0F, 0xCB, 0x6A, 0x85, 0xAA, 0x92, 0xD2, 0xAC, 0x73, 0x91, 0x1F, 0xCA, 0x8E, 0x60, 0x64, 0x54, 0xF9, 0x18, 0x7D, 0x43, 0xAA, 0x95, 0xF2, 0x7A, 0x9E, 0xBF, 0xB8], sjis: false, version: 2 },
    Game { name: "sweet pool (Steam)", key: [0x98, 0x98, 0x52, 0x43, 0x5F, 0xF0, 0xCF, 0xDD, 0x84, 0x64, 0xB4, 0xC6, 0x2C, 0xB5, 0xBC, 0x7A, 0xE8, 0xCC, 0x7B, 0x22, 0x0E, 0x95, 0x2D, 0xEA, 0x48, 0x51, 0xE6, 0x49, 0x53, 0x60, 0xCE, 0x34], sjis: false, version: 2 },
    Game { name: "Togainu no Chi Lost Blood (JAST)", key: [0x6A, 0x93, 0x56, 0x69, 0x9D, 0x65, 0x1E, 0xEA, 0x2C, 0x8C, 0x82, 0xD6, 0xFD, 0xCC, 0x8E, 0x35, 0xF0, 0x81, 0x0A, 0xF8, 0x32, 0x4A, 0x6C, 0x49, 0x22, 0x25, 0xCA, 0x95, 0x7A, 0x8A, 0xE2, 0x2F], sjis: false, version: 2 },
    Game { name: "Togainu no Chi Lost Blood (Steam)", key: [0x18, 0x84, 0xB5, 0x91, 0xCE, 0x89, 0xE6, 0xAD, 0xF0, 0x9D, 0x76, 0x9E, 0x33, 0xE2, 0xA8, 0x89, 0x5C, 0x02, 0xAB, 0x5C, 0x3A, 0xFC, 0x8F, 0x7E, 0x70, 0xD8, 0x6F, 0xB0, 0x92, 0x36, 0xDC, 0x33], sjis: false, version: 2 },
    Game { name: "Togainu no Chi True Blood (Steam)", key: [0x25, 0x77, 0xBC, 0xFA, 0xD4, 0x00, 0xFB, 0x74, 0x25, 0xFA, 0x66, 0xC9, 0x8F, 0x97, 0x46, 0x3D, 0x44, 0xDF, 0x19, 0x85, 0x91, 0xD0, 0xF3, 0x8F, 0x9A, 0x97, 0x7A, 0x70, 0x89, 0xDF, 0x86, 0x42], sjis: false, version: 3 },
    Game { name: "Mojika: Truth Rears Its Ugly Head (Steam)", key: [0x0D, 0x34, 0xB8, 0x43, 0xD5, 0x80, 0x37, 0xF5, 0xC5, 0xDD, 0xA5, 0x21, 0x57, 0x3C, 0x8F, 0xF0, 0xFF, 0xBB, 0xE4, 0x05, 0x0C, 0x2A, 0x6C, 0xF1, 0x2F, 0x16, 0x38, 0x65, 0xDD, 0x12, 0x43, 0xB1], sjis: false, version: 3 },
    Game { name: "Jingai Makyou (Windows 10 edition)", key: [0x58, 0xAC, 0xA2, 0x11, 0xE8, 0xC4, 0xEE, 0xBA, 0x76, 0x5E, 0x19, 0xAF, 0x37, 0x1E, 0x34, 0xBB, 0x9D, 0x5B, 0x93, 0x96, 0x1E, 0x80, 0x48, 0x8D, 0x02, 0xFD, 0x56, 0x83, 0x70, 0x9B, 0x24, 0xE7], sjis: false, version: 2 },
    Game { name: "Phantom of Inferno (Steam)", key: [0x92, 0x91, 0x93, 0xCA, 0xED, 0xAC, 0x4D, 0x3D, 0xF2, 0x97, 0x48, 0x0B, 0xF5, 0xC3, 0xE7, 0x5C, 0x80, 0x77, 0x26, 0x85, 0x7A, 0x26, 0x6E, 0x47, 0x74, 0xDC, 0x19, 0x0C, 0x06, 0x3B, 0x46, 0xA9], sjis: false, version: 3 },
];

#[derive(Clone, Debug)]
pub struct Segment {
    offset: u64,
    stored: u32,
    real: u32,
    unpacked: u32,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    segments: Vec<Segment>,
}

pub struct Archive {
    pub game: &'static str,
    pub entries: Vec<Entry>,
    pub by_name: HashMap<String, usize>,
    key: [u8; 32],
    iv: [u8; 16],
    version: u8,
}

struct Header {
    version: u8,
    iv: [u8; 16],
    count: u32,
    table: u32,
}

fn header(file: &mut File) -> Option<Header> {
    let mut head = [0u8; 32];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut head).ok()?;
    let version = match &head[..4] {
        b"NPK3" => 3,
        b"NPK2" => 2,
        _ => return None,
    };
    let u32_at = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    Some(Header { version, iv: head[8..24].try_into().ok()?, count: u32_at(0x18), table: u32_at(0x1C) })
}

pub fn is_npk(path: &Path) -> bool {
    File::open(path).ok().and_then(|mut file| header(&mut file)).is_some()
}

fn decrypt(key: &[u8; 32], iv: &[u8; 16], data: &[u8]) -> Option<Vec<u8>> {
    if data.is_empty() || data.len() % 16 != 0 {
        return None;
    }
    let cipher = Aes256::new_from_slice(key).ok()?;
    let mut out = data.to_vec();
    let mut previous = *iv;
    for chunk in out.chunks_mut(16) {
        let saved: [u8; 16] = chunk.try_into().ok()?;
        let block: &mut aes::Block = chunk.try_into().ok()?;
        cipher.decrypt_block(block);
        for (byte, mask) in chunk.iter_mut().zip(previous) {
            *byte ^= mask;
        }
        previous = saved;
    }
    let pad = *out.last()? as usize;
    if pad == 0 || pad > 16 || out.len() < pad || !out[out.len() - pad..].iter().all(|&byte| byte as usize == pad) {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(out)
}

fn first_block_fits(key: &[u8; 32], iv: &[u8; 16], block: &[u8]) -> bool {
    let Ok(cipher) = Aes256::new_from_slice(key) else {
        return false;
    };
    let mut plain: [u8; 16] = match block.try_into() {
        Ok(plain) => plain,
        Err(_) => return false,
    };
    cipher.decrypt_block((&mut plain).into());
    for (byte, mask) in plain.iter_mut().zip(iv) {
        *byte ^= mask;
    }
    let length = u16::from_le_bytes([plain[1], plain[2]]) as usize;
    plain[0] <= 4 && (1..=1024).contains(&length) && plain[3..(3 + length).min(16)].iter().all(|&byte| byte >= 0x20 && byte != 0x7F)
}

fn parse(table: &[u8], sjis: bool) -> Option<Vec<Entry>> {
    let mut at = 0usize;
    let take = |at: &mut usize, count: usize| -> Option<&[u8]> {
        let slice = table.get(*at..*at + count)?;
        *at += count;
        Some(slice)
    };
    let u32_of = |bytes: &[u8]| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let mut entries = Vec::new();
    while at + 1 < table.len() {
        take(&mut at, 1)?;
        let length = u16::from_le_bytes(take(&mut at, 2)?.try_into().ok()?) as usize;
        let raw = take(&mut at, length)?;
        let name = if sjis { encoding_rs::SHIFT_JIS.decode(raw).0.into_owned() } else { String::from_utf8_lossy(raw).into_owned() };
        let size = u32_of(take(&mut at, 4)?) as u64;
        take(&mut at, 32)?;
        let count = u32_of(take(&mut at, 4)?) as usize;
        if count > 1 << 20 {
            return None;
        }
        let mut segments = Vec::with_capacity(count);
        for _ in 0..count {
            let raw = take(&mut at, 20)?;
            segments.push(Segment {
                offset: u64::from_le_bytes(raw[0..8].try_into().ok()?),
                stored: u32_of(&raw[8..12]),
                real: u32_of(&raw[12..16]),
                unpacked: u32_of(&raw[16..20]),
            });
        }
        entries.push(Entry { name: name.replace('\\', "/"), size, segments });
    }
    Some(entries)
}

pub fn open(path: &Path) -> Result<Archive, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let head = header(&mut file).ok_or("That isn't a Nitro+ NPK archive.")?;
    let mut table = vec![0u8; head.table as usize];
    file.read_exact(&mut table).map_err(|_| "That NPK archive is cut short.")?;
    let first = table.get(..16).ok_or("That NPK archive is empty.")?;
    for game in GAMES.iter().filter(|game| game.version == head.version) {
        if !first_block_fits(&game.key, &head.iv, first) {
            continue;
        }
        let Some(plain) = decrypt(&game.key, &head.iv, &table) else {
            continue;
        };
        let Some(entries) = parse(&plain, game.sjis) else {
            continue;
        };
        if entries.len() != head.count as usize {
            continue;
        }
        let by_name = entries.iter().enumerate().map(|(index, entry)| (entry.name.clone(), index)).collect();
        return Ok(Archive { game: game.name, entries, by_name, key: game.key, iv: head.iv, version: head.version });
    }
    Err("No known key fits this NPK archive.".into())
}

impl Archive {
    pub fn read(&self, path: &Path, name: &str) -> Result<Vec<u8>, String> {
        let entry = self.by_name.get(name).map(|&index| &self.entries[index]).ok_or("That file isn't in the archive.")?;
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity(entry.size as usize);
        for segment in &entry.segments {
            let mut stored = vec![0u8; segment.stored as usize];
            file.seek(SeekFrom::Start(segment.offset)).map_err(|e| e.to_string())?;
            file.read_exact(&mut stored).map_err(|_| "That NPK archive is cut short.")?;
            let mut plain = decrypt(&self.key, &self.iv, &stored).ok_or("That file won't decrypt.")?;
            plain.truncate(segment.real as usize);
            if segment.real < segment.unpacked {
                let mut unpacked = Vec::with_capacity(segment.unpacked as usize);
                let done = if self.version == 3 {
                    ruzstd::decoding::StreamingDecoder::new(&plain[..]).map_err(|e| e.to_string())?.read_to_end(&mut unpacked)
                } else {
                    flate2::read::DeflateDecoder::new(&plain[..]).read_to_end(&mut unpacked)
                };
                done.map_err(|_| "That file won't unpack.")?;
                out.extend_from_slice(&unpacked);
            } else {
                out.extend_from_slice(&plain);
            }
        }
        Ok(out)
    }

    pub fn extract(&self, path: &Path, name: &str, out: &Path) -> Result<(), String> {
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(out, self.read(path, name)?).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_files_that_are_not_npk() {
        let dir = std::env::temp_dir().join("mm-npk-test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("plain.bin");
        fs::write(&path, b"RPA-3.0 0000000000000000 00000000\n").unwrap();
        assert!(!is_npk(&path));
        assert!(open(&path).is_err());
    }

    #[test]
    fn decrypts_cbc_with_pkcs7() {
        let key = GAMES[10].key;
        let iv = [7u8; 16];
        let cipher = Aes256::new_from_slice(&key).unwrap();
        let plain = b"media/cg/test.png";
        let mut padded = plain.to_vec();
        let pad = 16 - padded.len() % 16;
        padded.extend(std::iter::repeat(pad as u8).take(pad));
        let mut previous = iv;
        for chunk in padded.chunks_mut(16) {
            for (byte, mask) in chunk.iter_mut().zip(previous) {
                *byte ^= mask;
            }
            let block: &mut aes::Block = chunk.try_into().unwrap();
            aes::cipher::BlockCipherEncrypt::encrypt_block(&cipher, block);
            previous = chunk.try_into().unwrap();
        }
        assert_eq!(decrypt(&key, &iv, &padded).unwrap(), plain);
    }
}

#[cfg(test)]
mod survey {
    use super::*;

    #[test]
    #[ignore]
    fn peek() {
        let path = std::env::var("MM_NPK").unwrap();
        let archive = open(Path::new(&path)).unwrap();
        let filter = std::env::var("MM_NPK_FILTER").unwrap_or_default();
        let mut shown = 0;
        for entry in archive.entries.iter().filter(|entry| entry.name.contains(&filter)) {
            if shown < std::env::var("MM_NPK_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(15) {
                println!("{} {}", entry.name, entry.size);
            }
            shown += 1;
        }
        println!("{shown} matching");
        if let Ok(name) = std::env::var("MM_NPK_DUMP") {
            let bytes = archive.read(Path::new(&path), &name).unwrap();
            let out = std::env::var("MM_NPK_OUT").unwrap();
            fs::write(&out, &bytes).unwrap();
            println!("dumped {} bytes {:02x?}", bytes.len(), &bytes[..bytes.len().min(64)]);
        }
    }
}
