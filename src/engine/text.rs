//! Vài phép so chữ mà các luật cần. Viết tay thay cho biểu thức chính quy, để không phải kéo theo cả một thư viện.

/// Tên có nằm trong danh sách cách nhau bằng dấu cách không, không phân biệt hoa thường.
pub fn among(list: &str, name: &str) -> bool {
    !name.is_empty() && list.split_ascii_whitespace().any(|n| n.eq_ignore_ascii_case(name))
}

pub fn file_name(path: &str) -> &str {
    &path[path.rfind('\\').map_or(0, |i| i + 1)..]
}

pub fn base_name(path: &str) -> String {
    file_name(path).to_lowercase()
}

fn wordy(b: Option<&u8>) -> bool {
    b.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// Có chữ này đứng riêng không, tức hai bên không dính vào chữ khác. Cả hai đã viết thường.
pub fn has_word(text: &str, word: &str) -> bool {
    let b = text.as_bytes();
    text.match_indices(word).any(|(i, _)| !wordy(i.checked_sub(1).and_then(|i| b.get(i))) && !wordy(b.get(i + word.len())))
}

/// Ký tự làm chữ hiện theo chiều ngược lại.
pub fn turning(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}

/// Ký tự định dạng không nhìn thấy được, nhóm Cf của Unicode.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}'
        | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
        | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0001}'
        | '\u{e0020}'..='\u{e007f}')
}

fn hostile(c: char) -> bool {
    c.is_control() || invisible(c)
}

/// Thay ký tự điều khiển và ký tự đổi hướng chữ bằng dấu �. Kẻ xấu dùng chúng để "gpj.exe" hiện thành "exe.jpg".
pub fn clean(s: &str) -> String {
    s.chars().map(|c| if hostile(c) { '\u{fffd}' } else { c }).collect()
}

/// Như trên, nhưng giữ nguyên chuỗi dùng chung khi không có gì phải thay, vì hầu như lúc nào cũng vậy.
pub fn clean_str(s: &crate::model::Str) -> crate::model::Str {
    if s.chars().any(hostile) { clean(s).into() } else { s.clone() }
}

/// Đuôi tài liệu nằm ngay trước đuôi chạy được, như "hoadon.pdf.exe".
pub fn doubled(name: &str) -> bool {
    let low = name.to_lowercase();
    let Some((rest, last)) = low.rsplit_once('.') else { return false };
    let Some((_, inner)) = rest.trim_end().rsplit_once('.') else { return false };
    among("exe scr com pif bat cmd js vbs", last) && among("pdf doc docx xls xlsx ppt pptx jpg jpeg png gif txt mp3 mp4 zip rar", inner)
}

/// Cờ -EncodedCommand của PowerShell, viết đủ hay viết tắt đều được, theo sau là một đoạn dài đã mã hóa.
fn encoded(text: &str) -> bool {
    let words: Vec<&str> = text.split_ascii_whitespace().collect();
    words.windows(2).any(|w| {
        let Some(flag) = w[0].strip_prefix(['-', '/']) else { return false };
        let named = matches!(flag, "e" | "ec" | "en" | "enc" | "enco" | "encod" | "encode" | "encoded") || flag.starts_with("encodedc");
        named && w[1].bytes().take_while(|b| b.is_ascii_alphanumeric() || b"+/=".contains(b)).count() >= 20
    })
}

const RUNNERS: &str = "powershell pwsh mshta cmd curl certutil bitsadmin msiexec rundll32 regsvr32 wscript cscript conhost forfiles wmic ssh finger hh";
const FETCHES: &str =
    "iwr irm curl wget invoke-webrequest invoke-restmethod downloadstring downloadfile downloaddata start-bitstransfer frombase64string net.webclient";

fn pulls(text: &str) -> bool {
    text.contains("http:") || text.contains("https:") || FETCHES.split(' ').any(|w| has_word(text, w)) || encoded(text)
}

/// Nhận ra lệnh nhờ công cụ có sẵn của Windows tải mã từ mạng, hoặc giấu nội dung lệnh.
pub fn fetching(cmd: &str) -> bool {
    // Ký tự chèn vào giữa chữ để che lệnh, shell bỏ qua khi chạy.
    let plain: String = cmd.to_lowercase().chars().filter(|c| !"^`\"'".contains(*c)).collect();
    if !RUNNERS.split(' ').any(|w| has_word(&plain, w)) {
        return false;
    }
    pulls(&plain) || pulls(&plain.replace('+', ""))
}

/// Bỏ số phiên bản và mã phiên đăng nhập khỏi tên, để bản cập nhật vẫn được nhận ra là cùng một thứ.
pub fn loose(key: &str) -> String {
    let low = key.to_lowercase();
    let b = low.as_bytes();
    let hex = |b: &u8| b.is_ascii_digit() || (b'a'..=b'f').contains(b);
    let run = |at: usize, f: &dyn Fn(&u8) -> bool| b[at..].iter().take_while(|x| f(x)).count();
    let mut out = String::with_capacity(low.len());
    let mut i = 0;
    while i < b.len() {
        let guid = b[i] == b'{' && run(i + 1, &|x| hex(x) || *x == b'-') == 36 && b.get(i + 37) == Some(&b'}');
        let session = if b[i] == b'_' { run(i + 1, &hex) } else { 0 };
        let skip = if guid {
            38
        } else if session >= 4 && i + 1 + session == b.len() {
            1 + session
        } else if run(i, &hex) >= 16 {
            run(i, &hex)
        } else {
            run(i, &|x| x.is_ascii_digit())
        };
        if skip > 0 {
            out.push('#');
            i += skip;
        } else {
            let c = low[i..].chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

#[test]
fn loose_names() {
    assert_eq!(loose("GoogleUpdaterService150.0.1"), loose("googleupdaterservice151.07.7"));
    assert_eq!(loose("CDPUserSvc_7bb6b"), "cdpusersvc#");
    assert_eq!(loose("a_7bb6b_x"), "a_#bb#b_x");
    assert_eq!(loose("X{0123abcd-0123-0123-0123-0123456789ab}Y"), "x#y");
    assert_eq!(loose("deadbeefdeadbeef-Đ"), "#-đ");
}
