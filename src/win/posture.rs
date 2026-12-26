//! Những chỗ mã độc hay bám mà Task Manager không cho thấy. Chỉ đọc, việc đánh giá là của engine.

use super::Machine;
use super::blocklist::{MICROSOFT, is_driver};
use super::change::QUERY_STATUS;
use super::ffi::*;
use super::paths::Paths;
use super::reg::Key;
use super::services::{SERVICES, Sc, list, manager, service_file};
use super::startup::ansi;
use super::sys::*;
use super::watch::TASK_TREE;
use crate::engine::text::file_name;
use crate::model::{Audit, Fail, Finding, SigState};
use std::collections::HashSet;

const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const NT32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion";

struct Auditor<'a> {
    m: &'a Machine,
    p: Paths,
    out: Audit,
}

impl Machine {
    pub fn audit(&self) -> Result<Audit, Fail> {
        let mut a = Auditor { m: self, p: Paths::new(), out: Audit::default() };
        a.debuggers();
        a.winlogon();
        a.app_init();
        a.com();
        a.exclusions();
        a.hosts();
        a.pasted();
        a.services()?;
        a.tasks();
        a.drivers();
        Ok(a.out)
    }
}

/// Các chương trình khác với chương trình mặc định trong danh sách cách nhau bằng dấu phẩy.
fn extra_shell(p: &Paths, value: &str, normal: &str) -> Vec<String> {
    let usual = |part: &str| part.eq_ignore_ascii_case(file_name(normal)) || p.expand(part).trim_matches('"').eq_ignore_ascii_case(normal);
    value.split(',').map(str::trim).filter(|s| !s.is_empty() && !usual(s)).map(String::from).collect()
}

impl Auditor<'_> {
    fn blind(&mut self, what: &'static str) {
        self.out.blind.push(what);
    }

    fn put(&mut self, mut f: Finding) {
        (f.file, f.system, _) = self.m.origin(&self.p, &f.path);
        self.out.findings.push(f);
    }

    /// Xét file mà dòng lệnh thật sự chạy.
    fn add(&mut self, kind: &'static str, name: &str, place: String, value: String) {
        let t = self.p.target(&value);
        self.put(Finding { kind, name: name.into(), place: place.into(), value, path: t.path.into(), via: t.via.into(), ..Default::default() });
    }

    /// Chỉ ghi lại, không có file nào để xét.
    fn note(&mut self, kind: &'static str, name: &str, place: String, value: String) {
        self.out.findings.push(Finding { kind, name: name.into(), place: place.into(), value, ..Default::default() });
    }

    /// Đọc IFEO: ghi một chương trình vào đây là nó được chạy thay cho chương trình trùng tên.
    fn debuggers(&mut self) {
        for base in [NT, NT32] {
            let options = format!(r"{base}\Image File Execution Options");
            let Some(root) = Key::open(HKLM, &options) else { return self.blind("ifeo") };
            for name in root.keys() {
                // Cách thứ hai: Windows chạy chương trình này mỗi khi chương trình trùng tên thoát.
                for (path, value) in [(format!(r"{options}\{name}"), "Debugger"), (format!(r"{base}\SilentProcessExit\{name}"), "MonitorProcess")] {
                    let v = Key::open(HKLM, &path).map_or(String::new(), |k| k.text(value));
                    if !v.is_empty() {
                        self.add("ifeo", &name, format!(r"HKLM\{path}"), v);
                    }
                }
            }
        }
    }

    fn winlogon(&mut self) {
        for (root, name) in [(HKLM, "HKLM"), (HKCU, "HKCU")] {
            let Some(k) = Key::open(root, &format!(r"{NT}\Winlogon")) else { continue };
            for (value, normal) in [("Shell", format!(r"{}\explorer.exe", win_dir())), ("Userinit", format!(r"{}\userinit.exe", *SYS_DIR))] {
                for part in extra_shell(&self.p, &k.text(value), &normal) {
                    self.add("winlogon", value, format!(r"{name}\{NT}\Winlogon"), part);
                }
            }
        }
    }

    fn app_init(&mut self) {
        for base in [NT, NT32] {
            let Some(k) = Key::open(HKLM, &format!(r"{base}\Windows")).filter(|k| k.number("LoadAppInit_DLLs") != 0) else { continue };
            for dll in k.text("AppInit_DLLs").split([',', ' ']).filter(|s| !s.is_empty()) {
                self.add("appinit", file_name(dll), format!(r"HKLM\{base}\Windows"), dll.into());
            }
        }
    }

    /// Tìm đăng ký COM trong phần của người dùng. Windows xét phần này trước phần của máy, nên ghi trùng mã của Windows vào đây
    /// là chương trình khác sẽ nạp DLL của kẻ xấu.
    fn com(&mut self) {
        const CLASSES: &str = r"Software\Classes\CLSID";
        let Some(root) = Key::open(HKCU, CLASSES) else { return }; // chưa có chương trình nào đăng ký, là chuyện bình thường
        for id in root.keys() {
            for kind in ["InprocServer32", "LocalServer32"] {
                let path = format!(r"{CLASSES}\{id}\{kind}");
                let value = Key::open(HKCU, &path).map_or(String::new(), |k| k.text(""));
                if value.is_empty() {
                    continue;
                }
                let mut f = Finding { kind: "com", name: id.as_str().into(), place: format!(r"HKCU\{path}").into(), ..Default::default() };
                if kind == "InprocServer32" {
                    f.path = self.p.program(&format!("\"{}\"", value.trim_matches('"'))).into(); // chỉ là đường dẫn, không phải dòng lệnh
                } else {
                    let t = self.p.target(&value);
                    (f.path, f.via) = (t.path.into(), t.via.into());
                }
                f.shadows = Key::open(HKLM, &path).is_some();
                f.value = value;
                self.put(f);
            }
        }
    }

    fn exclusions(&mut self) {
        const OWN: &str = r"SOFTWARE\Microsoft\Windows Defender\Exclusions";
        const POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows Defender";
        for place in [OWN.to_string(), format!(r"{POLICY}\Exclusions")] {
            for (kind, name) in [("path", "Paths"), ("extension", "Extensions"), ("process", "Processes")] {
                match Key::open(HKLM, &format!(r"{place}\{name}")) {
                    Some(k) => k.values().into_iter().for_each(|v| self.note(kind, &v, format!(r"HKLM\{place}\{name}"), v.clone())),
                    // Windows giấu danh sách này khỏi tài khoản thường, để mã độc không biết chỗ mà núp.
                    None if place == OWN && kind == "path" => self.blind("exclusions"),
                    None => {}
                }
            }
        }
        for (path, name) in [(POLICY.to_string(), "DisableAntiSpyware"), (format!(r"{POLICY}\Real-Time Protection"), "DisableRealtimeMonitoring")] {
            if Key::open(HKLM, &path).is_some_and(|k| k.number(name) == 1) {
                self.note("policy", name, format!(r"HKLM\{path}"), format!("{name} = 1"));
            }
        }
    }

    fn hosts(&mut self) {
        const MOST: u64 = 4 << 20;
        let path = format!(r"{}\drivers\etc\hosts", *SYS_DIR);
        let text = match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Ok(st) if st.len() <= MOST => std::fs::read(&path).ok(),
            _ => None,
        };
        match text {
            Some(b) => self.note("hosts", "hosts", path, String::from_utf8_lossy(&b).into()),
            None => self.blind("hosts"),
        }
    }

    /// Những lệnh từng được gõ hoặc dán vào hộp Run và thanh địa chỉ của cửa sổ thư mục.
    fn pasted(&mut self) {
        const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
        for list in ["RunMRU", "TypedPaths"] {
            let Some(k) = Key::open(HKCU, &format!(r"{EXPLORER}\{list}")) else { continue };
            for name in k.values().iter().filter(|n| *n != "MRUList") {
                let v = k.text(name);
                let v = v.strip_suffix(r"\1").unwrap_or(&v);
                if !v.is_empty() {
                    self.note("run", list, format!(r"HKCU\{EXPLORER}\{list}"), v.into());
                }
            }
        }
    }

    /// Tìm dịch vụ có trong registry mà Windows không chịu liệt kê. Kẻ xấu làm vậy bằng cách đổi quyền của dịch vụ để không ai
    /// hỏi được về nó.
    fn services(&mut self) -> Result<(), Fail> {
        const RUNS_PROGRAM: u32 = 0x30;
        const TEMPLATE: u32 = 0x40;
        let manager = manager()?;
        let seen: HashSet<String> = list(&manager)?.into_iter().map(|s| s.name.to_lowercase()).collect();
        let Some(root) = Key::open(HKLM, SERVICES) else {
            self.blind("services");
            return Ok(());
        };
        for name in root.keys().into_iter().filter(|n| !seen.contains(&n.to_lowercase())) {
            let Some(k) = Key::open(root.0, &name) else { continue };
            let kind = k.number("Type");
            // Mẫu dịch vụ theo người dùng không bao giờ được liệt kê. Dịch vụ vừa gỡ thì còn khóa tới lần khởi động sau.
            if kind & RUNS_PROGRAM == 0 || kind & TEMPLATE != 0 || k.number("DeleteFlag") != 0 || !denied(&manager, &name) {
                continue;
            }
            let value = k.text("ImagePath");
            let mut f =
                Finding { kind: "service", place: format!(r"HKLM\{SERVICES}\{name}").into(), path: service_file(&self.p, &name).into(), ..Default::default() };
            if f.path.is_empty() {
                let t = self.p.target(&value);
                (f.path, f.via) = (t.path.into(), t.via.into());
            }
            (f.name, f.value) = (name.into(), value);
            self.put(f);
        }
        Ok(())
    }

    /// Tìm tác vụ bị xóa phần mô tả quyền (SD). Thiếu nó, tác vụ vẫn chạy nhưng không công cụ nào của Windows liệt kê ra.
    fn tasks(&mut self) {
        let mut todo = vec![(String::new(), 0)];
        let mut denied = false;
        while let Some((at, depth)) = todo.pop() {
            let Some(k) = Key::open(HKLM, &format!("{TASK_TREE}{at}")) else {
                denied = true;
                continue;
            };
            if !k.text("Id").is_empty() && k.raw("SD").is_none_or(|(_, b)| b.is_empty()) {
                self.note("task", &at, format!(r"HKLM\{TASK_TREE}{at}"), String::new());
            }
            if depth < 16 {
                todo.extend(k.keys().iter().map(|name| (format!(r"{at}\{name}"), depth + 1)));
            }
        }
        if denied {
            self.blind("tasks");
        }
    }

    /// Gom file của mọi driver đã cài hoặc đang nạp trong nhân. Phải xét cả hai: kẻ xấu hay nạp một driver có lỗ hổng rồi xóa
    /// ngay phần khai báo.
    fn drivers(&mut self) {
        const RUNS_IN_KERNEL: u32 = 0x0b;
        if MICROSOFT.is_none() {
            self.blind("drivers");
        }
        let mut found = vec![];
        if let Some(root) = Key::open(HKLM, SERVICES) {
            for name in root.keys() {
                let Some(k) = Key::open(root.0, &name) else { continue };
                let kind = k.number("Type");
                if kind != 0 && kind & !RUNS_IN_KERNEL == 0 {
                    let mut cmd = k.text("ImagePath");
                    if cmd.is_empty() {
                        cmd = format!(r"System32\drivers\{name}.sys");
                    }
                    found.push((self.p.program(&cmd), format!(r"HKLM\{SERVICES}\{name}")));
                }
            }
        }
        found.extend(loaded_modules().iter().map(|m| (self.p.program(&format!("\"{m}\"")), "kernel".into())));
        let mut seen = HashSet::new();
        for (path, place) in found {
            if is_driver(&path) && seen.insert(path.to_lowercase()) {
                self.put(Finding { kind: "driver", name: file_name(&path).into(), place: place.into(), path: path.into(), ..Default::default() });
            }
        }
        // File không còn thường là của phần mềm đã gỡ.
        self.out.findings.retain(|f| f.kind != "driver" || f.file.as_ref().is_none_or(|i| i.sig.state != SigState::Unknown));
    }
}

/// Phân biệt dịch vụ bị giấu với khóa registry bỏ lại của phần mềm đã gỡ: khóa bỏ lại thì Windows trả lời "không có dịch vụ
/// này".
fn denied(manager: &Sc, name: &str) -> bool {
    matches!(manager.open(name, QUERY_STATUS), Err(Fail::Denied))
}

/// Đường dẫn các file đang nằm trong nhân.
fn loaded_modules() -> Vec<String> {
    const CLASS_MODULES: u32 = 11;
    let mut buf = Blob::new(256 << 10);
    for _ in 0..4 {
        let mut n = 0;
        let room = buf.len();
        match unsafe { NtQuerySystemInformation(CLASS_MODULES, buf.ptr().cast(), room as u32, &mut n) } {
            0 => return parse_modules(&buf.bytes()[..room.min(n as usize)]),
            0xC000_0004 => buf = Blob::new(room.max(n as usize) + (16 << 10)),
            _ => break,
        }
    }
    vec![]
}

/// Đọc RTL_PROCESS_MODULES bản 64 bit.
fn parse_modules(b: &[u8]) -> Vec<String> {
    const HEAD: usize = 8;
    const ENTRY: usize = 296;
    const OFF_PATH: usize = 40;
    let all = b.get(HEAD..).unwrap_or(&[]).chunks_exact(ENTRY).take(u32at(b, 0) as usize);
    all.map(|e| ansi(&e[OFF_PATH..])).filter(|s| !s.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::paths::sample;

    #[test]
    fn modules() {
        let mut b = vec![0u8; 8 + 2 * 296];
        b[0] = 5; // nhiều hơn số mục thật có trong vùng nhớ
        let want = [r"\SystemRoot\System32\drivers\a.sys", r"\??\C:\x\b.sys"];
        for (i, s) in want.iter().enumerate() {
            b[8 + 296 * i + 40..][..s.len()].copy_from_slice(s.as_bytes());
        }
        assert_eq!(parse_modules(&b), want);
        assert!(parse_modules(&b[..4]).is_empty());
    }

    #[test]
    fn shell_list() {
        let p = sample();
        let normal = format!(r"{}\userinit.exe", *SYS_DIR);
        assert!(extra_shell(&p, r"C:\WINDOWS\system32\userinit.exe,", &normal).is_empty() || !normal.starts_with("C:"));
        assert!(extra_shell(&p, "userinit.exe", &normal).is_empty() && extra_shell(&p, "", &normal).is_empty());
        assert_eq!(extra_shell(&p, r"userinit.exe, C:\x\a.exe", &normal), [r"C:\x\a.exe"]);
        assert_eq!(extra_shell(&p, r"C:\gia\userinit.exe", &normal), [r"C:\gia\userinit.exe"]);
    }
}
