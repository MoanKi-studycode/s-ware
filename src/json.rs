//! JSON vừa đủ để đọc và ghi các file S-ware tự lưu. Đọc được cả file của bản cũ.

use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Json {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

use Json::*;

static NOTHING: Json = Null;

impl Json {
    pub fn parse(s: &str) -> Option<Json> {
        let mut p = Parser { b: s.as_bytes(), at: 0 };
        let v = p.value(0)?;
        p.space();
        (p.at == p.b.len()).then_some(v)
    }
    /// Trường tên key. Thiếu thì trả về Null, để dữ liệu cũ hoặc hỏng không làm sập S-ware.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Map(m) => m.iter().find(|(k, _)| k == key).map_or(&NOTHING, |(_, v)| v),
            _ => &NOTHING,
        }
    }
    pub fn str(&self) -> &str {
        match self {
            Text(s) => s,
            _ => "",
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Num(n) => *n,
            _ => 0.0,
        }
    }
    pub fn int(&self) -> i64 {
        self.num() as i64
    }
    pub fn bool(&self) -> bool {
        *self == Bool(true)
    }
    pub fn list(&self) -> &[Json] {
        match self {
            List(l) => l,
            _ => &[],
        }
    }
    pub fn map(&self) -> &[(String, Json)] {
        match self {
            Map(m) => m,
            _ => &[],
        }
    }

    fn write(&self, out: &mut String) {
        match self {
            Null => out.push_str("null"),
            Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Num(n) if n.is_finite() => _ = write!(out, "{n}"),
            Num(_) => out.push('0'),
            Text(s) => quote(s, out),
            List(l) => {
                out.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            Map(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    quote(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

impl std::fmt::Display for Json {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut s = String::new();
        self.write(&mut s);
        f.write_str(&s)
    }
}

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Text(s.into())
    }
}
impl From<&String> for Json {
    fn from(s: &String) -> Json {
        Text(s.clone())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Json {
        Text(s)
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Bool(b)
    }
}
impl From<i64> for Json {
    fn from(n: i64) -> Json {
        Num(n as f64)
    }
}
impl From<f64> for Json {
    fn from(n: f64) -> Json {
        Num(n)
    }
}
impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(l: Vec<T>) -> Json {
        List(l.into_iter().map(Into::into).collect())
    }
}

pub fn obj<const N: usize>(fields: [(&str, Json); N]) -> Json {
    Map(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c < ' ' => _ = write!(out, "\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    b: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.b.get(self.at).is_some_and(|c| b" \t\r\n".contains(c)) {
            self.at += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let ok = self.b.get(self.at) == Some(&c);
        self.at += ok as usize;
        ok
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.b[self.at..].starts_with(w.as_bytes()).then(|| {
            self.at += w.len();
            v
        })
    }
    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > 64 {
            return None;
        }
        self.space();
        match *self.b.get(self.at)? {
            b'n' => self.word("null", Null),
            b't' => self.word("true", Bool(true)),
            b'f' => self.word("false", Bool(false)),
            b'"' => self.text().map(Text),
            b'[' => {
                self.at += 1;
                let mut l = vec![];
                if self.eat(b']') {
                    return Some(List(l));
                }
                loop {
                    l.push(self.value(depth + 1)?);
                    if self.eat(b']') {
                        return Some(List(l));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'{' => {
                self.at += 1;
                let mut m = vec![];
                if self.eat(b'}') {
                    return Some(Map(m));
                }
                loop {
                    self.space();
                    let k = self.text()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    m.push((k, self.value(depth + 1)?));
                    if self.eat(b'}') {
                        return Some(Map(m));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => {
                let start = self.at;
                while self.b.get(self.at).is_some_and(|c| b"+-.eE0123456789".contains(c)) {
                    self.at += 1;
                }
                std::str::from_utf8(&self.b[start..self.at]).ok()?.parse().ok().map(Num)
            }
        }
    }
    fn text(&mut self) -> Option<String> {
        if self.b.get(self.at) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        let mut out: Vec<u8> = vec![];
        loop {
            let c = *self.b.get(self.at)?;
            self.at += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.b.get(self.at)?;
                    self.at += 1;
                    let c = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let first = self.unit()?;
                            if (0xD800..0xDC00).contains(&first) && self.b[self.at..].starts_with(b"\\u") {
                                self.at += 2;
                                let second = self.unit()?;
                                char::decode_utf16([first, second]).next()?.unwrap_or('\u{FFFD}')
                            } else {
                                char::from_u32(first as u32).unwrap_or('\u{FFFD}')
                            }
                        }
                        c => c as char,
                    };
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                c => out.push(c),
            }
        }
    }
    fn unit(&mut self) -> Option<u16> {
        let s = std::str::from_utf8(self.b.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u16::from_str_radix(s, 16).ok()
    }
}

#[test]
fn round_trip() {
    let v =
        obj([("tên", "a\"b\\c\n\u{1}đ😀".into()), ("số", 1735689600123i64.into()), ("lẻ", 0.25.into()), ("rỗng", Null), ("mảng", vec![true, false].into())]);
    assert_eq!(Json::parse(&v.to_string()), Some(v));
    let v = Json::parse(r#" { "a" : [ 1 , -2.5e3 , "\u0111\ud83d\ude00\u003c" , {} , [] ] , "b":null } "#).unwrap();
    assert_eq!(v.get("a").list()[1].num(), -2500.0);
    assert_eq!(v.get("a").list()[2].str(), "đ😀<");
    assert_eq!(v.get("không có").get("cũng không").str(), "");
    for bad in ["", "{", "[1,]", "{\"a\"}", "1 2", "\"\\u12", "\"a", "nul", "{\"a\":1,}", "--"] {
        assert_eq!(Json::parse(bad), Option::None, "{bad}");
    }
    assert!(Json::parse(&"[".repeat(100_000)).is_none(), "lồng quá sâu không được làm tràn ngăn xếp");
}
