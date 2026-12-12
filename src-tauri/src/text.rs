use std::collections::{HashMap, HashSet};

use serde::Serialize;

const LOOK_AHEAD: usize = 8;
const MAX_TEXT: usize = 300;
const AUDIO_SUFFIXES: [&str; 6] = [".ogg", ".wav", ".mp3", ".opus", ".m4a", ".flac"];

fn utf16(units: impl Iterator<Item = u16>) -> String {
    char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect()
}

fn descramble(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 5 || bytes[0..2] != [0xFE, 0xFE] || bytes[3..5] != [0xFF, 0xFE] {
        return None;
    }
    let rest = &bytes[5..];
    let units = |data: &[u8]| data.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect::<Vec<u16>>();
    match bytes[2] {
        0 => Some(utf16(units(rest).into_iter().map(|c| if c >= 0x20 { c ^ (((c & 0xFE) << 8) ^ 1) } else { c }))),
        1 => Some(utf16(units(rest).into_iter().map(|c| ((c & 0xAAAA) >> 1) | ((c & 0x5555) << 1)))),
        2 => {
            use std::io::Read;
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(rest.get(16..)?).read_to_end(&mut out).ok()?;
            let body = out.strip_prefix(&[0xFF, 0xFE]).unwrap_or(&out);
            Some(utf16(units(body).into_iter()))
        }
        _ => None,
    }
}

pub fn decode(bytes: &[u8]) -> Option<String> {
    let text = if let Some(text) = descramble(bytes) {
        text
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (text, _, _) = encoding_rs::UTF_16LE.decode(rest);
        text.into_owned()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (text, _, _) = encoding_rs::UTF_16BE.decode(rest);
        text.into_owned()
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        text.to_string()
    } else {
        let (text, _, errors) = encoding_rs::SHIFT_JIS.decode(bytes);
        if errors && text.chars().filter(|c| *c == '\u{FFFD}').count() * 50 > text.chars().count() {
            return None;
        }
        text.into_owned()
    };
    let total = text.chars().count().max(1);
    let control = text
        .chars()
        .filter(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
        .count();
    (control * 100 < total).then_some(text)
}

pub fn script_text(bytes: &[u8]) -> Option<String> {
    if crate::bgi::is_script(bytes) {
        return crate::bgi::text(bytes);
    }
    if crate::rpyc::is_rpyc(bytes) {
        return crate::rpyc::text(bytes);
    }
    if crate::scn::is_scn(bytes) {
        return crate::scn::text(bytes);
    }
    if crate::ps3::is_script(bytes) {
        return crate::ps3::text(bytes);
    }
    if crate::mware::is_script(bytes) {
        return crate::mware::text(bytes);
    }
    decode(bytes)
}

#[derive(Serialize, Clone)]
pub struct Line {
    pub text: String,
    pub speaker: String,
    pub script: String,
}

fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in line.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn is_command(line: &str) -> bool {
    line.starts_with('@') || line.starts_with('*') || line.starts_with(';') || line.starts_with('#') || line.starts_with("//")
}

fn has_words(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

fn unquote(text: &str) -> String {
    let text = text.trim();
    let pairs = [('「', '」'), ('『', '』'), ('“', '”'), ('"', '"'), ('（', '）')];
    for (open, close) in pairs {
        if let Some(inner) = text.strip_prefix(open) {
            return inner.strip_suffix(close).unwrap_or(inner).trim().to_string();
        }
    }
    text.to_string()
}

fn split_speaker(text: &str) -> (String, String) {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('【') {
        if let Some((name, after)) = rest.split_once('】') {
            return (name.split(['/', '／']).next().unwrap_or(name).trim().to_string(), unquote(after));
        }
    }
    for open in ['「', '『'] {
        if let Some((before, _)) = text.split_once(open) {
            let before = before.trim().trim_end_matches([':', '：', ',', '\t', ' ']);
            if !before.is_empty() && before.chars().count() <= 12 && !before.contains(' ') {
                let start = text.find(open).unwrap();
                return (before.to_string(), unquote(&text[start..]));
            }
        }
    }
    (String::new(), unquote(text))
}

fn short(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect::<String>().trim().to_string()
}

fn tokens(line: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut start = None;
    for (index, c) in line.char_indices().chain(std::iter::once((line.len(), ' '))) {
        let word = c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        match (word, start) {
            (true, None) => start = Some(index),
            (false, Some(from)) => {
                let mut token = line[from..index].to_ascii_lowercase();
                for suffix in AUDIO_SUFFIXES {
                    if let Some(stem) = token.strip_suffix(suffix) {
                        token = stem.to_string();
                    }
                }
                found.push((index, token.trim_matches('.').to_string()));
                start = None;
            }
            _ => {}
        }
    }
    found
}

fn after_token<'a>(whole: &'a str, token: &str) -> &'a str {
    let Some(at) = whole.to_ascii_lowercase().find(token) else {
        return whole;
    };
    let mut rest = &whole[at + token.len()..];
    for suffix in AUDIO_SUFFIXES {
        if rest.as_bytes().get(..suffix.len()).is_some_and(|head| head.eq_ignore_ascii_case(suffix.as_bytes())) {
            rest = &rest[suffix.len()..];
        }
    }
    rest
}

fn dialogue(lines: &[&str], at: usize, token: &str, stems: &HashSet<String>) -> Option<(String, String)> {
    let first = lines[at].trim();
    if !is_command(first) {
        let whole = strip_tags(first);
        let cleaned = after_token(&whole, token).trim_start_matches([',', '\t', ':', '"', '\'', '=', ' ']);
        if has_words(cleaned) {
            let (speaker, text) = split_speaker(cleaned);
            if has_words(&text) {
                return Some((speaker, text));
            }
        }
    }
    let mut speaker = String::new();
    for line in lines.iter().skip(at + 1).take(LOOK_AHEAD) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if tokens(line).iter().any(|(_, token)| stems.contains(token)) {
            return None;
        }
        if is_command(line) {
            continue;
        }
        let cleaned = strip_tags(line);
        if !has_words(&cleaned) {
            continue;
        }
        let (name, text) = split_speaker(&cleaned);
        if !name.is_empty() {
            speaker = name;
        }
        if has_words(&text) {
            return Some((speaker, text));
        }
    }
    None
}

pub fn link(scripts: &[(String, String)], stems: &HashSet<String>) -> HashMap<String, Line> {
    let mut found: HashMap<String, Line> = HashMap::new();
    for (script, text) in scripts {
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            for (_, token) in tokens(line) {
                if token.len() < 3 || !stems.contains(&token) || found.contains_key(&token) {
                    continue;
                }
                if let Some((speaker, said)) = dialogue(&lines, at, &token, stems) {
                    found.insert(token, Line { text: short(&said), speaker: short(&speaker), script: script.clone() });
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stems(list: &[&str]) -> HashSet<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn kirikiri_lines_are_linked() {
        let script = "*start\r\n@voice file=mei_0001\r\n【芽衣】\r\n「おはよう、今日もがんばろうね」[p]\r\n[voice s=\"ksk_0001\"]\r\n【薫】「うん！」[p]\r\n@voice file=mei_0002\r\n【芽衣】\r\n「えへへ」[p]\r\n";
        let found = link(&[("first.ks".into(), script.into())], &stems(&["mei_0001", "mei_0002", "ksk_0001"]));
        assert_eq!(found["mei_0001"].text, "おはよう、今日もがんばろうね");
        assert_eq!(found["mei_0001"].speaker, "芽衣");
        assert_eq!(found["ksk_0001"].text, "うん！");
        assert_eq!(found["ksk_0001"].speaker, "薫");
        assert_eq!(found["mei_0002"].text, "えへへ");
    }

    #[test]
    fn same_line_and_csv_text() {
        let script = "mei_0003.ogg,芽衣,「やったね！」\n[vo mei_0004]芽衣「すごい」\n";
        let found = link(&[("a.csv".into(), script.into())], &stems(&["mei_0003", "mei_0004"]));
        assert_eq!(found["mei_0003"].text, "やったね！");
        assert_eq!(found["mei_0004"].speaker, "芽衣");
        assert_eq!(found["mei_0004"].text, "すごい");
    }

    #[test]
    fn next_voice_stops_the_search() {
        let script = "@voice file=aaa_001\n@voice file=aaa_002\n「hello」\n";
        let found = link(&[("a.ks".into(), script.into())], &stems(&["aaa_001", "aaa_002"]));
        assert!(!found.contains_key("aaa_001"));
        assert_eq!(found["aaa_002"].text, "hello");
    }

    #[test]
    fn reads_scrambled_kirikiri_text() {
        let line: Vec<u16> = "@voice yos001\r\n「おはよう」".encode_utf16().collect();
        let pack = |mode: u8, units: Vec<u16>| {
            let mut out = vec![0xFE, 0xFE, mode, 0xFF, 0xFE];
            out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
            out
        };
        let zero = line.iter().map(|&c| if c >= 0x20 { c ^ (((c & 0xFE) << 8) ^ 1) } else { c }).collect();
        let one = line.iter().map(|&c| ((c & 0xAAAA) >> 1) | ((c & 0x5555) << 1)).collect();
        assert_eq!(decode(&pack(0, zero)).unwrap(), "@voice yos001\r\n「おはよう」");
        assert_eq!(decode(&pack(1, one)).unwrap(), "@voice yos001\r\n「おはよう」");
        let raw: Vec<u8> = line.iter().flat_map(|u| u.to_le_bytes()).collect();
        let mut zipped = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut zipped, &raw).unwrap();
        let zipped = zipped.finish().unwrap();
        let mut two = vec![0xFE, 0xFE, 2, 0xFF, 0xFE];
        two.extend((zipped.len() as u64).to_le_bytes());
        two.extend((raw.len() as u64).to_le_bytes());
        two.extend(zipped);
        assert_eq!(decode(&two).unwrap(), "@voice yos001\r\n「おはよう」");
    }

    #[test]
    fn decodes_common_encodings() {
        let (sjis, _, _) = encoding_rs::SHIFT_JIS.encode("「こんにちは」");
        assert_eq!(decode(&sjis).unwrap(), "「こんにちは」");
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend("hi".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&utf16).unwrap(), "hi");
        assert!(decode(&[0, 1, 2, 3, 4, 5, 6, 7, 0, 0]).is_none());
    }
}
