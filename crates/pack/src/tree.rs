//! RON as a tree that keeps every name: struct names, enum variants, map keys and
//! literals exactly as written. War Packs are merged on this tree, then printed
//! back to RON for the engines to read with their own types.
//!
//! (The `ron` crate's own `Value` drops struct and variant names, so a merged
//! `Ridge(from: ..)` could no longer be read back as an enum.)

use std::fmt::Write;

/// A RON value.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A number, string, character, boolean or bare identifier (a unit variant
    /// such as `Infantry`, or `None`), exactly as written.
    Atom(String),
    /// `[a, b]`
    List(Vec<Node>),
    /// `{key: value}`
    Map(Vec<(Node, Node)>),
    /// `(a: 1)` or `Name(a: 1)`
    Struct { name: Option<String>, fields: Vec<(String, Node)> },
    /// `(1, 2)`, `Name(1, 2)` or `Some(x)`
    Tuple { name: Option<String>, items: Vec<Node> },
}

/// A syntax error, with the byte offset where it was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub offset: usize,
    pub message: String,
}

impl SyntaxError {
    /// 1-based line and column of the error in `src`.
    pub fn line_col(&self, src: &str) -> (usize, usize) {
        let before = &src[..self.offset.min(src.len())];
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        (line, col)
    }
}

/// Parses one RON document. Extension attributes (`#![enable(..)]`) are accepted
/// and dropped: engines always read with implicit `Some`.
pub fn parse(src: &str) -> Result<Node, SyntaxError> {
    let mut p = Parser { src, pos: 0 };
    p.skip_ws()?;
    while p.src[p.pos..].starts_with("#!") {
        match p.src[p.pos..].find(']') {
            Some(end) => p.pos += end + 1,
            None => return Err(p.error("unclosed attribute")),
        }
        p.skip_ws()?;
    }
    let node = p.value()?;
    p.skip_ws()?;
    if p.pos < src.len() {
        return Err(p.error("unexpected text after the value"));
    }
    Ok(node)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
}

impl Parser<'_> {
    fn error(&self, message: impl Into<String>) -> SyntaxError {
        SyntaxError { offset: self.pos, message: message.into() }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn rest(&self) -> &str {
        &self.src[self.pos..]
    }

    fn skip_ws(&mut self) -> Result<(), SyntaxError> {
        loop {
            let rest = self.rest();
            if let Some(c) = rest.chars().next()
                && c.is_whitespace()
            {
                self.pos += c.len_utf8();
            } else if rest.starts_with("//") {
                self.pos += rest.find('\n').unwrap_or(rest.len());
            } else if rest.starts_with("/*") {
                // Block comments nest in RON.
                let mut depth = 0usize;
                loop {
                    let rest = self.rest();
                    if rest.starts_with("/*") {
                        depth += 1;
                        self.pos += 2;
                    } else if rest.starts_with("*/") {
                        depth -= 1;
                        self.pos += 2;
                        if depth == 0 {
                            break;
                        }
                    } else if let Some(c) = rest.chars().next() {
                        self.pos += c.len_utf8();
                    } else {
                        return Err(self.error("unclosed comment"));
                    }
                }
            } else {
                return Ok(());
            }
        }
    }

    fn expect(&mut self, c: char) -> Result<(), SyntaxError> {
        self.skip_ws()?;
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(format!("expected `{c}`")))
        }
    }

    /// Skips whitespace and a comma; true if the closing `close` follows.
    fn after_item(&mut self, close: char) -> Result<bool, SyntaxError> {
        self.skip_ws()?;
        match self.peek() {
            Some(',') => {
                self.pos += 1;
                self.skip_ws()?;
                Ok(self.peek() == Some(close))
            }
            Some(c) if c == close => Ok(true),
            _ => Err(self.error(format!("expected `,` or `{close}`"))),
        }
    }

    fn value(&mut self) -> Result<Node, SyntaxError> {
        self.skip_ws()?;
        let rest = self.rest();
        let Some(c) = rest.chars().next() else { return Err(self.error("expected a value")) };
        match c {
            '[' => self.list(),
            '{' => self.map(),
            '(' => self.parens(None),
            '"' => self.string(),
            '\'' => self.char_lit(),
            'r' if rest.starts_with("r\"") || rest.starts_with("r#") => self.raw_string(),
            c if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' => Ok(self.number()),
            c if c.is_alphabetic() || c == '_' => {
                let name = self.ident();
                let save = self.pos;
                self.skip_ws()?;
                if self.peek() == Some('(') {
                    self.parens(Some(name))
                } else {
                    self.pos = save;
                    Ok(Node::Atom(name))
                }
            }
            _ => Err(self.error(format!("expected a value, found `{c}`"))),
        }
    }

    fn ident(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn number(&mut self) -> Node {
        let start = self.pos;
        let mut prev = ' ';
        while let Some(c) = self.peek() {
            let sign_ok = (c == '-' || c == '+') && (self.pos == start || prev == 'e' || prev == 'E');
            if c.is_alphanumeric() || c == '_' || c == '.' || sign_ok {
                self.pos += c.len_utf8();
                prev = c;
            } else {
                break;
            }
        }
        Node::Atom(self.src[start..self.pos].to_string())
    }

    fn string(&mut self) -> Result<Node, SyntaxError> {
        let start = self.pos;
        self.pos += 1;
        loop {
            match self.peek() {
                None => return Err(SyntaxError { offset: start, message: "unclosed string".into() }),
                Some('\\') => {
                    self.pos += 1;
                    if let Some(c) = self.peek() {
                        self.pos += c.len_utf8();
                    }
                }
                Some('"') => {
                    self.pos += 1;
                    return Ok(Node::Atom(self.src[start..self.pos].to_string()));
                }
                Some(c) => self.pos += c.len_utf8(),
            }
        }
    }

    fn raw_string(&mut self) -> Result<Node, SyntaxError> {
        let start = self.pos;
        self.pos += 1; // r
        let hashes = self.rest().chars().take_while(|&c| c == '#').count();
        self.pos += hashes;
        if self.peek() != Some('"') {
            return Err(self.error("expected `\"` in raw string"));
        }
        self.pos += 1;
        let close = format!("\"{}", "#".repeat(hashes));
        match self.rest().find(&close) {
            Some(end) => {
                self.pos += end + close.len();
                Ok(Node::Atom(self.src[start..self.pos].to_string()))
            }
            None => Err(SyntaxError { offset: start, message: "unclosed raw string".into() }),
        }
    }

    fn char_lit(&mut self) -> Result<Node, SyntaxError> {
        let start = self.pos;
        self.pos += 1;
        if self.peek() == Some('\\') {
            self.pos += 1;
        }
        match self.peek() {
            Some(c) => self.pos += c.len_utf8(),
            None => return Err(self.error("unclosed character")),
        }
        while let Some(c) = self.peek() {
            self.pos += c.len_utf8();
            if c == '\'' {
                return Ok(Node::Atom(self.src[start..self.pos].to_string()));
            }
        }
        Err(SyntaxError { offset: start, message: "unclosed character".into() })
    }

    fn list(&mut self) -> Result<Node, SyntaxError> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_ws()?;
        if self.peek() != Some(']') {
            loop {
                items.push(self.value()?);
                if self.after_item(']')? {
                    break;
                }
            }
        }
        self.expect(']')?;
        Ok(Node::List(items))
    }

    fn map(&mut self) -> Result<Node, SyntaxError> {
        self.expect('{')?;
        let mut entries = Vec::new();
        self.skip_ws()?;
        if self.peek() != Some('}') {
            loop {
                let key = self.value()?;
                self.expect(':')?;
                let value = self.value()?;
                entries.push((key, value));
                if self.after_item('}')? {
                    break;
                }
            }
        }
        self.expect('}')?;
        Ok(Node::Map(entries))
    }

    /// The contents of `( .. )`: named fields make a struct, anything else a tuple.
    fn parens(&mut self, name: Option<String>) -> Result<Node, SyntaxError> {
        self.expect('(')?;
        self.skip_ws()?;
        if self.peek() == Some(')') {
            self.pos += 1;
            return Ok(Node::Tuple { name, items: Vec::new() });
        }
        if self.starts_field() {
            let mut fields: Vec<(String, Node)> = Vec::new();
            loop {
                self.skip_ws()?;
                let at = self.pos;
                let field = self.ident();
                if field.is_empty() {
                    return Err(self.error("expected a field name"));
                }
                if fields.iter().any(|(f, _)| *f == field) {
                    return Err(SyntaxError { offset: at, message: format!("field `{field}` given twice") });
                }
                self.expect(':')?;
                fields.push((field, self.value()?));
                if self.after_item(')')? {
                    break;
                }
            }
            self.expect(')')?;
            Ok(Node::Struct { name, fields })
        } else {
            let mut items = Vec::new();
            loop {
                items.push(self.value()?);
                if self.after_item(')')? {
                    break;
                }
            }
            self.expect(')')?;
            Ok(Node::Tuple { name, items })
        }
    }

    /// Whether an identifier followed by a single `:` comes next.
    fn starts_field(&mut self) -> bool {
        let save = self.pos;
        let ok = match self.peek() {
            Some(c) if c.is_alphabetic() || c == '_' => {
                self.ident();
                self.skip_ws().is_ok() && self.rest().starts_with(':') && !self.rest().starts_with("::")
            }
            _ => false,
        };
        self.pos = save;
        ok
    }
}

impl Node {
    /// The value of the named field of a struct.
    pub fn field(&self, name: &str) -> Option<&Node> {
        match self {
            Node::Struct { fields, .. } => fields.iter().find(|(f, _)| f == name).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The text of a string literal, unescaped.
    pub fn as_str(&self) -> Option<String> {
        let Node::Atom(text) = self else { return None };
        if let Some(raw) = text.strip_prefix('r') {
            let hashes = raw.chars().take_while(|&c| c == '#').count();
            let inner = raw.get(hashes + 1..raw.len().checked_sub(hashes + 1)?)?;
            return Some(inner.to_string());
        }
        let inner = text.strip_prefix('"')?.strip_suffix('"')?;
        unescape(inner)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Node::Atom(t) if t == "true" => Some(true),
            Node::Atom(t) if t == "false" => Some(false),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Node]> {
        match self {
            Node::List(items) => Some(items),
            _ => None,
        }
    }

    /// A map key as text: a string's contents, or an identifier or number as written.
    pub fn key_text(&self) -> String {
        match self.as_str() {
            Some(s) => s,
            None => self.to_ron(),
        }
    }

    /// Merges `over` into `self`. Structs of the same name and maps merge key by
    /// key, recursively; anything else is replaced.
    pub fn merge(&mut self, over: Node) {
        match (self, over) {
            (Node::Struct { name: a, fields }, Node::Struct { name: b, fields: more }) if *a == b => {
                for (key, value) in more {
                    match fields.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, slot)) => slot.merge(value),
                        None => fields.push((key, value)),
                    }
                }
            }
            (Node::Map(entries), Node::Map(more)) => {
                for (key, value) in more {
                    match entries.iter_mut().find(|(k, _)| k.key_text() == key.key_text()) {
                        Some((_, slot)) => slot.merge(value),
                        None => entries.push((key, value)),
                    }
                }
            }
            (slot, over) => *slot = over,
        }
    }

    /// RON text for this value, indented for reading.
    pub fn to_ron(&self) -> String {
        let mut out = String::new();
        self.write_ron(&mut out, 0);
        out
    }

    fn write_ron(&self, out: &mut String, indent: usize) {
        if let Some(line) = self.inline() {
            out.push_str(&line);
            return;
        }
        let pad = "    ".repeat(indent + 1);
        let end = "    ".repeat(indent);
        match self {
            Node::Atom(t) => out.push_str(t),
            Node::List(items) => {
                out.push_str("[\n");
                for v in items {
                    out.push_str(&pad);
                    v.write_ron(out, indent + 1);
                    out.push_str(",\n");
                }
                let _ = write!(out, "{end}]");
            }
            Node::Map(entries) => {
                out.push_str("{\n");
                for (k, v) in entries {
                    out.push_str(&pad);
                    k.write_ron(out, indent + 1);
                    out.push_str(": ");
                    v.write_ron(out, indent + 1);
                    out.push_str(",\n");
                }
                let _ = write!(out, "{end}}}");
            }
            Node::Struct { name, fields } => {
                let _ = writeln!(out, "{}(", name.as_deref().unwrap_or(""));
                for (k, v) in fields {
                    let _ = write!(out, "{pad}{k}: ");
                    v.write_ron(out, indent + 1);
                    out.push_str(",\n");
                }
                let _ = write!(out, "{end})");
            }
            Node::Tuple { name, items } => {
                let _ = writeln!(out, "{}(", name.as_deref().unwrap_or(""));
                for v in items {
                    out.push_str(&pad);
                    v.write_ron(out, indent + 1);
                    out.push_str(",\n");
                }
                let _ = write!(out, "{end})");
            }
        }
    }

    /// The value on one line, if it is short enough to read that way.
    fn inline(&self) -> Option<String> {
        const WIDTH: usize = 100;
        let s = match self {
            Node::Atom(t) => return Some(t.clone()),
            Node::List(items) => format!("[{}]", join(items.iter().map(Node::inline))?),
            Node::Map(entries) => {
                let parts = entries.iter().map(|(k, v)| Some(format!("{}: {}", k.inline()?, v.inline()?)));
                format!("{{{}}}", join(parts)?)
            }
            Node::Struct { name, fields } => {
                let parts = fields.iter().map(|(k, v)| Some(format!("{k}: {}", v.inline()?)));
                format!("{}({})", name.as_deref().unwrap_or(""), join(parts)?)
            }
            Node::Tuple { name, items } => {
                format!("{}({})", name.as_deref().unwrap_or(""), join(items.iter().map(Node::inline))?)
            }
        };
        (s.len() <= WIDTH).then_some(s)
    }

    /// JSON for this value, for front-ends: structs and maps become objects (struct
    /// names are dropped), tuples and lists become arrays, `Some(x)` becomes `x`
    /// and `None` becomes `null`. Other identifiers become strings.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            Node::Atom(t) => {
                if let Some(s) = self.as_str() {
                    json_string(out, &s);
                } else if t == "true" || t == "false" {
                    out.push_str(t);
                } else if t == "None" {
                    out.push_str("null");
                } else if let Some(n) = parse_number(t) {
                    let _ = write!(out, "{n}");
                } else if let Some(c) = t.strip_prefix('\'').and_then(|c| c.strip_suffix('\'')) {
                    json_string(out, &unescape(c).unwrap_or_default());
                } else {
                    json_string(out, t);
                }
            }
            Node::List(items) | Node::Tuple { items, .. } => {
                if let Node::Tuple { name: Some(n), items } = self
                    && n == "Some"
                    && items.len() == 1
                {
                    return items[0].write_json(out);
                }
                out.push('[');
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write_json(out);
                }
                out.push(']');
            }
            Node::Map(entries) => {
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_string(out, &k.key_text());
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
            Node::Struct { fields, .. } => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_string(out, k);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

fn join(parts: impl Iterator<Item = Option<String>>) -> Option<String> {
    let parts: Option<Vec<String>> = parts.collect();
    Some(parts?.join(", "))
}

fn parse_number(t: &str) -> Option<f64> {
    let clean: String = t.chars().filter(|&c| c != '_').collect();
    let clean = clean.strip_prefix('+').unwrap_or(&clean);
    if let Some(hex) = clean.strip_prefix("0x") {
        return i64::from_str_radix(hex, 16).ok().map(|v| v as f64);
    }
    clean.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn unescape(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            'x' => {
                let hex: String = chars.by_ref().take(2).collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let hex: String = chars.by_ref().take_while(|&c| c != '}').collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"
        // A comment.
        #![enable(implicit_some)]
        (
            name: "The \"Brook\"",
            colour: "#b0302a", /* nested /* block */ comment */
            facing: (x: 0, y: -1),
            relief: [
                Ridge(from: (x: 400, y: 650), to: (x: 2800, y: 600), width: 700, height: 18),
                Hill(center: (x: 1600, y: 200), radius: 450, height: -1.5e2),
            ],
            terrain: {Open: (move_mult: 1.0), Woods: (move_mult: 0.5)},
            weapons: {"pilum": (lethality: [(0, 0.05), (70, 0)], ammo: Some(2), sign: 'x')},
            empty: (),
            raw: r#"say "hi""#,
            class: Infantry,
        )
    "##;

    #[test]
    fn round_trips_through_text() {
        let tree = parse(SAMPLE).unwrap();
        assert_eq!(parse(&tree.to_ron()).unwrap(), tree);
        assert_eq!(tree.field("name").unwrap().as_str().unwrap(), "The \"Brook\"");
        assert_eq!(tree.field("raw").unwrap().as_str().unwrap(), "say \"hi\"");
        let relief = tree.field("relief").unwrap().as_list().unwrap();
        assert!(matches!(&relief[0], Node::Struct { name: Some(n), .. } if n == "Ridge"));
        assert_eq!(relief[1].field("height"), Some(&Node::Atom("-1.5e2".into())));
        assert_eq!(tree.field("class"), Some(&Node::Atom("Infantry".into())));
    }

    #[test]
    fn reports_where_errors_are() {
        let src = "(\n  a: 1,\n  b: [1, 2\n)";
        let e = parse(src).unwrap_err();
        assert_eq!(e.line_col(src), (4, 1));
        assert!(parse("(a: 1, a: 2)").unwrap_err().message.contains("given twice"));
        assert!(parse("(a: 1) junk").is_err());
        assert!(parse("\"open").is_err());
    }

    #[test]
    fn merges_structs_and_maps_and_replaces_the_rest() {
        let mut base = parse(
            r#"(
                weapons: {"musket": (rate: 2, lethality: [(0, 0.06), (250, 0)])},
                units: {"guard": (name: "Guard", morale: 0.9, weapon: "musket")},
                relief: [Hill(height: 1)],
                ground: Hill(height: 1),
            )"#,
        )
        .unwrap();
        let over = parse(
            r#"(
                weapons: {"musket": (lethality: [(0, 0.05)]), "rifle": (rate: 1)},
                units: {"guard": (morale: 0.95)},
                relief: [Ridge(height: 2)],
                ground: Ridge(height: 2),
            )"#,
        )
        .unwrap();
        base.merge(over);
        let expected = parse(
            r#"(
                weapons: {"musket": (rate: 2, lethality: [(0, 0.05)]), "rifle": (rate: 1)},
                units: {"guard": (name: "Guard", morale: 0.95, weapon: "musket")},
                relief: [Ridge(height: 2)],
                ground: Ridge(height: 2),
            )"#,
        )
        .unwrap();
        assert_eq!(base, expected);
    }

    #[test]
    fn converts_to_json() {
        let tree = parse(SAMPLE).unwrap();
        let json = tree.to_json();
        assert!(json.contains(r#""name":"The \"Brook\"""#), "{json}");
        assert!(json.contains(r#""facing":{"x":0,"y":-1}"#), "{json}");
        assert!(json.contains(r#""terrain":{"Open":{"move_mult":1},"Woods":{"move_mult":0.5}}"#), "{json}");
        assert!(json.contains(r#""ammo":2"#), "{json}");
        assert!(json.contains(r#""height":-150"#), "{json}");
        assert!(json.contains(r#""class":"Infantry""#), "{json}");
    }
}
