pub fn is_script(bytes: &[u8]) -> bool {
    bytes.starts_with(b"SCRP") && bytes.windows(7).any(|window| window == b"<voice ")
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!("{name}='"))? + name.len() + 2;
    let end = tag[start..].find('\'')? + start;
    Some(tag[start..end].to_string())
}

fn clean(line: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in line.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    let out = out.trim();
    let out = out.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(out);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn readable(line: &str) -> Option<&str> {
    let line = line.trim_matches(|c: char| c.is_control() || c.is_whitespace() || c == '\u{FFFD}');
    (line.chars().count() > 2 && !line.contains('\u{FFFD}') && !line.chars().any(char::is_control)).then_some(line)
}

pub fn text(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    let mut voice: Option<(String, String)> = None;
    let mut said: Vec<String> = Vec::new();
    let flush = |voice: &mut Option<(String, String)>, said: &mut Vec<String>, out: &mut Vec<String>| {
        if let Some((stem, speaker)) = voice.take() {
            let line = said.join(" ");
            if !line.is_empty() {
                out.push(format!("@voice {stem}"));
                out.push(if speaker.is_empty() { line } else { format!("【{speaker}】{line}") });
            }
        }
        said.clear();
    };
    for raw in text.split('\n') {
        let Some(line) = readable(raw) else {
            flush(&mut voice, &mut said, &mut out);
            continue;
        };
        if line.starts_with("//") {
            if !said.is_empty() {
                flush(&mut voice, &mut said, &mut out);
            }
            continue;
        }
        if line.starts_with("<voice ") {
            flush(&mut voice, &mut said, &mut out);
            let Some(src) = attribute(line, "src") else {
                continue;
            };
            let stem = src.rsplit('/').next().unwrap_or(&src).to_string();
            voice = Some((stem, attribute(line, "name").unwrap_or_default()));
            continue;
        }
        let cleaned = clean(line);
        if cleaned.is_empty() {
            continue;
        }
        if voice.is_some() {
            said.push(cleaned);
        } else {
            out.push(cleaned);
        }
    }
    flush(&mut voice, &mut said, &mut out);
    out.iter().any(|line| line.starts_with("@voice ")).then(|| out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_voice_speaker_and_english_line() {
        let mut bytes = b"SCRP\x10\x00\x00\x00".to_vec();
        bytes.extend_from_slice("\x08t\x00\x00\x00\n//【雄飛】\n<voice name='雄飛' class='雄飛' src='voice/ma01/0020060b56'>\n//「なぜだ」\n\"Why must you do this, <RUBY text='x'>Kurusuno</RUBY> Konatsu!?\"\n  \x08\x10\x00\x00\x00\n//　地の文\n  Narration line here.<K>\n".as_bytes());
        let text = text(&bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines, ["@voice 0020060b56", "【雄飛】Why must you do this, Kurusuno Konatsu!?", "Narration line here."]);
    }

    #[test]
    fn ignores_other_squirrel_scripts() {
        assert!(!is_script(b"SCRP\x10\x00\x00\x00function main() {}"));
    }
}
