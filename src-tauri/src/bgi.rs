const MAGIC: &[u8] = b"BurikoCompiledScriptVer1.00\0";
const PUSH_STRING: u32 = 3;
const MAX_NAME: usize = 12;
const QUOTES: [char; 6] = ['「', '『', '（', '“', '(', '"'];
const ADJACENT: usize = 8;
const NOT_IN_NAMES: &str = "。、，！？!?…‥「」『』（）()―ー～〜・：:";

pub fn is_script(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn string_at(bytes: &[u8], at: usize) -> Option<String> {
    if at == 0 || at >= bytes.len() || bytes[at - 1] != 0 {
        return None;
    }
    let end = at + bytes[at..].iter().position(|b| *b == 0)?;
    if end == at {
        return None;
    }
    let (text, _, errors) = encoding_rs::SHIFT_JIS.decode(&bytes[at..end]);
    if errors || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.into_owned())
}

fn pushes_from(bytes: &[u8], code: usize) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut at = code;
    while at + 8 <= bytes.len() {
        if word(bytes, at) == Some(PUSH_STRING) {
            let target = code + word(bytes, at + 4).unwrap_or(0) as usize;
            if target > at + 4 {
                if let Some(text) = string_at(bytes, target) {
                    found.push((at, target, text));
                }
            }
        }
        at += 4;
    }
    let Some(strings) = found.iter().map(|(_, target, _)| *target).min() else {
        return Vec::new();
    };
    found.into_iter().filter(|(at, _, _)| *at < strings).map(|(at, _, text)| (at, text)).collect()
}

fn pushes(bytes: &[u8]) -> Vec<(usize, String)> {
    let Some(header) = word(bytes, MAGIC.len()) else {
        return Vec::new();
    };
    [0, 4]
        .iter()
        .filter_map(|extra| MAGIC.len().checked_add(header as usize)?.checked_add(*extra))
        .filter(|code| *code < bytes.len())
        .map(|code| pushes_from(bytes, code))
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

#[derive(Clone, PartialEq)]
enum Kind {
    Ident,
    Name,
    Text,
}

#[derive(Clone)]
struct Item {
    at: usize,
    kind: Kind,
    text: String,
    speaker: String,
}

fn kind_of(text: &str) -> Kind {
    let file_like = text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '\\' | ':' | '#' | '@' | '$'));
    if file_like && !text.ends_with('.') {
        return Kind::Ident;
    }
    let short = !text.is_ascii() && text.chars().count() <= MAX_NAME;
    if short && !text.chars().any(|c| c.is_whitespace() || NOT_IN_NAMES.contains(c)) && text.chars().any(char::is_alphanumeric) {
        return Kind::Name;
    }
    Kind::Text
}

fn quoted(item: &Item) -> bool {
    item.kind == Kind::Text && item.text.starts_with(QUOTES)
}

fn is_voice(item: &Item) -> bool {
    item.kind == Kind::Ident && item.text.chars().any(|c| c.is_ascii_digit()) && item.text.chars().any(|c| c.is_ascii_alphabetic())
}

fn could_be_name(item: &Item) -> bool {
    match item.kind {
        Kind::Name => true,
        Kind::Ident => {
            item.text.chars().count() <= MAX_NAME && item.text.chars().all(|c| c.is_ascii_alphabetic() || matches!(c, '-' | '\'' | '.'))
        }
        Kind::Text => false,
    }
}

fn fits(name: &Item, line: &Item, gap: usize) -> bool {
    line.kind == Kind::Text && line.speaker.is_empty() && (gap == ADJACENT || (name.kind == Kind::Name && quoted(line)))
}

fn merge_names(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut index = 0;
    while index < items.len() {
        let item = &items[index];
        if could_be_name(item) {
            let gap_next = items.get(index + 1).map(|next| (next, next.at - item.at)).filter(|(next, gap)| fits(item, next, *gap)).map(|(_, gap)| gap);
            let gap_before = out.last().map(|last| (last, item.at - last.at)).filter(|(last, gap)| fits(item, last, *gap)).map(|(_, gap)| gap);
            match (gap_next, gap_before) {
                (Some(after), before) if before.map_or(true, |before| after <= before) => {
                    let mut line = items[index + 1].clone();
                    line.speaker = item.text.clone();
                    line.at = item.at;
                    out.push(line);
                    index += 2;
                    continue;
                }
                (_, Some(_)) => {
                    out.last_mut().unwrap().speaker = item.text.clone();
                    index += 1;
                    continue;
                }
                _ => {}
            }
        }
        out.push(item.clone());
        index += 1;
    }
    out
}

fn is_line(item: &Item) -> bool {
    item.kind != Kind::Ident
}

fn voices_follow_text(items: &[Item]) -> bool {
    let (mut named_after, mut named_before) = (0, 0);
    let (mut near_after, mut near_before) = (0, 0);
    for (index, item) in items.iter().enumerate().filter(|(_, item)| is_voice(item)) {
        let next = items[index + 1..].iter().take_while(|other| !is_voice(other)).find(|other| is_line(other));
        let prev = items[..index].iter().rev().take_while(|other| !is_voice(other)).find(|other| is_line(other));
        let key: String = item.text.chars().take_while(char::is_ascii_alphabetic).take(2).collect::<String>().to_lowercase();
        if key.len() == 2 {
            let spoken = |line: Option<&Item>| line.is_some_and(|line| line.speaker.to_lowercase().starts_with(&key));
            match (spoken(next), spoken(prev)) {
                (true, false) => named_after += 1,
                (false, true) => named_before += 1,
                _ => {}
            }
        }
        match (next.map(|next| next.at - item.at), prev.map(|prev| item.at - prev.at)) {
            (Some(n), Some(p)) if p < n => near_before += 1,
            (Some(n), Some(p)) if n < p => near_after += 1,
            (None, Some(_)) => near_before += 1,
            (Some(_), None) => near_after += 1,
            _ => {}
        }
    }
    if named_after + named_before > 0 {
        return named_before > named_after;
    }
    near_before > near_after * 2
}

fn voices_first(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    for item in items {
        if is_voice(&item) {
            let line = out.iter().rposition(|other| is_line(other) || is_voice(other));
            match line {
                Some(at) if !is_voice(&out[at]) => out.insert(at, item),
                _ => out.push(item),
            }
        } else {
            out.push(item);
        }
    }
    out
}

pub fn text(bytes: &[u8]) -> Option<String> {
    if !is_script(bytes) {
        return None;
    }
    let items: Vec<Item> = pushes(bytes)
        .into_iter()
        .map(|(at, text)| Item { at, kind: kind_of(&text), text, speaker: String::new() })
        .collect();
    let mut items = merge_names(items);
    if voices_follow_text(&items) {
        items = voices_first(items);
    }
    let lines: Vec<String> = items
        .into_iter()
        .map(|item| match item.kind {
            Kind::Ident => format!("@{}", item.text),
            _ if !item.speaker.is_empty() => format!("【{}】{}", item.speaker, item.text),
            _ => item.text,
        })
        .collect();
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    enum Op<'a> {
        Push(&'a str),
        Other,
    }

    fn script(ops: &[Op]) -> Vec<u8> {
        let mut code = Vec::new();
        let mut strings: Vec<u8> = Vec::new();
        let words: usize = ops.iter().map(|op| if matches!(op, Op::Push(_)) { 2 } else { 1 }).sum::<usize>() + 1;
        let base = words * 4;
        for op in ops {
            match op {
                Op::Push(text) => {
                    let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(text);
                    code.extend(PUSH_STRING.to_le_bytes());
                    code.extend(((base + strings.len()) as u32).to_le_bytes());
                    strings.extend(bytes.iter());
                    strings.push(0);
                }
                Op::Other => code.extend(0x7fu32.to_le_bytes()),
            }
        }
        code.extend(0u32.to_le_bytes());
        let mut out = MAGIC.to_vec();
        out.extend(4u32.to_le_bytes());
        out.extend(code);
        out.extend(strings);
        out
    }

    fn linked(bytes: &[u8]) -> std::collections::HashMap<String, crate::text::Line> {
        let text = text(bytes).unwrap();
        let stems: HashSet<String> = ["mei0001", "mei0002", "ksk0001"].iter().map(|s| s.to_string()).collect();
        crate::text::link(&[("01_start".into(), text)], &stems)
    }

    #[test]
    fn voice_before_line() {
        use Op::*;
        let bytes = script(&[
            Push("mei0001"), Other, Other, Push("芽衣"), Push("「おはよう」"), Other, Other, Other,
            Push("ksk0001"), Other, Other, Push("薫"), Push("「うん！」"), Other, Other, Other,
            Push("地の文です。"), Other, Other, Other,
            Push("mei0002"), Other, Other, Push("芽衣"), Push("「えへへ」"), Other,
        ]);
        let found = linked(&bytes);
        assert_eq!(found["mei0001"].text, "おはよう");
        assert_eq!(found["mei0001"].speaker, "芽衣");
        assert_eq!(found["ksk0001"].text, "うん！");
        assert_eq!(found["ksk0001"].speaker, "薫");
        assert_eq!(found["mei0002"].text, "えへへ");
    }

    #[test]
    fn voice_after_line() {
        use Op::*;
        let bytes = script(&[
            Push("「おはよう」"), Push("芽衣"), Other, Push("mei0001"), Other, Other, Other, Other,
            Push("「うん！」"), Push("薫"), Other, Push("ksk0001"), Other, Other, Other, Other,
            Push("「えへへ」"), Push("芽衣"), Other, Push("mei0002"), Other,
        ]);
        let found = linked(&bytes);
        assert_eq!(found["mei0001"].text, "おはよう");
        assert_eq!(found["mei0001"].speaker, "芽衣");
        assert_eq!(found["ksk0001"].text, "うん！");
        assert_eq!(found["ksk0001"].speaker, "薫");
        assert_eq!(found["mei0002"].text, "えへへ");
    }

    #[test]
    fn english_names_and_far_voices() {
        use Op::*;
        let bytes = script(&[
            Push("mei0001"), Other, Other, Other, Other, Other, Other, Other, Other, Other, Push("Mei"), Push("\"Good morning.\""), Other, Other,
            Push("ksk0001"), Other, Other, Other, Other, Other, Other, Other, Other, Other, Push("Kaoru"), Push("\"Yeah!\""), Other, Other,
            Push("mei0002"), Other, Other, Other, Other, Other, Other, Other, Other, Other, Push("Mei"), Push("\"Hehe.\""), Other,
        ]);
        let found = linked(&bytes);
        assert_eq!(found["mei0001"].text, "Good morning.");
        assert_eq!(found["mei0001"].speaker, "Mei");
        assert_eq!(found["ksk0001"].text, "Yeah!");
        assert_eq!(found["ksk0001"].speaker, "Kaoru");
        assert_eq!(found["mei0002"].speaker, "Mei");
    }

    #[test]
    fn not_a_script() {
        assert!(text(b"hello").is_none());
        assert!(text(&script(&[])).unwrap().is_empty());
    }
}
