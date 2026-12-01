use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Value {
    None,
    Bool(bool),
    Int(i64),
    Float(#[allow(dead_code)] f64),
    Str(Rc<str>),
    Bytes(Rc<[u8]>),
    Tuple(Rc<Vec<Value>>),
    List(Rc<RefCell<Vec<Value>>>),
    Dict(Rc<RefCell<Vec<(Value, Value)>>>),
    Class(Rc<str>),
    Object(Rc<RefCell<Object>>),
}

#[derive(Debug, Default)]
pub struct Object {
    pub class: Rc<str>,
    pub args: Vec<Value>,
    pub state: Option<Value>,
    pub items: Vec<Value>,
    pub pairs: Vec<(Value, Value)>,
}

impl Value {
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(value) => Some(*value),
            Value::Bool(value) => Some(*value as i64),
            _ => None,
        }
    }

    pub fn items(&self) -> Vec<Value> {
        match self {
            Value::Tuple(items) => items.as_ref().clone(),
            Value::List(items) => items.borrow().clone(),
            Value::Object(object) => {
                let object = object.borrow();
                if !object.items.is_empty() {
                    object.items.clone()
                } else {
                    object.args.first().map(Value::items).unwrap_or_default()
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn pairs(&self) -> Vec<(Value, Value)> {
        match self {
            Value::Dict(pairs) => pairs.borrow().clone(),
            Value::Object(object) => object.borrow().pairs.clone(),
            _ => Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub fn class(&self) -> Option<Rc<str>> {
        match self {
            Value::Object(object) => Some(object.borrow().class.clone()),
            _ => None,
        }
    }

    pub fn attr(&self, name: &str) -> Option<Value> {
        let Value::Object(object) = self else {
            return None;
        };
        let state = object.borrow().state.clone()?;
        let mut dicts = vec![state.clone()];
        if let Value::Tuple(parts) = &state {
            dicts = parts.as_ref().clone();
        }
        dicts
            .iter()
            .flat_map(Value::pairs)
            .find(|(key, _)| key.str() == Some(name))
            .map(|(_, value)| value)
    }
}

fn eq_key(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Int(a), Value::Int(b)) => a == b,
        _ => false,
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(count).filter(|end| *end <= self.data.len()).ok_or("The pickle ends early.")?;
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn uint(&mut self, size: usize) -> Result<u64, String> {
        let bytes = self.take(size)?;
        Ok(bytes.iter().rev().fold(0u64, |value, byte| (value << 8) | *byte as u64))
    }

    fn line(&mut self) -> Result<&'a str, String> {
        let rest = &self.data[self.at..];
        let end = rest.iter().position(|b| *b == b'\n').ok_or("The pickle ends early.")?;
        self.at += end + 1;
        std::str::from_utf8(&rest[..end]).map_err(|_| "Bad text in the pickle.".to_string())
    }
}

fn text(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into())
}

fn signed(bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let mut value: i64 = 0;
    for (index, byte) in bytes.iter().enumerate().take(8) {
        value |= (*byte as i64) << (8 * index);
    }
    if bytes.len() < 8 && bytes[bytes.len() - 1] & 0x80 != 0 {
        value -= 1i64 << (8 * bytes.len());
    }
    value
}

const MAX_MEMO: usize = 50_000_000;

pub fn load(data: &[u8]) -> Result<Value, String> {
    let mut input = Reader { data, at: 0 };
    let mut stack: Vec<Value> = Vec::new();
    let mut marks: Vec<usize> = Vec::new();
    let mut memo: Vec<Option<Value>> = Vec::new();
    let pop = |stack: &mut Vec<Value>| stack.pop().ok_or_else(|| "The pickle's stack ran out.".to_string());
    let put = |memo: &mut Vec<Option<Value>>, index: usize, value: Value| -> Result<(), String> {
        if index > MAX_MEMO {
            return Err("The pickle is too large.".into());
        }
        if memo.len() <= index {
            memo.resize(index + 1, None);
        }
        memo[index] = Some(value);
        Ok(())
    };
    loop {
        let op = input.byte()?;
        match op {
            0x80 => {
                input.byte()?;
            }
            0x95 => {
                input.take(8)?;
            }
            b'.' => return pop(&mut stack),
            b'(' => marks.push(stack.len()),
            b'0' => {
                pop(&mut stack)?;
            }
            b'1' => {
                let mark = marks.pop().ok_or("Missing mark.")?;
                stack.truncate(mark);
            }
            b'2' => {
                let top = stack.last().cloned().ok_or("The pickle's stack ran out.")?;
                stack.push(top);
            }
            b'N' => stack.push(Value::None),
            0x88 => stack.push(Value::Bool(true)),
            0x89 => stack.push(Value::Bool(false)),
            b'J' => {
                let bytes = input.take(4)?;
                stack.push(Value::Int(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as i64));
            }
            b'K' => stack.push(Value::Int(input.byte()? as i64)),
            b'M' => stack.push(Value::Int(input.uint(2)? as i64)),
            0x8a => {
                let size = input.byte()? as usize;
                stack.push(Value::Int(signed(input.take(size)?)));
            }
            0x8b => {
                let size = input.uint(4)? as usize;
                stack.push(Value::Int(signed(input.take(size)?)));
            }
            b'G' => {
                let bytes = input.take(8)?;
                let mut array = [0u8; 8];
                array.copy_from_slice(bytes);
                stack.push(Value::Float(f64::from_be_bytes(array)));
            }
            b'I' | b'L' => {
                let line = input.line()?.trim_end_matches('L');
                stack.push(match line {
                    "01" => Value::Bool(true),
                    "00" => Value::Bool(false),
                    _ => Value::Int(line.parse().unwrap_or(0)),
                });
            }
            b'F' => stack.push(Value::Float(input.line()?.parse().unwrap_or(0.0))),
            b'V' => stack.push(Value::Str(input.line()?.into())),
            b'S' => stack.push(Value::Str(input.line()?.trim_matches(['\'', '"']).into())),
            b'X' => {
                let size = input.uint(4)? as usize;
                stack.push(text(input.take(size)?));
            }
            0x8c => {
                let size = input.byte()? as usize;
                stack.push(text(input.take(size)?));
            }
            0x8d => {
                let size = input.uint(8)? as usize;
                stack.push(text(input.take(size)?));
            }
            b'T' => {
                let size = input.uint(4)? as usize;
                stack.push(text(input.take(size)?));
            }
            b'U' => {
                let size = input.byte()? as usize;
                stack.push(text(input.take(size)?));
            }
            b'B' | 0x8e | 0x96 | b'C' => {
                let size = match op {
                    b'C' => input.byte()? as usize,
                    b'B' => input.uint(4)? as usize,
                    _ => input.uint(8)? as usize,
                };
                stack.push(Value::Bytes(input.take(size)?.into()));
            }
            b']' => stack.push(Value::List(Rc::new(RefCell::new(Vec::new())))),
            b'}' => stack.push(Value::Dict(Rc::new(RefCell::new(Vec::new())))),
            b')' => stack.push(Value::Tuple(Rc::new(Vec::new()))),
            0x8f => stack.push(Value::List(Rc::new(RefCell::new(Vec::new())))),
            b'l' | b't' | 0x91 => {
                let mark = marks.pop().ok_or("Missing mark.")?;
                let items = stack.split_off(mark);
                stack.push(if op == b't' { Value::Tuple(Rc::new(items)) } else { Value::List(Rc::new(RefCell::new(items))) });
            }
            b'd' => {
                let mark = marks.pop().ok_or("Missing mark.")?;
                let items = stack.split_off(mark);
                let pairs = items.chunks(2).filter(|pair| pair.len() == 2).map(|pair| (pair[0].clone(), pair[1].clone())).collect();
                stack.push(Value::Dict(Rc::new(RefCell::new(pairs))));
            }
            0x85..=0x87 => {
                let count = (op - 0x84) as usize;
                if stack.len() < count {
                    return Err("The pickle's stack ran out.".into());
                }
                let items = stack.split_off(stack.len() - count);
                stack.push(Value::Tuple(Rc::new(items)));
            }
            b'a' | b'e' | 0x90 => {
                let items = if op == b'a' {
                    vec![pop(&mut stack)?]
                } else {
                    let mark = marks.pop().ok_or("Missing mark.")?;
                    stack.split_off(mark)
                };
                match stack.last().ok_or("The pickle's stack ran out.")? {
                    Value::List(list) => list.borrow_mut().extend(items),
                    Value::Object(object) => object.borrow_mut().items.extend(items),
                    _ => {}
                }
            }
            b's' | b'u' => {
                let items = if op == b's' {
                    let value = pop(&mut stack)?;
                    let key = pop(&mut stack)?;
                    vec![key, value]
                } else {
                    let mark = marks.pop().ok_or("Missing mark.")?;
                    stack.split_off(mark)
                };
                let pairs: Vec<(Value, Value)> = items.chunks(2).filter(|pair| pair.len() == 2).map(|pair| (pair[0].clone(), pair[1].clone())).collect();
                match stack.last().ok_or("The pickle's stack ran out.")? {
                    Value::Dict(dict) => {
                        let mut dict = dict.borrow_mut();
                        for (key, value) in pairs {
                            match dict.iter_mut().find(|(old, _)| eq_key(old, &key)) {
                                Some(slot) => slot.1 = value,
                                None => dict.push((key, value)),
                            }
                        }
                    }
                    Value::Object(object) => object.borrow_mut().pairs.extend(pairs),
                    _ => {}
                }
            }
            0x94 => {
                let top = stack.last().cloned().ok_or("The pickle's stack ran out.")?;
                let index = memo.len();
                put(&mut memo, index, top)?;
            }
            b'q' | b'r' | b'p' => {
                let index = match op {
                    b'q' => input.byte()? as usize,
                    b'r' => input.uint(4)? as usize,
                    _ => input.line()?.parse().map_err(|_| "Bad memo index.")?,
                };
                let top = stack.last().cloned().ok_or("The pickle's stack ran out.")?;
                put(&mut memo, index, top)?;
            }
            b'h' | b'j' | b'g' => {
                let index = match op {
                    b'h' => input.byte()? as usize,
                    b'j' => input.uint(4)? as usize,
                    _ => input.line()?.parse().map_err(|_| "Bad memo index.")?,
                };
                let value = memo.get(index).cloned().flatten().ok_or("The pickle refers to something missing.")?;
                stack.push(value);
            }
            b'c' => {
                let module = input.line()?.to_string();
                let name = input.line()?;
                stack.push(Value::Class(format!("{module}.{name}").into()));
            }
            0x93 => {
                let name = pop(&mut stack)?;
                let module = pop(&mut stack)?;
                stack.push(Value::Class(format!("{}.{}", module.str().unwrap_or("?"), name.str().unwrap_or("?")).into()));
            }
            b'R' | 0x81 | 0x92 => {
                if op == 0x92 {
                    pop(&mut stack)?;
                }
                let args = pop(&mut stack)?.items();
                let class = match pop(&mut stack)? {
                    Value::Class(name) => name,
                    _ => "?".into(),
                };
                let (class, args) = match (&*class, args.first()) {
                    ("copy_reg._reconstructor" | "copyreg._reconstructor" | "copyreg.__newobj__", Some(Value::Class(real))) => (real.clone(), args[1..].to_vec()),
                    _ => (class, args),
                };
                stack.push(Value::Object(Rc::new(RefCell::new(Object { class, args, ..Default::default() }))));
            }
            b'b' => {
                let state = pop(&mut stack)?;
                if let Some(Value::Object(object)) = stack.last() {
                    object.borrow_mut().state = Some(state);
                }
            }
            _ => return Err(format!("Unsupported pickle opcode 0x{op:02x}.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_protocol_5_index() {
        let data = b"\x80\x05\x95\x18\x00\x00\x00\x00\x00\x00\x00}\x94\x8c\x05a.png\x94]\x94K\x01K\x02C\x00\x94\x87\x94as.";
        let value = load(data).unwrap();
        let pairs = value.pairs();
        assert_eq!(pairs[0].0.str(), Some("a.png"));
        let entry = pairs[0].1.items()[0].items();
        assert_eq!(entry[0].int(), Some(1));
        assert_eq!(entry[1].int(), Some(2));
    }

    #[test]
    fn objects_keep_their_state() {
        let data = b"\x80\x02crenpy.ast\nSay\nq\x00)Rq\x01N}q\x02X\x04\x00\x00\x00whatq\x03X\x02\x00\x00\x00hiq\x04s\x86q\x05b.";
        let value = load(data).unwrap();
        assert_eq!(value.class().as_deref(), Some("renpy.ast.Say"));
        assert_eq!(value.attr("what").unwrap().str(), Some("hi"));
    }
}
