//! Base64 và hex. Thư viện chuẩn của Rust không có sẵn, và dự án không dùng thư viện ngoài.

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode(b: &[u8], table: &[u8; 64]) -> String {
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            out.push(table[(v >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

pub fn base64(b: &[u8]) -> String {
    let mut s = encode(b, STD);
    while !s.len().is_multiple_of(4) {
        s.push('=');
    }
    s
}

/// Dạng không có dấu +, / và =, đặt được vào dòng lệnh mà không cần dấu ngoặc.
pub fn base64_url(b: &[u8]) -> String {
    encode(b, URL)
}

pub fn from_base64_url(s: &str) -> Option<Vec<u8>> {
    if s.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for c in s.as_bytes().chunks(4) {
        let mut v = 0u32;
        for i in 0..4 {
            let n = match c.get(i) {
                Some(x) => URL.iter().position(|y| y == x)? as u32,
                None => 0,
            };
            v = v << 6 | n;
        }
        out.extend_from_slice(&v.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    s.as_bytes().chunks(2).map(|c| Some(digit(c[0])? << 4 | digit(c[1])?)).collect()
}

#[test]
fn known_values() {
    for (raw, std) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")] {
        assert_eq!(base64(raw.as_bytes()), std);
        assert_eq!(from_base64_url(&base64_url(raw.as_bytes())).unwrap(), raw.as_bytes());
    }
    assert_eq!(base64_url(&[0xfb, 0xff]), "-_8");
    assert_eq!(from_base64_url("a"), None);
    assert_eq!(from_base64_url("!!"), None);
    assert_eq!(from_hex("00fF"), Some(vec![0, 255]));
    assert_eq!((from_hex("0"), from_hex("zz")), (None, None));
}
