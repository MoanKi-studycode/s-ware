//! Câu chữ của S-ware. Mỗi thứ tiếng một file chữ thuần, mỗi dòng một câu, để sửa câu chữ không cần biết lập trình.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

const CODES: [&str; 2] = ["vi", "en"];
const TEXTS: [&str; 2] = [include_str!("vi.txt"), include_str!("en.txt")];

type Table = Vec<(&'static str, &'static str)>; // xếp theo khóa để tìm nhanh

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn table(i: usize) -> &'static Table {
    static TABLES: [OnceLock<Table>; 2] = [const { OnceLock::new() }; 2];
    TABLES[i].get_or_init(|| {
        let mut t: Table = TEXTS[i]
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once(" = "))
            .map(|(k, v)| {
                // Câu nhiều dòng rất ít, nên chỉ những câu đó phải chép ra.
                (k, if v.contains("\\n") { &*v.replace("\\n", "\n").leak() } else { v })
            })
            .collect();
        t.sort_unstable_by_key(|(k, _)| *k);
        t
    })
}

fn find(i: usize, key: &str) -> Option<&'static str> {
    let t = table(i);
    t.binary_search_by_key(&key, |(k, _)| k).ok().map(|at| t[at].1)
}

/// Đổi ngôn ngữ. Mã lạ thì về tiếng Việt.
pub fn set(code: &str) {
    CURRENT.store(CODES.iter().position(|c| *c == code).unwrap_or(0), Ordering::Relaxed);
}

pub fn known(code: &str) -> bool {
    CODES.contains(&code)
}

pub fn vietnamese() -> bool {
    CURRENT.load(Ordering::Relaxed) == 0
}

/// Câu ứng với khóa. Thiếu thì hiện chính cái khóa, để thấy ngay mà sửa.
pub fn tr(key: &str) -> &'static str {
    maybe(key).unwrap_or_else(|| &*key.to_string().leak())
}

/// Như `tr`, nhưng thiếu là chuyện bình thường, ví dụ tên dễ hiểu của tiến trình.
pub fn maybe(key: &str) -> Option<&'static str> {
    find(CURRENT.load(Ordering::Relaxed), key)
}

/// Điền args vào {0}, {1}... Chỉ quét mẫu một lần, nên chữ được điền vào có dấu ngoặc cũng không sao.
pub fn fill(pattern: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(pattern.len() + 32);
    let mut rest = pattern;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let b = rest.as_bytes();
        match b.get(at + 1).filter(|d| d.is_ascii_digit() && b.get(at + 2) == Some(&b'}')) {
            Some(d) => {
                out.push_str(args.get((d - b'0') as usize).map_or("", |s| s));
                rest = &rest[at + 3..];
            }
            None => {
                out.push('{');
                rest = &rest[at + 1..];
            }
        }
    }
    out + rest
}

/// `tf!("khóa", a, b)` điền a và b vào câu.
macro_rules! tf {
    ($key:expr, $($arg:expr),+ $(,)?) => {
        $crate::lang::say($key, &[$($arg.to_string()),+])
    };
}

/// Điền một câu. Tiếng Anh cần câu riêng khi số đầu tiên là 1.
pub fn say(key: &str, args: &[String]) -> String {
    let one = if args[0] == "1" { maybe(&format!("{key}.one")) } else { None };
    fill(one.unwrap_or_else(|| tr(key)), args)
}

/// Dịch tên thao tác đã lưu trong nhật ký, kể cả khi lúc lưu đang dùng thứ tiếng khác.
pub fn title(saved: &str) -> String {
    (0..TEXTS.len()).flat_map(table).find(|(k, v)| k.starts_with("say.titles.") && *v == saved).map_or_else(|| saved.to_string(), |(k, _)| tr(k).into())
}

// ---- Số ----

/// Số có dấu ngăn hàng nghìn theo cách viết của từng thứ tiếng.
pub fn number(v: f64, digits: usize) -> String {
    let (group, point) = if vietnamese() { ('.', ',') } else { (',', '.') };
    let s = format!("{:.*}", digits, v.abs());
    let (whole, part) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::with_capacity(s.len() + 6);
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('-');
    }
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(group);
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push(point);
        out.push_str(part);
    }
    out
}

pub fn percent(v: f64) -> String {
    number(v, usize::from(v != 0.0 && v < 9.95)) + "%"
}

pub fn bytes(v: f64) -> String {
    let (mut x, mut i) = (v / 1024.0, 0);
    while x >= 1000.0 && i < 3 {
        x /= 1024.0;
        i += 1;
    }
    number(x, usize::from(x < 100.0 && i > 0)) + [" KB", " MB", " GB", " TB"][i]
}

pub fn speed(v: f64) -> String {
    bytes(v) + "/s"
}

/// Tốc độ mạng, v tính bằng byte mỗi giây.
pub fn bits(v: f64) -> String {
    let x = v * 8.0;
    if x >= 1e9 {
        number(x / 1e9, 1) + " Gbps"
    } else if x >= 1e6 {
        number(x / 1e6, usize::from(x < 1e7)) + " Mbps"
    } else {
        number(x / 1e3, 0) + " Kbps"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn places(s: &str) -> BTreeSet<char> {
        s.match_indices('{').filter_map(|(i, _)| s[i + 1..].chars().next()).filter(char::is_ascii_digit).collect()
    }

    #[test]
    fn both_languages_match() {
        let [vi, en] = [0, 1].map(|i| table(i).iter().copied().collect::<BTreeMap<_, _>>());
        assert_eq!((vi.len(), en.len()), (table(0).len(), table(1).len()), "có khóa bị lặp");
        for (k, v) in &vi {
            let e = en.get(k).unwrap_or_else(|| panic!("en.txt thiếu {k}"));
            assert_eq!(places(v), places(e), "{k}: chỗ điền khác nhau");
        }
        for (k, v) in &en {
            let base = k.strip_suffix(".one").unwrap_or(k);
            assert!(vi.contains_key(base), "vi.txt thiếu {base}");
            assert!(!v.is_empty(), "{k} trống");
        }
        for (i, text) in TEXTS.iter().enumerate() {
            let lines = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).count();
            assert_eq!(lines, table(i).len(), "có dòng thiếu dấu bằng trong {}.txt", CODES[i]);
        }
    }

    /// Khóa viết thẳng trong mã phải có câu, nếu không người dùng sẽ thấy cái khóa.
    #[test]
    fn every_key_in_the_code_exists() {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else if e.path().extension().is_some_and(|x| x == "rs") {
                    out.push((e.path().display().to_string(), std::fs::read_to_string(e.path()).unwrap()));
                }
            }
        }
        let mut files = vec![];
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        for (file, text) in files.iter().filter(|(f, _)| !f.ends_with("mod.rs") || !f.contains("lang")) {
            for open in ["tr(\"", "tf!(\"", "lang::count(\"", "maybe(\""] {
                // Bỏ qua hàm khác có tên kết thúc giống vậy, như clean_str(.
                let alone = |at: usize| !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                for (at, _) in text.match_indices(open).filter(|(at, _)| alone(*at)) {
                    let key = text[at + open.len()..].split('"').next().unwrap();
                    assert!(find(0, key).is_some(), "{file}: không có câu {key:?}");
                }
            }
            // Khóa ghép lúc chạy thì ít nhất phần đầu phải có thật.
            for open in ["tr(&format!(\"", "maybe(&format!(\""] {
                for (at, _) in text.match_indices(open) {
                    let start = text[at + open.len()..].split(['{', '"']).next().unwrap();
                    assert!(table(0).iter().any(|(k, _)| k.starts_with(start)), "{file}: không có câu nào bắt đầu bằng {start:?}");
                }
            }
        }
    }

    #[test]
    fn filling() {
        let one = |n: usize| say("check.busy", &[n.to_string()]);
        assert!(one(1) != one(2).replace('2', "1") || vietnamese(), "tiếng Anh phải có câu riêng cho số 1");
        assert_eq!(fill("{0} và {1}, {2}{", &["{1}".into(), "b".into()]), "{1} và b, {");
    }

    #[test]
    fn numbers() {
        assert_eq!((number(1234567.0, 0), number(0.25, 1), number(-0.01, 1)), ("1.234.567".into(), "0,2".into(), "0,0".into()));
        assert_eq!((bytes(3.0 * (1u64 << 30) as f64), bytes(600.0), bytes(1010.0 * 1048576.0)), ("3,0 GB".into(), "1 KB".into(), "1,0 GB".into()));
        assert_eq!((percent(0.0), percent(3.25), percent(9.97)), ("0%".into(), "3,2%".into(), "10%".into()));
        assert_eq!((bits(125_000.0), bits(125.0)), ("1,0 Mbps".into(), "1 Kbps".into()));
        assert_eq!(title("Turn off at sign-in"), "Tắt khi đăng nhập");
    }
}
