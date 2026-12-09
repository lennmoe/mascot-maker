const HEADER: usize = 0x30;
const SOUNDS: [&str; 3] = [".ogg", ".wav", ".opus"];
const FILES: [&str; 8] = [".ogg", ".wav", ".opus", ".pb3", ".cmv", ".png", ".bmp", ".ps3"];

fn field(bytes: &[u8], at: usize) -> Option<usize> {
    bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn body_len(bytes: &[u8]) -> Option<usize> {
    bytes.starts_with(b"PS2A").then(|| bytes.len().checked_sub(HEADER)).flatten()
}

pub fn is_packed(bytes: &[u8]) -> bool {
    let (Some(body), Some(packed), Some(unpacked)) = (body_len(bytes), field(bytes, 0x24), field(bytes, 0x28)) else {
        return false;
    };
    body == packed && packed != unpacked
}

pub fn is_script(bytes: &[u8]) -> bool {
    body_len(bytes).is_some_and(|body| field(bytes, 0x28) == Some(body))
}

fn is_file(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    !lower.contains(' ') && FILES.iter().any(|ext| lower.ends_with(ext))
}

fn is_voice(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    !lower.contains(' ') && SOUNDS.iter().any(|ext| lower.ends_with(ext))
}

fn is_said(text: &str) -> bool {
    let command = text.strip_prefix('\\').and_then(|rest| rest.chars().next()).is_some_and(|c| c.is_ascii_alphabetic());
    !text.trim().is_empty() && !is_file(text) && !command
}

fn clean(text: &str) -> String {
    text.replace("\\\"", "\"").replace("\\n", " ").replace('\n', " ").trim().to_string()
}

pub fn text(bytes: &[u8]) -> Option<String> {
    let labels = field(bytes, 0x10)?;
    let code = field(bytes, 0x14)?;
    let size = field(bytes, 0x1C)?;
    let start = HEADER.checked_add(labels.checked_mul(4)?)?.checked_add(code)?;
    let end = start.checked_add(size)?.min(bytes.len());
    let table = bytes.get(start..end)?;
    let strings: Vec<String> = table
        .split(|b| *b == 0)
        .map(|part| encoding_rs::SHIFT_JIS.decode(part).0.into_owned())
        .collect();
    let mut lines = Vec::new();
    for (at, voice) in strings.iter().enumerate() {
        if at == 0 || !is_voice(voice) || !is_said(&strings[at - 1]) {
            continue;
        }
        let said = clean(&strings[at - 1]);
        let speaker = strings.get(at + 1).filter(|name| is_said(name) && name.chars().count() <= 24).map(|name| clean(name)).unwrap_or_default();
        lines.push(format!("@voice {voice}"));
        lines.push(if speaker.is_empty() { said } else { format!("【{speaker}】{said}") });
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(strings: &[&str]) -> Vec<u8> {
        let table: Vec<u8> = strings.iter().flat_map(|s| s.bytes().chain(std::iter::once(0))).collect();
        let code = vec![0u8; 8];
        let body = 4 + code.len() + table.len();
        let mut out = b"PS2A".to_vec();
        for value in [HEADER, 0, 0, 1, code.len(), 0, table.len(), 0, body, body, 0] {
            out.extend((value as u32).to_le_bytes());
        }
        out.extend([0u8; 4]);
        out.extend(code);
        out.extend(table);
        out
    }

    #[test]
    fn links_text_voice_and_speaker() {
        let bytes = script(&["se001.ogg", "se002.ogg", "", "Makoto", "\\\"Whoa, a person?!\\\"", "cosn1001002.ogg", "???", "A quiet line.", "", ""]);
        assert!(is_script(&bytes));
        assert!(!is_packed(&bytes));
        let text = text(&bytes).unwrap();
        assert_eq!(text, "@voice cosn1001002.ogg\n【???】\"Whoa, a person?!\"");
    }
}
