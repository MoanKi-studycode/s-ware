//! Mục tự chạy nào là mới, đáng báo.

use super::text::{file_name, loose};
use crate::model::*;
use crate::sha;
use std::collections::HashMap;

/// Một thứ đang tự chạy mà không cần người dùng bấm. Mục đã tắt hoặc chỉ chạy khi được gọi thì không tính, nhờ vậy một
/// chương trình tự bật lại chính nó cũng bị coi là mới.
#[derive(Clone, Debug, Default)]
pub struct Autorun {
    pub kind: &'static str, // startup, service, task
    pub id: Str,
    pub name: String,
    pub path: Str,
    pub cat: Cat,
    pub mark: String, // dấu của file hoặc lệnh được chạy
    pub signer: Str,  // trống nếu chữ ký không hợp lệ
}

/// Phần được nhớ của một mục đã biết.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub mark: String,
    pub signer: String,
    pub gone: i64, // lúc mục này biến mất, mili giây Unix
}

/// Trình cập nhật thường xóa mục của mình rồi tạo lại ngay. Lâu hơn chừng này mà quay lại thì đáng báo, vì có thể chương
/// trình đã tự bật lại thứ người dùng vừa tắt.
const JUST_GONE: i64 = 10 * 60_000;

impl Autorun {
    pub fn key(&self) -> String {
        format!("{}|{}", self.kind, self.id)
    }

    pub(super) fn fill(mut self, path: &Str, cmd: &str, inline: bool, f: Option<&FileInfo>) -> Self {
        // Lệnh viết thẳng cho PowerShell: thứ được chạy chính là dòng lệnh.
        let what = if inline || path.is_empty() { cmd.to_string() } else { path.to_lowercase() };
        self.path = path.clone();
        self.mark = sha::hex(&sha::sha256(what.as_bytes())[..8]);
        if let Some(f) = f.filter(|f| f.valid() && !inline) {
            self.signer = f.sig.signer.clone();
        }
        self
    }
}

pub fn of_startup(s: &Startup) -> Option<Autorun> {
    let f = s.file.as_deref();
    // Thư mục của gói Store đổi theo từng phiên bản, nên nhận ra nó bằng tên gói. Tên đó đã gắn với người ký.
    let path = if s.from == "store" { &Str::default() } else { &s.path };
    let mut a = Autorun { kind: "startup", id: s.id.clone(), name: s.name.to_string(), cat: s.cat, ..Default::default() }.fill(path, &s.command, s.inline, f);
    a.path = s.path.clone();
    if let Some(f) = f.filter(|f| !a.signer.is_empty() && !f.title.is_empty()) {
        a.name = f.title.to_string();
    }
    s.enabled.then_some(a)
}

pub fn of_service(s: &Service) -> Option<Autorun> {
    let name = if s.display.is_empty() { &s.name } else { &s.display };
    let a = Autorun { kind: "service", id: s.name.clone(), name: name.to_string(), cat: s.cat, ..Default::default() };
    matches!(s.start, "auto" | "delayed" | "trigger").then(|| a.fill(&s.path, &s.command, false, s.file.as_deref()))
}

pub fn of_task(t: &Task) -> Option<Autorun> {
    let a = Autorun { kind: "task", id: t.path.clone(), name: file_name(&t.path).to_string(), cat: t.main.cat, ..Default::default() };
    (t.enabled && !t.triggers.is_empty()).then(|| a.fill(&t.main.program, &t.main.command, t.main.inline, t.main.file.as_deref()))
}

/// Những mục đáng báo: mới xuất hiện, hoặc giữ tên cũ mà chạy file khác. Phần của Windows và driver có chữ ký thì bỏ qua, vì
/// mỗi lần cập nhật Windows lại thêm vài mục.
pub fn fresh(now: &[Autorun], before: &HashMap<String, Seen>, at: i64) -> Vec<Autorun> {
    let mut names: HashMap<String, Vec<&str>> = HashMap::new();
    for (k, v) in before.iter().filter(|(_, v)| !v.signer.is_empty()) {
        names.entry(format!("{}|{}", loose(k), v.signer)).or_default().push(k);
    }
    now.iter()
        .filter(|a| {
            if matches!(a.cat, Cat::Core | Cat::Windows | Cat::Security) {
                return false;
            }
            let key = a.key();
            let old = before.get(&key).filter(|o| o.gone == 0 || at - o.gone < JUST_GONE);
            if old.is_some_and(|o| o.mark == a.mark) {
                return false;
            }
            // Bản mới của cùng một chương trình.
            let updated = !a.signer.is_empty()
                && match old {
                    Some(o) => *o.signer == *a.signer,
                    None => names.get(&format!("{}|{}", loose(&key), a.signer)).is_some_and(|ks| ks.iter().any(|k| **k != key)),
                };
            !updated
        })
        .cloned()
        .collect()
}
