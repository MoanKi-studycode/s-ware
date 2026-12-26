//! Đọc XML vừa đủ cho khai báo tác vụ, bản kê của gói Store và nhật ký sự kiện.

pub enum Event<'a> {
    Open { name: &'a str, attrs: Vec<(&'a str, String)>, closed: bool },
    Close,
    Text(String),
}

/// Đọc lần lượt từng phần. None là hết; Some(Err) là dữ liệu hỏng.
pub struct Reader<'a> {
    s: &'a str,
    bad: bool,
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl<'a> Reader<'a> {
    pub fn new(s: &'a str) -> Self {
        Reader { s: s.trim_start_matches('\u{feff}'), bad: false }
    }

    fn next_event(&mut self) -> Option<Event<'a>> {
        for (open, close) in [("<!--", "-->"), ("<?", "?>"), ("<!DOCTYPE", ">")] {
            if self.s.starts_with(open) {
                self.s = &self.s[self.s.find(close)? + close.len()..];
                return Some(Event::Text(String::new()));
            }
        }
        if let Some(data) = self.s.strip_prefix("<![CDATA[") {
            let end = data.find("]]>")?;
            self.s = &data[end + 3..];
            return Some(Event::Text(data[..end].into()));
        }
        if self.s.starts_with("</") {
            self.s = &self.s[self.s.find('>')? + 1..];
            return Some(Event::Close);
        }
        if let Some(rest) = self.s.strip_prefix('<') {
            return self.open(rest);
        }
        let end = self.s.find('<').unwrap_or(self.s.len());
        let text = unescape(&self.s[..end])?;
        self.s = &self.s[end..];
        Some(Event::Text(text))
    }

    fn open(&mut self, rest: &'a str) -> Option<Event<'a>> {
        let end = rest.find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')?;
        let name = local(&rest[..end]);
        if name.is_empty() {
            return None;
        }
        let mut s = rest[end..].trim_start();
        let mut attrs = vec![];
        loop {
            for (mark, closed) in [("/>", true), (">", false)] {
                if let Some(after) = s.strip_prefix(mark) {
                    self.s = after;
                    return Some(Event::Open { name, attrs, closed });
                }
            }
            let (key, after) = s.split_once('=')?;
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let (value, after) = after[1..].split_once(quote)?;
            let key = key.trim();
            if key.is_empty() || key.contains(['<', '>', '"']) {
                return None;
            }
            attrs.push((local(key), unescape(value)?));
            s = after.trim_start();
        }
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Result<Event<'a>, ()>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.bad || self.s.is_empty() {
            return None;
        }
        let e = self.next_event().ok_or(());
        self.bad = e.is_err();
        Some(e)
    }
}

fn unescape(s: &str) -> Option<String> {
    let mut parts = s.split('&');
    let mut out = String::from(parts.next()?);
    for p in parts {
        let (name, rest) = p.split_once(';')?;
        out.push(match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            n => match (n.strip_prefix("#x"), n.strip_prefix('#')) {
                (Some(h), _) => char::from_u32(u32::from_str_radix(h, 16).ok()?)?,
                (_, Some(d)) => char::from_u32(d.parse().ok()?)?,
                _ => return None,
            },
        });
        out.push_str(rest);
    }
    Some(out)
}

/// Một phần tử cùng mọi thứ bên trong. Chỉ dùng cho tài liệu nhỏ.
#[derive(Default, Debug)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub kids: Vec<Node>,
}

impl Node {
    pub fn parse(s: &str) -> Option<Node> {
        let mut stack = vec![Node::default()];
        for e in Reader::new(s) {
            match e.ok()? {
                Event::Open { name, attrs, closed } => {
                    if stack.len() > 256 {
                        return None;
                    }
                    let attrs = attrs.into_iter().map(|(k, v)| (k.into(), v)).collect();
                    stack.push(Node { name: name.into(), attrs, ..Default::default() });
                    if !closed {
                        continue;
                    }
                }
                Event::Close => {}
                Event::Text(t) => {
                    stack.last_mut()?.text.push_str(&t);
                    continue;
                }
            }
            let done = stack.pop()?;
            stack.last_mut()?.kids.push(done);
        }
        if stack.len() != 1 {
            return None;
        }
        stack.pop()?.kids.pop()
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.kids.iter().filter(move |k| k.name == name)
    }
    /// Đi theo đường dẫn "A/B/C", lấy phần tử đầu tiên ở mỗi tầng.
    pub fn at(&self, path: &str) -> Option<&Node> {
        path.split('/').try_fold(self, |n, name| n.kids.iter().find(|k| k.name == name))
    }
    pub fn text_at(&self, path: &str) -> &str {
        self.at(path).map_or("", |n| &n.text)
    }
    pub fn attr(&self, name: &str) -> &str {
        self.attrs.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v)
    }
}

#[test]
fn reads_nested() {
    let n = Node::parse("<?xml version=\"1.0\"?><!-- <a> --><x:a b='1 &amp; 2' c=\"&#x111;\"><b>một</b><b/>&lt;<![CDATA[<i>]]></x:a>\n").unwrap();
    assert_eq!((n.name.as_str(), n.attr("b"), n.attr("c"), n.text.as_str()), ("a", "1 & 2", "đ", "<<i>"));
    assert_eq!((n.all("b").count(), n.text_at("b"), n.text_at("b/c")), (2, "một", ""));
    let good = "<a b=\"1\"><c>x</c></a>";
    for n in 0..good.len() {
        assert!(Node::parse(&good[..n]).is_none(), "{}", &good[..n]);
    }
    for bad in ["<a>&la;</a>", "</a>", "<a b></a>", "< a>", "<a", "<!--"] {
        assert!(Node::parse(bad).is_none(), "{bad}");
    }
    assert!(Node::parse(&"<a>".repeat(100_000)).is_none());
}
