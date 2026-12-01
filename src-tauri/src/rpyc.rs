use std::collections::HashSet;
use std::io::Read;

use crate::pickle::{self, Value};

const MAGIC: &[u8] = b"RENPY RPC2";
const MAX_DEPTH: usize = 400;

pub fn is_rpyc(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

fn slot(bytes: &[u8], wanted: u32) -> Option<&[u8]> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut at = MAGIC.len();
    loop {
        let (id, start, length) = (word(at)?, word(at + 4)? as usize, word(at + 8)? as usize);
        if id == 0 {
            return None;
        }
        if id == wanted {
            return bytes.get(start..start.checked_add(length)?);
        }
        at += 12;
    }
}

fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            '\n' if depth == 0 => out.push(' '),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}').to_string()
}

fn walk(value: &Value, lines: &mut Vec<String>, seen: &mut HashSet<usize>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match value {
        Value::Object(object) => {
            if !seen.insert(std::rc::Rc::as_ptr(object) as usize) {
                return;
            }
            let class = object.borrow().class.clone();
            if class.ends_with(".Say") {
                let what = value.attr("what").and_then(|what| what.str().map(clean)).unwrap_or_default();
                let who = value.attr("who").and_then(|who| who.str().map(str::to_string)).unwrap_or_default();
                if !what.is_empty() {
                    lines.push(if who.is_empty() { what } else { format!("【{who}】{what}") });
                }
                return;
            }
            if class.ends_with(".UserStatement") {
                if let Some(line) = value.attr("line").and_then(|line| line.str().map(str::to_string)) {
                    if line.trim_start().starts_with("voice ") {
                        lines.push(format!("@{}", line.trim()));
                    }
                }
                return;
            }
            let (state, args, items, pairs) = {
                let object = object.borrow();
                (object.state.clone(), object.args.clone(), object.items.clone(), object.pairs.clone())
            };
            for arg in &args {
                walk(arg, lines, seen, depth + 1);
            }
            if let Some(state) = state {
                walk_state(&state, lines, seen, depth + 1);
            }
            for item in &items {
                walk(item, lines, seen, depth + 1);
            }
            for (_, item) in &pairs {
                walk(item, lines, seen, depth + 1);
            }
        }
        Value::List(_) | Value::Tuple(_) => {
            for item in value.items() {
                walk(&item, lines, seen, depth + 1);
            }
        }
        Value::Dict(_) => walk_state(value, lines, seen, depth),
        _ => {}
    }
}

fn walk_state(state: &Value, lines: &mut Vec<String>, seen: &mut HashSet<usize>, depth: usize) {
    let parts = match state {
        Value::Tuple(parts) => parts.as_ref().clone(),
        other => vec![other.clone()],
    };
    for part in parts {
        match &part {
            Value::Dict(_) => {
                for (key, item) in part.pairs() {
                    if key.str() != Some("next") {
                        walk(&item, lines, seen, depth + 1);
                    }
                }
            }
            other => walk(other, lines, seen, depth + 1),
        }
    }
}

pub fn text(bytes: &[u8]) -> Option<String> {
    if !is_rpyc(bytes) {
        return None;
    }
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(slot(bytes, 1)?).read_to_end(&mut raw).ok()?;
    let tree = pickle::load(&raw).ok()?;
    let mut lines = Vec::new();
    walk(&tree, &mut lines, &mut HashSet::new(), 0);
    Some(lines.join("\n"))
}
