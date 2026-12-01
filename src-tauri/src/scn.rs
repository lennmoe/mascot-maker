use serde_json::Value;

use crate::psb;

pub fn is_scn(bytes: &[u8]) -> bool {
    psb::is_psb(bytes)
}

fn clean(text: &str) -> String {
    text.replace("\\n", " ").replace('\n', " ").trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}').to_string()
}

fn said(entry: &Value) -> (String, String) {
    let first = &entry[2][0];
    let text = match first {
        Value::Array(parts) => parts.get(1).and_then(Value::as_str).unwrap_or_default(),
        Value::String(text) => text,
        _ => "",
    };
    let speaker = first[0].as_str().or(entry[1].as_str()).or(entry[0].as_str()).unwrap_or_default();
    (clean(speaker), clean(text))
}

fn line(speaker: &str, text: &str) -> String {
    if speaker.is_empty() {
        text.to_string()
    } else {
        format!("【{speaker}】{text}")
    }
}

pub fn text(bytes: &[u8]) -> Option<String> {
    let tree = psb::load(bytes).ok()?;
    let scenes = tree.get("scenes")?.as_array()?;
    let mut lines = Vec::new();
    for scene in scenes {
        for entry in scene.get("texts").and_then(Value::as_array).into_iter().flatten() {
            let (speaker, text) = said(entry);
            if text.is_empty() {
                continue;
            }
            let voices: Vec<&Value> = entry[3].as_array().map(|list| list.iter().collect()).unwrap_or_default();
            if voices.is_empty() {
                lines.push(line(&speaker, &text));
                continue;
            }
            for voice in voices {
                let Some(file) = voice["voice"].as_str() else {
                    continue;
                };
                lines.push(format!("@voice {file}"));
                lines.push(line(voice["name"].as_str().unwrap_or(&speaker), &text));
            }
        }
    }
    Some(lines.join("\n"))
}
