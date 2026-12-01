use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const EVENTS: [&str; 8] = ["start", "stop", "idle", "back", "section", "screenshot", "poke", "chatter"];
const TEXT_LINES: [&str; 6] = ["start", "stop", "idle", "back", "section", "screenshot"];
const LIST_LINES: [&str; 3] = ["pokes", "chatter", "reading"];
const IMAGE_EXTS: [&str; 3] = ["png", "webp", "gif"];
const AUDIO_EXTS: [&str; 6] = ["mp3", "wav", "ogg", "m4a", "opus", "flac"];
const MAX_IMAGE: u64 = 40 * 1024 * 1024;
const MAX_VOICE: u64 = 20 * 1024 * 1024;
const MAX_FILES: usize = 100;
const MAX_LINE: usize = 300;
const MAX_LIST: usize = 20;
const MAX_NAME: usize = 40;

fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn safe(stem: &str) -> String {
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

fn clean_lines(lines: &Value) -> Value {
    let mut clean = Map::new();
    for key in TEXT_LINES.iter().chain(LIST_LINES.iter()) {
        let list: Vec<String> = match &lines[*key] {
            Value::String(text) => vec![text.clone()],
            Value::Array(items) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            _ => Vec::new(),
        };
        let list: Vec<String> = list
            .iter()
            .map(|text| text.trim().chars().take(MAX_LINE).collect::<String>())
            .filter(|text| !text.is_empty())
            .take(MAX_LIST)
            .collect();
        if !list.is_empty() {
            clean.insert(key.to_string(), json!(list));
        }
    }
    Value::Object(clean)
}

pub fn summary(project: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    if project["image"].as_str().map_or(true, |path| !Path::new(path).exists()) {
        problems.push("Pick a main picture first.".to_string());
    }
    problems
}

pub fn export(project: &Value, dest: &Path) -> Result<Value, String> {
    if let Some(problem) = summary(project).into_iter().next() {
        return Err(problem);
    }
    let image = Path::new(project["image"].as_str().unwrap_or_default());
    let ext = ext_of(image);
    if !IMAGE_EXTS.contains(&ext.as_str()) {
        return Err("The main picture must be a PNG, WEBP or GIF.".into());
    }
    let name: String = project["name"].as_str().unwrap_or("").trim().chars().take(MAX_NAME).collect();
    let name = if name.is_empty() { "mascot".to_string() } else { name };
    let image_name = format!("image.{ext}");
    let muted: Vec<&str> = project["muted"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|event| EVENTS.contains(event))
        .collect();
    let mut manifest = json!({
        "format": 1,
        "app_version": concat!("mascot-maker ", env!("CARGO_PKG_VERSION")),
        "name": name,
        "image": image_name,
        "personality": "custom",
        "lines": clean_lines(&project["lines"]),
        "view_only": false,
        "silent": project["silent"].as_bool().unwrap_or(false),
        "muted_moments": muted,
    });
    if let Some(height) = project["height"].as_u64() {
        manifest["height"] = json!(height.clamp(80, 1200));
    }
    if let Some(volume) = project["volume"].as_u64() {
        manifest["voice_volume"] = json!(volume.min(100));
    }

    let part = dest.with_extension("part");
    let written = write(&part, &manifest, &image_name, image, project);
    match written {
        Ok(counts) => {
            fs::rename(&part, dest).map_err(|e| e.to_string())?;
            Ok(counts)
        }
        Err(error) => {
            let _ = fs::remove_file(&part);
            Err(error)
        }
    }
}

fn write(path: &Path, manifest: &Value, image_name: &str, image: &Path, project: &Value) -> Result<Value, String> {
    let mut zip = ZipWriter::new(File::create(path).map_err(|e| e.to_string())?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let add = |zip: &mut ZipWriter<File>, name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())
    };
    add(&mut zip, "mascot.json", serde_json::to_string_pretty(manifest).unwrap().as_bytes())?;
    let bytes = read_limited(image, MAX_IMAGE)?;
    add(&mut zip, image_name, &bytes)?;

    let mut counts = json!({ "voices": 0, "sprites": 0, "skipped": [] });
    for (folder, exts, limit) in [("voices", &AUDIO_EXTS[..], MAX_VOICE), ("sprites", &IMAGE_EXTS[..], MAX_IMAGE)] {
        let mut added = 0usize;
        for event in EVENTS {
            let mut used = HashSet::new();
            let files: Vec<String> = project[folder][event]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| item.as_str().or_else(|| item["file"].as_str()))
                .map(str::to_string)
                .collect();
            for (index, file) in files.iter().enumerate() {
                let file = Path::new(file);
                let ext = ext_of(file);
                if !exts.contains(&ext.as_str()) || added >= MAX_FILES {
                    counts["skipped"].as_array_mut().unwrap().push(json!(file.file_name().unwrap_or_default().to_string_lossy()));
                    continue;
                }
                let bytes = match read_limited(file, limit) {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        counts["skipped"].as_array_mut().unwrap().push(json!(file.file_name().unwrap_or_default().to_string_lossy()));
                        continue;
                    }
                };
                let stem = safe(&file.file_stem().unwrap_or_default().to_string_lossy());
                let stem = if folder == "voices" { format!("{:02}_{stem}", index + 1) } else { stem };
                let (mut entry, mut n) = (format!("{stem}.{ext}"), 2);
                while !used.insert(entry.clone()) {
                    entry = format!("{stem}_{n}.{ext}");
                    n += 1;
                }
                add(&mut zip, &format!("{folder}/{event}/{entry}"), &bytes)?;
                added += 1;
            }
        }
        counts[folder] = json!(added);
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(counts)
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|_| format!("{} is missing.", path.display()))?.len();
    if size > limit {
        return Err(format!("{} is too big.", path.display()));
    }
    fs::read(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_lists_and_trimmed() {
        let clean = clean_lines(&json!({ "start": "Hi", "pokes": ["a", " ", "b"], "evil": ["x"], "idle": 3 }));
        assert_eq!(clean["start"], json!(["Hi"]));
        assert_eq!(clean["pokes"], json!(["a", "b"]));
        assert!(clean.get("evil").is_none());
        assert!(clean.get("idle").is_none());
    }

    #[test]
    fn writes_a_pack_shiori_can_read() {
        let dir = std::env::temp_dir().join(format!("mascot-pack-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let image = dir.join("main.png");
        fs::write(&image, b"png").unwrap();
        let voice = dir.join("mei 0001.ogg");
        fs::write(&voice, b"ogg").unwrap();
        let project = json!({
            "name": "Mei",
            "image": image,
            "height": 300,
            "lines": { "start": ["Hello"] },
            "voices": { "start": [{ "file": voice }, { "file": voice }], "dance": [{ "file": voice }] },
            "sprites": {},
        });
        let dest = dir.join("Mei.shiorimascot");
        let counts = export(&project, &dest).unwrap();
        assert_eq!(counts["voices"], 2);
        let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
        let names: Vec<String> = zip.file_names().map(str::to_string).collect();
        assert!(names.contains(&"voices/start/01_mei_0001.ogg".to_string()));
        assert!(names.contains(&"voices/start/02_mei_0001.ogg".to_string()));
        assert!(names.contains(&"image.png".to_string()));
        let manifest: Value = serde_json::from_reader(zip.by_name("mascot.json").unwrap()).unwrap();
        assert_eq!(manifest["format"], 1);
        assert_eq!(manifest["personality"], "custom");
        let _ = fs::remove_dir_all(&dir);
    }
}
