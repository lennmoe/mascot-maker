use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::garbro::Bridge;
use crate::{npk, rpa, text};

pub const IMAGE_EXTS: [&str; 12] = ["png", "jpg", "jpeg", "bmp", "webp", "gif", "tlg", "tlg5", "tlg6", "tga", "pna", "dds"];
pub const AUDIO_EXTS: [&str; 7] = ["ogg", "wav", "mp3", "opus", "m4a", "flac", "at3"];
pub const SCRIPT_EXTS: [&str; 21] = [
    "ks", "txt", "scn", "ast", "s", "sc", "tjs", "nut", "json", "lua", "scr", "csv", "sce", "org", "ss", "mes", "ws2", "isf", "rpy",
    "rpyc", "ps3",
];
const NATIVE_AUDIO: [&str; 5] = ["ogg", "mp3", "wav", "opus", "flac"];
const SKIP_EXTS: [&str; 24] = [
    "exe", "dll", "ini", "url", "ico", "lnk", "log", "cfg", "html", "htm", "pdf", "md", "mp4", "wmv", "avi", "mpg", "webm",
    "mkv", "ttf", "otf", "ttc", "sav", "save", "rpyb",
];
const SIGNED_EXTS: [&str; 10] = ["png", "jpg", "jpeg", "ogg", "opus", "tlg", "webp", "bmp", "scn", "pimg"];
const SIGNATURES: [&[u8]; 8] = [b"\x89PNG", b"\xFF\xD8\xFF", b"OggS", b"TLG", b"RIFF", b"BM", b"PSB\0", b"mdf\0"];
const MAX_FILES: usize = 20_000;
const MAX_ARCHIVES: usize = 400;
const MAX_DEPTH: usize = 5;
const PREVIEW_TEXT: usize = 400_000;

#[derive(Default)]
pub struct Engine {
    bridge: Option<Bridge>,
    generation: u64,
    open: HashMap<String, Opened>,
    rpa: HashMap<String, HashMap<String, rpa::Entry>>,
    npk: HashMap<String, npk::Archive>,
}

struct Opened {
    arc: i64,
    generation: u64,
    scheme: Option<String>,
}

pub enum Outcome {
    Ready(Value, Option<String>),
    Locked(Vec<Value>),
    Unknown,
}

fn signed_ok(bytes: &[u8]) -> bool {
    SIGNATURES.iter().any(|signature| bytes.starts_with(signature))
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn kind_of(name: &str, garbro_type: &str) -> &'static str {
    let ext = ext_of(name);
    match garbro_type {
        "image" => return "image",
        "audio" => return "audio",
        "archive" => return "archive",
        "script" => return "script",
        _ => {}
    }
    if IMAGE_EXTS.contains(&ext.as_str()) {
        "image"
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        "audio"
    } else if SCRIPT_EXTS.contains(&ext.as_str()) {
        "script"
    } else {
        "other"
    }
}

fn key(parts: &[&str]) -> String {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

impl Engine {
    fn bridge(&mut self, data: &Path) -> Result<&mut Bridge, String> {
        let alive = self.bridge.as_mut().is_some_and(Bridge::alive);
        if !alive {
            self.bridge = None;
            self.bridge = Some(Bridge::start(data)?);
            self.generation += 1;
        }
        Ok(self.bridge.as_mut().unwrap())
    }

    pub fn call(&mut self, data: &Path, request: Value) -> Result<Value, String> {
        let result = self.bridge(data)?.call(request);
        if result.is_err() && !self.bridge.as_mut().is_some_and(Bridge::alive) {
            self.bridge = None;
        }
        result
    }

    fn open_raw(&mut self, data: &Path, path: &str, scheme: Option<&str>) -> Result<Value, String> {
        self.call(data, json!({ "cmd": "open", "path": path, "scheme": scheme }))
    }

    fn remember(&mut self, path: &str, reply: &Value, scheme: Option<String>) {
        if let Some(arc) = reply["arc"].as_i64() {
            if let Some(old) = self.open.insert(path.to_string(), Opened { arc, generation: self.generation, scheme }) {
                if old.generation == self.generation && old.arc != arc {
                    let _ = self.bridge.as_mut().map(|bridge| bridge.call(json!({ "cmd": "close", "arc": old.arc })));
                }
            }
        }
    }

    pub fn open(&mut self, data: &Path, path: &str, scheme: Option<&str>, check: bool) -> Result<Outcome, String> {
        let reply = self.open_raw(data, path, scheme)?;
        if reply["unknown"].as_bool() == Some(true) {
            return Ok(Outcome::Unknown);
        }
        if reply["need"].is_string() {
            let choices: Vec<Value> = reply["choices"].as_array().cloned().unwrap_or_default();
            let Some(plain) = choices.first().and_then(Value::as_str).map(str::to_string) else {
                return Ok(Outcome::Locked(choices));
            };
            let second = self.open_raw(data, path, Some(&plain))?;
            if second["arc"].is_i64() && (!check || self.readable(data, path, &second)) {
                self.remember(path, &second, Some(plain.clone()));
                return Ok(Outcome::Ready(second, Some(plain)));
            }
            if let Some(arc) = second["arc"].as_i64() {
                let _ = self.call(data, json!({ "cmd": "close", "arc": arc }));
            }
            return Ok(Outcome::Locked(choices));
        }
        if scheme.is_some() && check && !self.readable(data, path, &reply) {
            if let Some(arc) = reply["arc"].as_i64() {
                let _ = self.call(data, json!({ "cmd": "close", "arc": arc }));
            }
            return Ok(Outcome::Locked(Vec::new()));
        }
        self.remember(path, &reply, scheme.map(str::to_string));
        Ok(Outcome::Ready(reply, scheme.map(str::to_string)))
    }

    fn readable(&mut self, data: &Path, path: &str, reply: &Value) -> bool {
        let Some(arc) = reply["arc"].as_i64() else {
            return false;
        };
        let entries = reply["entries"].as_array().cloned().unwrap_or_default();
        let named = |entry: &Value| entry[0].as_str().unwrap_or_default().to_string();
        let smallest = |wanted: &dyn Fn(&str, &str) -> bool| {
            entries
                .iter()
                .filter(|entry| entry[1].as_u64().unwrap_or(0) > 0)
                .filter(|entry| wanted(&named(entry), entry[2].as_str().unwrap_or_default()))
                .min_by_key(|entry| entry[1].as_u64().unwrap_or(u64::MAX))
                .map(named)
        };
        let image = smallest(&|name, kind| kind_of(name, kind) == "image");
        let audio = smallest(&|name, kind| kind_of(name, kind) == "audio");
        let script = smallest(&|name, _| ["ks", "txt", "tjs", "csv"].contains(&ext_of(name).as_str()));
        let signed = smallest(&|name, _| SIGNED_EXTS.contains(&ext_of(name).as_str()));
        let probe = data.join("cache").join("probe");
        let out = probe.join(key(&[path, "probe"]));
        let mut ok = true;
        if let Some(entry) = signed {
            ok &= self
                .call(data, json!({ "cmd": "raw", "arc": arc, "entry": entry, "out": out.with_extension("sig") }))
                .ok()
                .and_then(|_| fs::read(out.with_extension("sig")).ok())
                .is_some_and(|bytes| signed_ok(&bytes));
        }
        if let (true, Some(entry)) = (ok, image) {
            ok &= self.call(data, json!({ "cmd": "image", "arc": arc, "entry": entry, "out": out.with_extension("png") })).is_ok();
        }
        if let (true, Some(entry)) = (ok, audio) {
            ok &= self.call(data, json!({ "cmd": "audio", "arc": arc, "entry": entry, "out": out })).is_ok();
        }
        if let (true, Some(entry)) = (ok, script) {
            ok &= self
                .call(data, json!({ "cmd": "raw", "arc": arc, "entry": entry, "out": out.with_extension("bin") }))
                .ok()
                .and_then(|_| fs::read(out.with_extension("bin")).ok())
                .is_some_and(|bytes| text::decode(&bytes).is_some());
        }
        let _ = fs::remove_dir_all(&probe);
        ok
    }

    fn arc_for(&mut self, data: &Path, path: &str) -> Result<i64, String> {
        self.bridge(data)?;
        if let Some(opened) = self.open.get(path) {
            if opened.generation == self.generation {
                return Ok(opened.arc);
            }
        }
        let scheme = self.open.get(path).and_then(|opened| opened.scheme.clone());
        match self.open(data, path, scheme.as_deref(), false)? {
            Outcome::Ready(reply, _) => reply["arc"].as_i64().ok_or_else(|| "That archive won't open.".into()),
            _ => Err("That archive won't open anymore.".into()),
        }
    }

    fn rpa_index(&mut self, source: &str) -> Result<&HashMap<String, rpa::Entry>, String> {
        if !self.rpa.contains_key(source) {
            let entries = rpa::index(Path::new(source))?;
            self.rpa.insert(source.to_string(), entries.into_iter().map(|entry| (entry.name.clone(), entry)).collect());
        }
        Ok(&self.rpa[source])
    }

    fn npk_index(&mut self, source: &str) -> Result<&npk::Archive, String> {
        if !self.npk.contains_key(source) {
            let archive = npk::open(Path::new(source))?;
            self.npk.insert(source.to_string(), archive);
        }
        Ok(&self.npk[source])
    }

    pub fn target(&mut self, data: &Path, source: &str, entry: &str) -> Result<Value, String> {
        if self.npk.contains_key(source) {
            let ext = ext_of(entry);
            let out = cache_dir(data).join("npk").join(format!("{}.{}", key(&[source, entry, "npk"]), if ext.is_empty() { "bin" } else { &ext }));
            if !out.exists() {
                self.npk_index(source)?.extract(Path::new(source), entry, &out)?;
            }
            return Ok(json!({ "file": out, "unpacked": true }));
        }
        if self.rpa.contains_key(source) || rpa::is_rpa(Path::new(source)) {
            let found = self.rpa_index(source)?.get(entry).cloned().ok_or("That file isn't in the archive.")?;
            let ext = ext_of(entry);
            let out = cache_dir(data).join("rpa").join(format!("{}.{}", key(&[source, entry, "rpa"]), if ext.is_empty() { "bin" } else { &ext }));
            if !out.exists() {
                rpa::extract(Path::new(source), &found, &out)?;
            }
            return Ok(json!({ "file": out, "unpacked": true }));
        }
        let folder = Path::new(source);
        if folder.is_dir() {
            let file = folder.join(entry);
            if !file.starts_with(folder) || entry.contains("..") {
                return Err("That file is outside the game folder.".into());
            }
            return Ok(json!({ "file": file }));
        }
        Ok(json!({ "arc": self.arc_for(data, source)?, "entry": entry }))
    }
}

fn entries_of(reply: &Value) -> Vec<Value> {
    reply["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let name = entry[0].as_str().unwrap_or_default();
            json!([name, entry[1].as_u64().unwrap_or(0), kind_of(name, entry[2].as_str().unwrap_or_default())])
        })
        .collect()
}

fn walk(root: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        let mut items: Vec<_> = read.flatten().collect();
        items.sort_by_key(|item| item.file_name());
        for item in items {
            let Ok(meta) = item.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((item.path(), depth + 1));
                }
            } else if found.len() < MAX_FILES {
                found.push((item.path(), meta.len()));
            }
        }
    }
    found.sort();
    found
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn source_of(root: &Path, path: &Path, reply: &Value, scheme: Option<String>) -> Value {
    json!({
        "path": path,
        "name": relative(root, path),
        "kind": "archive",
        "format": reply["format"],
        "scheme": scheme,
        "entries": entries_of(reply),
    })
}

fn sniff(path: &Path) -> Option<&'static str> {
    let mut head = [0u8; 32];
    let read = fs::File::open(path).and_then(|mut file| std::io::Read::read(&mut file, &mut head)).ok()?;
    let head = &head[..read];
    let at = |offset: usize, text: &[u8]| head.get(offset..offset + text.len()) == Some(text);
    if at(4, b"bw  ") || at(4, b"hw  ") || at(0, b"OggS") || at(0, b"RIFF") {
        Some("audio")
    } else if at(0, b"CompressedBG") || at(0, b"BSE 1.") || at(0, b"\x89PNG") || at(0, b"\xFF\xD8\xFF") {
        Some("image")
    } else if at(0, b"BurikoCompiledScriptVer") {
        Some("script")
    } else {
        None
    }
}

pub fn scan(engine: &mut Engine, data: &Path, folder: &Path) -> Result<Value, String> {
    if !folder.is_dir() {
        return Err("That folder doesn't exist.".into());
    }
    let mut sources = Vec::new();
    let mut locked = Vec::new();
    let mut choices = Vec::new();
    let mut loose = Vec::new();
    let mut tried = 0;
    let mut candidates = Vec::new();
    for (path, size) in walk(folder) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let ext = ext_of(&name);
        let mut kind = kind_of(&name, "");
        if kind == "other" && ext.is_empty() {
            kind = sniff(&path).unwrap_or("other");
        }
        if kind != "other" {
            loose.push(json!([relative(folder, &path), size, kind]));
            continue;
        }
        if SKIP_EXTS.contains(&ext.as_str()) || size < 16 {
            continue;
        }
        candidates.push((path, ext));
    }
    candidates.sort_by_key(|(path, ext)| (ext.is_empty(), path.components().count()));
    for (path, _) in candidates {
        if tried >= MAX_ARCHIVES {
            break;
        }
        tried += 1;
        let text = path.to_string_lossy().to_string();
        if npk::is_npk(&path) {
            if let Ok(archive) = engine.npk_index(&text) {
                let entries: Vec<Value> = archive.entries.iter().map(|entry| json!([entry.name, entry.size, kind_of(&entry.name, "")])).collect();
                sources.push(json!({
                    "path": path,
                    "name": relative(folder, &path),
                    "kind": "archive",
                    "format": "Nitro+ NPK",
                    "scheme": archive.game,
                    "entries": entries,
                }));
                continue;
            }
        }
        if rpa::is_rpa(&path) {
            if let Ok(index) = engine.rpa_index(&text) {
                let mut entries: Vec<&rpa::Entry> = index.values().collect();
                entries.sort_by(|a, b| a.name.cmp(&b.name));
                let entries: Vec<Value> = entries.iter().map(|entry| json!([entry.name, entry.length, kind_of(&entry.name, "")])).collect();
                sources.push(json!({
                    "path": path,
                    "name": relative(folder, &path),
                    "kind": "archive",
                    "format": "Ren'Py RPA",
                    "scheme": null,
                    "entries": entries,
                }));
            }
            continue;
        }
        match engine.open(data, &text, None, true) {
            Ok(Outcome::Ready(reply, scheme)) => sources.push(source_of(folder, &path, &reply, scheme)),
            Ok(Outcome::Locked(list)) => {
                if choices.is_empty() {
                    choices = list;
                }
                locked.push(json!({ "path": path, "name": relative(folder, &path) }));
            }
            Ok(Outcome::Unknown) | Err(_) => {}
        }
    }
    let media = loose.iter().filter(|entry| matches!(entry[2].as_str(), Some("image" | "audio"))).count();
    if media > 0 {
        sources.push(json!({
            "path": folder,
            "name": "Loose files",
            "kind": "folder",
            "format": "",
            "scheme": null,
            "entries": loose,
        }));
    }
    if let Some(source) = dump_source(data, folder) {
        sources.push(source);
    }
    Ok(json!({ "folder": folder, "sources": sources, "locked": locked, "choices": choices }))
}

pub fn unlock(engine: &mut Engine, data: &Path, folder: &Path, paths: &[String], scheme: &str, check: bool) -> Result<Value, String> {
    let mut sources = Vec::new();
    let mut locked = Vec::new();
    for path in paths {
        match engine.open(data, path, Some(scheme), check)? {
            Outcome::Ready(reply, used) => sources.push(source_of(folder, Path::new(path), &reply, used)),
            _ => locked.push(json!({ "path": path, "name": relative(folder, Path::new(path)) })),
        }
    }
    Ok(json!({ "sources": sources, "locked": locked }))
}

pub fn open_nested(engine: &mut Engine, data: &Path, source: &str, entry: &str, label: &str) -> Result<Value, String> {
    let request = engine.target(data, source, entry)?;
    let file = match request["file"].as_str() {
        Some(file) => PathBuf::from(file),
        None => {
            let base = Path::new(entry).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| "archive".into());
            let out = cache_dir(data).join("nested").join(key(&[source, entry, "nested"])).join(base);
            if !out.exists() {
                let mut request = request;
                request["cmd"] = json!("raw");
                request["out"] = json!(out);
                engine.call(data, request)?;
            }
            out
        }
    };
    let text = file.to_string_lossy().to_string();
    match engine.open(data, &text, None, false)? {
        Outcome::Ready(reply, scheme) => Ok(json!({
            "path": file,
            "name": label,
            "kind": "archive",
            "format": reply["format"],
            "scheme": scheme,
            "entries": entries_of(&reply),
        })),
        Outcome::Locked(_) => Err("That archive is encrypted.".into()),
        Outcome::Unknown => Err("GARbro can't open that file as an archive.".into()),
    }
}

pub fn reopen(engine: &mut Engine, data: &Path, path: &str, scheme: Option<&str>) {
    let _ = engine.open(data, path, scheme, false);
}

pub fn dump_dir(data: &Path, folder: &Path) -> PathBuf {
    let name = folder.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    data.join("dumps").join(key(&[&name]))
}

pub fn dump_count(data: &Path, folder: &Path) -> usize {
    walk(&dump_dir(data, folder)).len()
}

fn dump_source(data: &Path, folder: &Path) -> Option<Value> {
    let dir = dump_dir(data, folder);
    if !dir.is_dir() {
        return None;
    }
    let entries: Vec<Value> = walk(&dir)
        .into_iter()
        .filter_map(|(path, size)| {
            let name = relative(&dir, &path);
            let kind = kind_of(&name, "");
            (kind != "other").then(|| json!([name, size, kind]))
        })
        .collect();
    if entries.is_empty() {
        return None;
    }
    Some(json!({
        "path": dir,
        "name": "Collected while playing",
        "kind": "folder",
        "format": "KrkrDump",
        "scheme": null,
        "entries": entries,
    }))
}

fn cache_dir(data: &Path) -> PathBuf {
    data.join("cache")
}

pub fn image(engine: &mut Engine, data: &Path, source: &str, entry: &str) -> Result<Value, String> {
    let id = key(&[source, entry, "image"]);
    let out = cache_dir(data).join("images").join(format!("{id}.png"));
    let meta = out.with_extension("json");
    if out.exists() {
        if let Some(cached) = fs::read(&meta).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) {
            return Ok(cached);
        }
    }
    let mut request = engine.target(data, source, entry)?;
    let unpacked = request["unpacked"] == true;
    let file = request["file"].as_str().map(PathBuf::from);
    request["cmd"] = json!("image");
    request["out"] = json!(out);
    let mut reply = match engine.call(data, request) {
        Ok(reply) => reply,
        Err(error) => match file.filter(|_| unpacked).and_then(|file| image_size(&file).map(|size| (file, size))) {
            Some((file, (width, height))) => return Ok(json!({ "file": file, "width": width, "height": height, "x": 0, "y": 0 })),
            None => return Err(error),
        },
    };
    reply.as_object_mut().map(|map| map.remove("seq"));
    let _ = fs::write(&meta, reply.to_string());
    Ok(reply)
}

fn image_size(path: &Path) -> Option<(u32, u32)> {
    let mut head = vec![0u8; 1 << 16];
    let read = std::io::Read::read(&mut fs::File::open(path).ok()?, &mut head).ok()?;
    let b = &head[..read];
    let be16 = |at: usize| b.get(at..at + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as u32);
    let le16 = |at: usize| b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u32);
    let le24 = |at: usize| b.get(at..at + 3).map(|x| x[0] as u32 | (x[1] as u32) << 8 | (x[2] as u32) << 16);
    let be32 = |at: usize| b.get(at..at + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let le32 = |at: usize| b.get(at..at + 4).map(|x| i32::from_le_bytes([x[0], x[1], x[2], x[3]]).unsigned_abs());
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some((be32(16)?, be32(20)?));
    }
    if b.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?));
    }
    if b.starts_with(b"BM") {
        return Some((le32(18)?, le32(22)?));
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return match b.get(12..16)? {
            b"VP8 " => Some((le16(26)? & 0x3FFF, le16(28)? & 0x3FFF)),
            b"VP8L" => {
                let x = b.get(21..25)?;
                let width = 1 + (((x[1] as u32 & 0x3F) << 8) | x[0] as u32);
                let height = 1 + (((x[3] as u32 & 0x0F) << 10) | (x[2] as u32) << 2 | (x[1] as u32 & 0xC0) >> 6);
                Some((width, height))
            }
            b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
            _ => None,
        };
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut at = 2;
        while at + 9 < b.len() {
            if b[at] != 0xFF {
                at += 1;
                continue;
            }
            let marker = b[at + 1];
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                return Some((be16(at + 7)?, be16(at + 5)?));
            }
            at += 2 + be16(at + 2)? as usize;
        }
    }
    None
}

pub fn audio(engine: &mut Engine, data: &Path, source: &str, entry: &str) -> Result<Value, String> {
    let id = key(&[source, entry, "audio"]);
    let folder = cache_dir(data).join("audio").join(&id);
    let meta = folder.join("meta.json");
    if let Some(cached) = fs::read(&meta).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) {
        if cached["file"].as_str().is_some_and(|file| Path::new(file).exists()) {
            return Ok(cached);
        }
    }
    let stem = Path::new(entry).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut request = engine.target(data, source, entry)?;
    let ext = ext_of(entry);
    if request["unpacked"] == true && NATIVE_AUDIO.contains(&ext.as_str()) {
        let reply = json!({ "file": request["file"], "source": ext });
        let _ = fs::create_dir_all(&folder);
        let _ = fs::write(&meta, reply.to_string());
        return Ok(reply);
    }
    request["cmd"] = json!("audio");
    request["out"] = json!(folder.join(clean_stem(&stem)));
    let mut reply = engine.call(data, request)?;
    reply.as_object_mut().map(|map| map.remove("seq"));
    let _ = fs::write(&meta, reply.to_string());
    Ok(reply)
}

pub fn clean_stem(stem: &str) -> String {
    let clean: String = stem
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(60)
        .collect();
    if clean.is_empty() {
        "file".into()
    } else {
        clean
    }
}

pub fn raw(engine: &mut Engine, data: &Path, source: &str, entry: &str) -> Result<(Vec<u8>, PathBuf), String> {
    let request = engine.target(data, source, entry)?;
    if let Some(file) = request["file"].as_str() {
        let bytes = fs::read(file).map_err(|e| e.to_string())?;
        if crate::ps3::is_packed(&bytes) {
            let out = cache_dir(data).join("raw").join(format!("{}.ps3", key(&[source, entry, "ps2"])));
            if !out.exists() {
                engine.call(data, json!({ "cmd": "ps2", "in": file, "out": out }))?;
            }
            return fs::read(&out).map(|bytes| (bytes, out)).map_err(|e| e.to_string());
        }
        return Ok((bytes, PathBuf::from(file)));
    }
    let out = cache_dir(data).join("raw").join(format!("{}.bin", key(&[source, entry, "raw"])));
    if !out.exists() {
        let mut request = request;
        request["cmd"] = json!("raw");
        request["out"] = json!(out);
        engine.call(data, request)?;
    }
    fs::read(&out).map(|bytes| (bytes, out)).map_err(|e| e.to_string())
}

pub fn script(engine: &mut Engine, data: &Path, source: &str, entry: &str) -> Result<Value, String> {
    let (bytes, file) = raw(engine, data, source, entry)?;
    match text::script_text(&bytes) {
        Some(text) => {
            let cut: String = text.chars().take(PREVIEW_TEXT).collect();
            let lines = text.lines().count();
            Ok(json!({ "text": cut, "cut": cut.len() < text.len(), "lines": lines, "file": file }))
        }
        None => Ok(json!({ "text": null, "size": bytes.len(), "file": file })),
    }
}

pub fn clear_cache(data: &Path) {
    for folder in ["images", "audio", "raw", "probe", "rpa", "nested", "npk"] {
        let _ = fs::remove_dir_all(cache_dir(data).join(folder));
    }
}

fn cache_files(data: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut found = Vec::new();
    let mut stack = vec![cache_dir(data)];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            let Ok(meta) = item.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(item.path());
            } else {
                let used = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                found.push((item.path(), meta.len(), used));
            }
        }
    }
    found
}

pub fn cache_size(data: &Path) -> u64 {
    cache_files(data).iter().map(|(_, size, _)| size).sum()
}

pub fn trim_cache(data: &Path, limit: u64) {
    let mut files = cache_files(data);
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    if total <= limit {
        return;
    }
    files.sort_by_key(|(_, _, used)| *used);
    for (path, size, _) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

#[cfg(test)]
mod live {
    use super::*;
    use std::collections::HashSet;

    #[test]
    #[ignore]
    fn real_garbro_round_trip() {
        let data = PathBuf::from(std::env::var("MM_TEST_DATA").unwrap());
        let folder = PathBuf::from(std::env::var("MM_TEST_GAME").unwrap());
        let scheme = std::env::var("MM_TEST_SCHEME").unwrap();
        clear_cache(&data);
        let mut engine = Engine::default();

        let found = scan(&mut engine, &data, &folder).unwrap();
        let sources = found["sources"].as_array().unwrap();
        let locked = found["locked"].as_array().unwrap();
        println!("sources {:?}", sources.iter().map(|s| s["name"].as_str().unwrap()).collect::<Vec<_>>());
        println!("locked {:?}, {} choices", locked.iter().map(|s| s["name"].as_str().unwrap()).collect::<Vec<_>>(), found["choices"].as_array().unwrap().len());
        assert_eq!(sources.len(), 1);
        assert_eq!(locked.len(), 1);

        let paths = vec![locked[0]["path"].as_str().unwrap().to_string()];
        let wrong = unlock(&mut engine, &data, &folder, &paths, "11eyes", true).unwrap();
        println!("wrong scheme -> {} opened", wrong["sources"].as_array().unwrap().len());
        assert!(wrong["sources"].as_array().unwrap().is_empty());
        let opened = unlock(&mut engine, &data, &folder, &paths, &scheme, true).unwrap();
        assert_eq!(opened["sources"].as_array().unwrap().len(), 1);
        let voice = opened["sources"][0]["path"].as_str().unwrap().to_string();

        let picture = image(&mut engine, &data, &voice, "fgimage/mei_base.png").unwrap();
        println!("image {picture}");
        assert_eq!(picture["width"], 200);
        let sound = audio(&mut engine, &data, &voice, "voice/mei_0001.ogg").unwrap();
        println!("audio {sound}");
        assert!(sound["file"].as_str().unwrap().ends_with("mei_0001.ogg"));

        let shown = script(&mut engine, &data, &voice, "scenario/first.ks").unwrap();
        let text = shown["text"].as_str().unwrap().to_string();
        let stems: HashSet<String> = ["mei_0001", "mei_0002", "ksk_0001"].iter().map(|s| s.to_string()).collect();
        let lines = crate::text::link(&[("first.ks".into(), text)], &stems);
        println!("mei_0001 -> {} / {}", lines["mei_0001"].speaker, lines["mei_0001"].text);
        assert_eq!(lines.len(), 3);

        engine.bridge = None;
        let again = image(&mut engine, &data, &voice, "fgimage/mei_smile.png").unwrap();
        println!("after restart {again}");
        assert_eq!(again["width"], 60);
    }
}

#[cfg(test)]
mod survey {
    use super::*;

    #[test]
    #[ignore]
    fn collect_while_playing() {
        let data = PathBuf::from(std::env::var("MM_TEST_DATA").unwrap());
        let folder = PathBuf::from(std::env::var("MM_TEST_GAME").unwrap());
        let out = dump_dir(&data, &folder);
        let mut child = crate::krkrdump::start(&data, &folder, &out).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(30));
        println!("running {:?} files {}", child.try_wait(), dump_count(&data, &folder));
        let mut engine = Engine::default();
        let found = scan(&mut engine, &data, &folder).unwrap();
        for source in found["sources"].as_array().unwrap() {
            let entries = source["entries"].as_array().unwrap();
            println!("{} {} entries, e.g. {:?}", source["name"], entries.len(), entries.iter().take(3).map(|e| e[0].as_str().unwrap()).collect::<Vec<_>>());
            if let Some(png) = entries.iter().find(|e| e[2] == "image") {
                println!("image {:?}", image(&mut engine, &data, source["path"].as_str().unwrap(), png[0].as_str().unwrap()));
            }
        }
    }

    #[test]
    #[ignore]
    fn find_scheme() {
        let data = PathBuf::from(std::env::var("MM_TEST_DATA").unwrap());
        let archive = std::env::var("MM_TEST_ARCHIVE").unwrap();
        let mut entry = std::env::var("MM_TEST_ENTRY").unwrap_or_default();
        let mut engine = Engine::default();
        let first = engine.open_raw(&data, &archive, None).unwrap();
        if entry.is_empty() {
            let any = engine.open_raw(&data, &archive, Some("no encryption")).unwrap();
            entry = any["entries"].as_array().unwrap().iter().filter(|e| e[0].as_str().unwrap().ends_with(".png")).min_by_key(|e| e[1].as_u64().unwrap()).unwrap()[0].as_str().unwrap().to_string();
            println!("entry {entry}");
        }
        let choices: Vec<String> = first["choices"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
        let out = data.join("probe.bin");
        for scheme in choices {
            let reply = engine.open_raw(&data, &archive, Some(&scheme)).unwrap();
            let Some(arc) = reply["arc"].as_i64() else { continue };
            if engine.call(&data, json!({ "cmd": "raw", "arc": arc, "entry": entry, "out": out })).is_ok() {
                let bytes = fs::read(&out).unwrap_or_default();
                let head: Vec<u8> = bytes.iter().take(4).copied().collect();
                if signed_ok(&head) {
                    println!("MATCH {scheme} {:02x?}", &bytes[..bytes.len().min(16)]);
                }
            }
            let _ = engine.call(&data, json!({ "cmd": "close", "arc": arc }));
        }
        println!("done");
    }

    #[test]
    #[ignore]
    fn scan_a_real_game() {
        let data = PathBuf::from(std::env::var("MM_TEST_DATA").unwrap());
        let folder = PathBuf::from(std::env::var("MM_TEST_GAME").unwrap());
        let mut engine = Engine::default();
        let started = std::time::Instant::now();
        if let Ok(one) = std::env::var("MM_TEST_ONE") {
            match engine.open(&data, &one, None, true) {
                Ok(Outcome::Ready(reply, scheme)) => println!("one ready {scheme:?} {}", reply["entries"].as_array().map(|e| e.len()).unwrap_or(0)),
                Ok(Outcome::Locked(list)) => println!("one locked {}", list.iter().map(|c| c.as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join(" | ")),
                Ok(Outcome::Unknown) => println!("one unknown"),
                Err(error) => println!("one error {error}"),
            }
        }
        let mut found = scan(&mut engine, &data, &folder).unwrap();
        if let Ok(scheme) = std::env::var("MM_TEST_SCHEME") {
            let paths: Vec<String> = found["locked"].as_array().unwrap().iter().map(|item| item["path"].as_str().unwrap().to_string()).collect();
            for check in [true, false] {
                let opened = unlock(&mut engine, &data, &folder, &paths, &scheme, check).unwrap();
                println!("unlock check={check} -> {}", opened["sources"].as_array().unwrap().len());
                if check {
                    continue;
                }
                let list = found["sources"].as_array_mut().unwrap();
                list.extend(opened["sources"].as_array().unwrap().iter().cloned());
            }
        }
        println!("scanned in {:.1}s", started.elapsed().as_secs_f64());
        for source in found["sources"].as_array().unwrap() {
            let entries = source["entries"].as_array().unwrap();
            let mut counts = std::collections::BTreeMap::new();
            for entry in entries {
                *counts.entry(entry[2].as_str().unwrap().to_string()).or_insert(0) += 1;
            }
            let sample = entries.first().map(|entry| entry[0].as_str().unwrap().to_string()).unwrap_or_default();
            println!("{:<22} {:<11} {:?} {:?} e.g. {}", source["name"].as_str().unwrap(), source["format"].as_str().unwrap_or(""), source["scheme"], counts, sample);
        }
        for wanted in std::env::var("MM_TEST_RAW").unwrap_or_default().split(',').filter(|name| !name.is_empty()) {
            for source in found["sources"].as_array().unwrap() {
                if source["entries"].as_array().unwrap().iter().any(|entry| entry[0] == wanted) {
                    match raw(&mut engine, &data, source["path"].as_str().unwrap(), wanted) {
                        Ok((bytes, out)) => println!("--- raw {wanted} {} {} {:02x?}", bytes.len(), out.display(), &bytes[..bytes.len().min(48)]),
                        Err(error) => println!("--- raw {wanted} ERROR {error}"),
                    }
                }
            }
        }
        for wanted in std::env::var("MM_TEST_IMAGES").unwrap_or_default().split(',').filter(|name| !name.is_empty()) {
            for source in found["sources"].as_array().unwrap() {
                if source["entries"].as_array().unwrap().iter().any(|entry| entry[0] == wanted) {
                    println!("--- {wanted} {:?}", image(&mut engine, &data, source["path"].as_str().unwrap(), wanted));
                }
            }
        }
        println!("locked {}", found["locked"]);
        let sources = found["sources"].as_array().unwrap().clone();
        for kind in ["image", "audio", "script"] {
            let Some((source, entry)) = sources.iter().find_map(|source| {
                source["entries"].as_array().unwrap().iter().find(|entry| entry[2] == kind && entry[1].as_u64().unwrap_or(0) > 0).map(|entry| (source["path"].as_str().unwrap().to_string(), entry[0].as_str().unwrap().to_string()))
            }) else {
                continue;
            };
            let shown = match kind {
                "image" => image(&mut engine, &data, &source, &entry).map(|reply| reply.to_string()),
                "audio" => audio(&mut engine, &data, &source, &entry).map(|reply| reply.to_string()),
                _ => script(&mut engine, &data, &source, &entry).map(|reply| reply["text"].as_str().unwrap_or("(not text)").lines().take(25).collect::<Vec<_>>().join("
")),
            };
            println!("--- {kind} {entry}
{}", shown.unwrap_or_else(|error| format!("ERROR {error}")));
        }
        if let Some(source) = sources.iter().find(|source| source["entries"].as_array().unwrap().iter().any(|entry| entry[0].as_str().unwrap().ends_with(".webp"))) {
            let entry = source["entries"].as_array().unwrap().iter().find(|entry| entry[0].as_str().unwrap().ends_with(".webp")).unwrap()[0].as_str().unwrap().to_string();
            println!("--- webp {entry}
{:?}", image(&mut engine, &data, source["path"].as_str().unwrap(), &entry));
        }
        if let Some((source, entry)) = sources.iter().find_map(|source| {
            source["entries"].as_array().unwrap().iter().filter(|entry| entry[2] == "archive").min_by_key(|entry| entry[1].as_u64().unwrap_or(0)).map(|entry| (source["path"].as_str().unwrap().to_string(), entry[0].as_str().unwrap().to_string()))
        }) {
            let started = std::time::Instant::now();
            match open_nested(&mut engine, &data, &source, &entry, "nested") {
                Ok(inner) => {
                    let layers = inner["entries"].as_array().unwrap();
                    println!("--- nested {entry}: {} {} files in {:.1}s, e.g. {:?}", inner["format"], layers.len(), started.elapsed().as_secs_f64(), layers.iter().take(3).collect::<Vec<_>>());
                    let path = inner["path"].as_str().unwrap().to_string();
                    for layer in layers.iter().take(3) {
                        println!("    {:?}", image(&mut engine, &data, &path, layer[0].as_str().unwrap()).map(|r| (r["width"].clone(), r["height"].clone(), r["x"].clone(), r["y"].clone())));
                    }
                }
                Err(error) => println!("--- nested {entry}: ERROR {error}"),
            }
        }
        let all: Vec<(String, Value)> = sources.iter().flat_map(|source| source["entries"].as_array().unwrap().iter().map(|entry| (source["path"].as_str().unwrap().to_string(), entry.clone()))).collect();
        let stems: std::collections::HashSet<String> = all.iter().filter(|(_, entry)| entry[2] == "audio").map(|(_, entry)| Path::new(entry[0].as_str().unwrap()).file_stem().unwrap().to_string_lossy().to_lowercase()).collect();
        let started = std::time::Instant::now();
        let mut texts = Vec::new();
        for (source, entry) in all.iter().filter(|(_, entry)| entry[2] == "script").take(1500) {
            let name = entry[0].as_str().unwrap();
            if let Some(text) = raw(&mut engine, &data, source, name).ok().and_then(|(bytes, _)| text::script_text(&bytes)) {
                texts.push((name.to_string(), text));
            }
        }
        let lines = text::link(&texts, &stems);
        println!("linked {} of {} voices from {} scripts in {:.1}s", lines.len(), stems.len(), texts.len(), started.elapsed().as_secs_f64());
        for wanted in std::env::var("MM_TEST_LINES").unwrap_or_default().split(',').filter(|name| !name.is_empty()) {
            if let Some(line) = lines.get(wanted) {
                println!("{wanted} [{}] {} ({})", line.speaker, line.text, line.script);
            }
        }
        let mut keys: Vec<_> = lines.keys().collect();
        keys.sort();
        for key in keys.iter().step_by((keys.len() / 10).max(1)).take(10) {
            println!("  {key}: [{}] {}", lines[*key].speaker, lines[*key].text);
        }

    }
}
