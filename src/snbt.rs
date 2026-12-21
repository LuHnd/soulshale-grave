//! A small SNBT reader for the item components the gravestone menu shows: the host returns a
//! component as SNBT (`{text:"Excalibur",color:"aqua"}`, `{"minecraft:sharpness":5}`), while
//! `soulshale-ui` takes JSON text components and plain names. This is not a full NBT library;
//! it reads compounds, lists, strings, numbers with suffixes and booleans — everything item
//! components use.

use serde_json::{Map, Number, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Snbt {
    Compound(Vec<(String, Snbt)>),
    List(Vec<Snbt>),
    String(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

impl Snbt {
    fn lookup(&self, key: &str) -> Option<&Snbt> {
        match self {
            Snbt::Compound(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Snbt::Int(n) => Some(*n),
            Snbt::Float(f) if f.fract() == 0.0 => Some(*f as i64),
            Snbt::Bool(b) => Some(i64::from(*b)),
            _ => None,
        }
    }
}

/// Parses one SNBT value; `None` when the text is not complete SNBT.
pub fn parse(input: &str) -> Option<Snbt> {
    let mut parser = Parser {
        chars: input.chars().collect(),
        i: 0,
    };
    let value = parser.value(0)?;
    parser.skip_ws();
    (parser.i == parser.chars.len()).then_some(value)
}

struct Parser {
    chars: Vec<char>,
    i: usize,
}

const MAX_DEPTH: usize = 32;

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn eat(&mut self, want: char) -> bool {
        self.skip_ws();
        if self.peek() == Some(want) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Option<Snbt> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            '{' => {
                self.i += 1;
                self.compound(depth + 1)
            }
            '[' => {
                self.i += 1;
                self.list(depth + 1)
            }
            '"' | '\'' => self.quoted().map(Snbt::String),
            _ => self.bare_value(),
        }
    }

    fn compound(&mut self, depth: usize) -> Option<Snbt> {
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.i += 1;
            return Some(Snbt::Compound(entries));
        }
        loop {
            self.skip_ws();
            let key = match self.peek()? {
                '"' | '\'' => self.quoted()?,
                _ => {
                    let mut key = String::new();
                    while let Some(c) = self.peek() {
                        if matches!(c, ':' | ',' | '}' | '{' | '[' | ']' | '"' | '\'')
                            || c.is_whitespace()
                        {
                            break;
                        }
                        key.push(c);
                        self.i += 1;
                    }
                    if key.is_empty() {
                        return None;
                    }
                    key
                }
            };
            if !self.eat(':') {
                return None;
            }
            let value = self.value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            if self.eat(',') {
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.i += 1;
                    break;
                }
                continue;
            }
            if self.eat('}') {
                break;
            }
            return None;
        }
        Some(Snbt::Compound(entries))
    }

    fn list(&mut self, depth: usize) -> Option<Snbt> {
        let mut items = Vec::new();
        self.skip_ws();
        // Typed arrays (`[B;1B,2B]`, `[I;...]`, `[L;...]`) read as plain number lists.
        if let Some(prefix) = self.peek()
            && matches!(prefix, 'B' | 'I' | 'L')
        {
            let next = self.chars.get(self.i + 1).copied();
            if next == Some(';') {
                self.i += 2;
            }
        }
        self.skip_ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Some(Snbt::List(items));
        }
        loop {
            items.push(self.value(depth)?);
            self.skip_ws();
            if self.eat(',') {
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.i += 1;
                    break;
                }
                continue;
            }
            if self.eat(']') {
                break;
            }
            return None;
        }
        Some(Snbt::List(items))
    }

    fn quoted(&mut self) -> Option<String> {
        let quote = self.bump()?;
        let mut out = String::new();
        loop {
            let c = self.bump()?;
            if c == quote {
                return Some(out);
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            match self.bump()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                'u' => {
                    let mut hex = String::new();
                    for _ in 0..4 {
                        hex.push(self.bump()?);
                    }
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                other => out.push(other),
            }
        }
    }

    fn bare_value(&mut self) -> Option<Snbt> {
        let mut token = String::new();
        while let Some(c) = self.peek() {
            if matches!(c, ',' | ']' | '}' | '{' | '[' | ':' | '"' | '\'') || c.is_whitespace() {
                break;
            }
            token.push(c);
            self.i += 1;
        }
        if token.is_empty() {
            return None;
        }
        Some(bare_token(&token))
    }
}

fn bare_token(token: &str) -> Snbt {
    match token.to_ascii_lowercase().as_str() {
        "true" => return Snbt::Bool(true),
        "false" => return Snbt::Bool(false),
        _ => {}
    }
    let last = token.chars().last();
    let number = match last {
        Some('b' | 'B' | 's' | 'S' | 'l' | 'L') => {
            token[..token.len() - 1].parse::<i64>().ok().map(Snbt::Int)
        }
        Some('f' | 'F' | 'd' | 'D') => token[..token.len() - 1]
            .parse::<f64>()
            .ok()
            .map(Snbt::Float),
        _ => token.parse::<i64>().ok().map(Snbt::Int).or_else(|| {
            (token.contains('.') || token.contains('e') || token.contains('E'))
                .then(|| token.parse::<f64>().ok().map(Snbt::Float))
                .flatten()
        }),
    };
    number.unwrap_or_else(|| Snbt::String(token.to_owned()))
}

fn number(value: &Snbt) -> Option<Number> {
    match value {
        Snbt::Int(n) => Some(Number::from(*n)),
        Snbt::Float(f) => Number::from_f64(*f),
        Snbt::Bool(b) => Some(Number::from(i64::from(*b))),
        _ => None,
    }
}

/// A parsed SNBT tag as a JSON text component (`italic:0b` becomes `"italic":false`, lists and
/// nested components become arrays and objects).
fn text_json(value: &Snbt) -> Value {
    match value {
        Snbt::String(s) => Value::String(s.clone()),
        Snbt::Bool(b) => Value::Bool(*b),
        Snbt::List(items) => Value::Array(items.iter().map(text_json).collect()),
        Snbt::Compound(entries) => {
            let mut map = Map::new();
            for (key, value) in entries {
                let json = if matches!(
                    key.as_str(),
                    "italic" | "bold" | "underlined" | "strikethrough" | "obfuscated"
                ) {
                    match value {
                        Snbt::Int(n) => Value::Bool(*n != 0),
                        Snbt::Bool(b) => Value::Bool(*b),
                        other => text_json(other),
                    }
                } else {
                    text_json(value)
                };
                map.insert(key.clone(), json);
            }
            Value::Object(map)
        }
        other => number(other).map_or(Value::Null, Value::Number),
    }
}

/// A text component kept as SNBT as JSON that `soulshale-ui` can send as a name or lore line.
/// The outer component is usually a compound (`{text:"Steve",color:"gold"}`); older items and
/// JSON-built names keep a JSON string inside an SNBT string, which is unwrapped too.
pub fn text_component_json(snbt: &str) -> Option<Value> {
    let value = parse(snbt.trim())?;
    match value {
        Snbt::String(text) => match serde_json::from_str::<Value>(&text) {
            Ok(parsed @ (Value::Object(_) | Value::Array(_))) => Some(parsed),
            _ => Some(Value::String(text)),
        },
        Snbt::Compound(_) => Some(text_json(&value)),
        other => Some(text_json(&other)),
    }
}

/// Enchantment levels of an `enchantments` component as `(path, level)` pairs: the namespace is
/// dropped (`minecraft:sharpness` becomes `sharpness`), so the caller can build the vanilla
/// `enchantment.minecraft.<path>` translation key. Levels nested under `levels` are understood.
pub fn enchantments(snbt: &str) -> Vec<(String, i64)> {
    let Some(value) = parse(snbt.trim()) else {
        return Vec::new();
    };
    let entries = match &value {
        Snbt::Compound(entries) => entries,
        _ => return Vec::new(),
    };
    let levels = value.lookup("levels").and_then(|nested| match nested {
        Snbt::Compound(entries) => Some(entries),
        _ => None,
    });
    let entries = levels.unwrap_or(entries);
    let mut out = Vec::new();
    for (key, value) in entries {
        let Some(level) = value.as_i64() else {
            continue;
        };
        if level <= 0 {
            continue;
        }
        let path = key.rsplit_once(':').map_or(key.as_str(), |(_, path)| path);
        if !path.is_empty() {
            out.push((path.to_owned(), level));
        }
    }
    out
}

/// An integer component (`minecraft:damage`); `None` when it is not a single number.
pub fn int_value(snbt: &str) -> Option<i64> {
    match parse(snbt.trim())? {
        Snbt::Int(n) => Some(n),
        Snbt::Float(f) if f.fract() == 0.0 => Some(f as i64),
        Snbt::Bool(b) => Some(i64::from(b)),
        _ => None,
    }
}

/// A boolean component (`minecraft:enchantment_glint_override`): `true`/`false` or a number
/// where anything but 0 is true.
pub fn bool_value(snbt: &str) -> Option<bool> {
    match parse(snbt.trim())? {
        Snbt::Bool(b) => Some(b),
        Snbt::Int(n) => Some(n != 0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_text_components() {
        assert_eq!(
            text_component_json(r#"{text:"Excalibur",color:"aqua",italic:0b}"#),
            Some(json!({"text": "Excalibur", "color": "aqua", "italic": false}))
        );
        assert_eq!(
            text_component_json(r#"{text:"Hi",bold:1b,extra:[{text:"!"}],with:["x"]}"#),
            Some(json!({
                "text": "Hi",
                "bold": true,
                "extra": [{"text": "!"}],
                "with": ["x"]
            }))
        );
        // A name stored as a JSON text inside an SNBT string is unwrapped.
        assert_eq!(
            text_component_json(r#""{\"text\":\"Excalibur\",\"color\":\"aqua\"}""#),
            Some(json!({"text": "Excalibur", "color": "aqua"}))
        );
        // A plain string stays a plain component.
        assert_eq!(
            text_component_json(r#""Excalibur""#),
            Some(Value::String("Excalibur".to_owned()))
        );
        assert!(text_component_json("not snbt").is_none());
    }

    #[test]
    fn reads_enchantments() {
        assert_eq!(
            enchantments(r#"{"minecraft:efficiency":5,"minecraft:fortune":3}"#),
            vec![("efficiency".to_owned(), 5), ("fortune".to_owned(), 3)]
        );
        assert_eq!(
            enchantments(r#"{levels:{"minecraft:protection":4},show_in_tooltip:1b}"#),
            vec![("protection".to_owned(), 4)]
        );
        // Non-enchantment maps and broken text give nothing.
        assert!(enchantments(r#"{levels:{}}"#).is_empty());
        assert!(enchantments(r#"{text:"x"}"#).is_empty());
        assert!(enchantments("{").is_empty());
    }

    #[test]
    fn reads_numbers_and_booleans() {
        assert_eq!(int_value("5"), Some(5));
        assert_eq!(int_value("5b"), Some(5));
        assert_eq!(int_value("-12L"), Some(-12));
        assert_eq!(int_value("1.5"), None);
        assert_eq!(bool_value("true"), Some(true));
        assert_eq!(bool_value("0b"), Some(false));
        assert_eq!(bool_value("1b"), Some(true));
        assert_eq!(bool_value(r#""true""#), None);
    }

    #[test]
    fn parses_lists_and_typed_arrays() {
        let value = parse("[I;1,2,3]").unwrap();
        assert_eq!(
            value,
            Snbt::List(vec![Snbt::Int(1), Snbt::Int(2), Snbt::Int(3)])
        );
        let value = parse(r#"["a", 2, {k:"v"}]"#).unwrap();
        assert_eq!(
            value,
            Snbt::List(vec![
                Snbt::String("a".to_owned()),
                Snbt::Int(2),
                Snbt::Compound(vec![("k".to_owned(), Snbt::String("v".to_owned()))])
            ])
        );
        assert!(parse("[1,2").is_none());
        assert!(parse("{a:}").is_none());
        assert!(parse("1 2").is_none());
    }
}
