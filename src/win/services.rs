//! Dịch vụ của Windows.

use super::ffi::*;
use super::paths::Paths;
use super::reg::Key;
use super::startup::load_string;
use super::sys::*;
use crate::engine::text::file_name;
use crate::model::{Fail, Service};

pub const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";

/// Handle của trình quản lý dịch vụ hoặc của một dịch vụ.
pub struct Sc(pub H);

impl Drop for Sc {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

pub fn manager() -> Result<Sc, Fail> {
    const CONNECT_ENUMERATE: u32 = 1 | 4;
    let h = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), CONNECT_ENUMERATE) };
    if h == 0 { Err(os_fail("OpenSCManager")) } else { Ok(Sc(h)) }
}

impl Sc {
    pub fn open(&self, name: &str, access: u32) -> Result<Sc, Fail> {
        let h = unsafe { OpenServiceW(self.0, wide(name).as_ptr(), access) };
        if h == 0 { Err(os_fail("OpenService")) } else { Ok(Sc(h)) }
    }
}

fn state_name(state: u32) -> &'static str {
    match state {
        1 => "stopped",
        4 => "running",
        7 => "paused",
        _ => "pending",
    }
}

pub fn start_name(start: u32) -> &'static str {
    match start {
        0..=2 => "auto",
        3 => "manual",
        4 => "disabled",
        _ => "",
    }
}

pub struct Entry {
    pub name: String,
    pub display: String,
    pub state: u32,
    pub pid: u32,
}

/// Mọi dịch vụ, cả đang chạy và đã dừng.
pub fn list(manager: &Sc) -> Result<Vec<Entry>, Fail> {
    const WIN32: u32 = 0x30;
    const ALL: u32 = 3;
    const ENTRY: usize = 56; // ENUM_SERVICE_STATUS_PROCESSW
    let mut buf = Blob::new(256 << 10);
    for _ in 0..4 {
        let (mut need, mut count, mut resume) = (0, 0, 0);
        let room = buf.len();
        let ok = unsafe { EnumServicesStatusExW(manager.0, 0, WIN32, ALL, buf.ptr(), room as u32, &mut need, &mut count, &mut resume, std::ptr::null()) };
        if ok != 0 {
            let entry = |b: &[u8]| Entry { name: buf.text(u64at(b, 0)), display: buf.text(u64at(b, 8)), state: u32at(b, 20), pid: u32at(b, 44) };
            return Ok(buf.bytes().chunks_exact(ENTRY).take(count as usize).map(entry).collect());
        }
        if last_error() != ERROR_MORE_DATA {
            return Err(os_fail("EnumServicesStatusEx"));
        }
        buf = Blob::new(room + need as usize + 4096);
    }
    Err(Fail::Busy)
}

const QUERY_CONFIG: u32 = 1;
const DESCRIPTION: u32 = 1;
const DELAYED: u32 = 3;
const TRIGGERS: u32 = 8;
const LAUNCH_PROTECTED: u32 = 12;

/// Cấu hình của một dịch vụ đã mở.
pub struct Config(Blob);

impl Config {
    pub fn read(h: &Sc) -> Result<Config, Fail> {
        let mut b = Blob::new(8 << 10);
        let mut need = 0;
        if unsafe { QueryServiceConfigW(h.0, b.ptr(), b.len() as u32, &mut need) } == 0 { Err(os_fail("QueryServiceConfig")) } else { Ok(Config(b)) }
    }
    pub fn start(&self) -> u32 {
        u32at(self.0.bytes(), 4)
    }
    fn command(&self) -> String {
        self.0.text(u64at(self.0.bytes(), 16))
    }
    fn user(&self) -> String {
        self.0.text(u64at(self.0.bytes(), 48))
    }
}

/// Một phần cấu hình mở rộng. Trống nếu Windows không trả lời.
fn more(h: &Sc, level: u32) -> Blob {
    let mut b = Blob::new(8 << 10);
    let mut need = 0;
    if unsafe { QueryServiceConfig2W(h.0, level, b.ptr(), b.len() as u32, &mut need) } == 0 {
        b.clear();
    }
    b
}

fn flag(h: &Sc, level: u32) -> bool {
    u32at(more(h, level).bytes(), 0) != 0
}

/// Kiểu khởi động "tự động (trễ)".
pub fn delayed(h: &Sc) -> bool {
    flag(h, DELAYED)
}

/// Mọi dịch vụ kèm cấu hình, chưa có thông tin file.
pub fn all(p: &Paths) -> Result<Vec<Service>, Fail> {
    let m = manager()?;
    let one = |e: Entry| {
        let mut s = Service { name: e.name.into(), display: e.display.into(), pid: e.pid, state: state_name(e.state), ..Default::default() };
        describe(&m, p, &mut s);
        if s.display == s.name
            && let Some(name) = family_name(&s.name)
        {
            s.display = name.into();
        }
        s
    };
    Ok(list(&m)?.into_iter().map(one).collect())
}

/// Dịch vụ theo người dùng như "cbdhsvc_4f3a1" chỉ có tên máy. Tên cho người đọc nằm ở mục gốc.
fn family_name(name: &str) -> Option<String> {
    let (base, tail) = name.rsplit_once('_')?;
    if base.is_empty() || tail.is_empty() || !tail.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let name = Key::open(HKLM, &format!(r"{SERVICES}\{base}"))?.text("DisplayName");
    let name = if name.starts_with('@') { load_string(&name)? } else { name };
    (!name.is_empty()).then_some(name)
}

fn describe(manager: &Sc, p: &Paths, s: &mut Service) {
    let Ok(h) = manager.open(&s.name, QUERY_CONFIG) else {
        // Vài dịch vụ của Windows không cho người dùng thường hỏi cấu hình, nhưng registry thì đọc được.
        if let Some(k) = Key::open(HKLM, &format!(r"{SERVICES}\{}", s.name)) {
            s.command = k.text("ImagePath").into();
            s.user = k.text("ObjectName").into();
            s.start = start_name(k.number("Start"));
            if s.start == "manual" && Key::open(k.0, "TriggerInfo").is_some_and(|k| !k.keys().is_empty()) {
                s.start = "trigger";
            }
            s.path = service_file(p, &s.name).into();
        }
        return;
    };
    let mut path = String::new();
    if let Ok(c) = Config::read(&h) {
        s.start = start_name(c.start());
        s.command = c.command().into();
        s.user = c.user().into();
        path = p.program(&s.command);
    }
    s.protected = flag(&h, LAUNCH_PROTECTED);
    let about = more(&h, DESCRIPTION);
    s.about = about.text(u64at(about.bytes(), 0)).into();
    if s.start == "auto" && delayed(&h) {
        s.start = "delayed";
    } else if s.start == "manual" && flag(&h, TRIGGERS) {
        s.start = "trigger";
    }
    if file_name(&path).eq_ignore_ascii_case("svchost.exe") {
        path = service_file(p, &s.name);
    }
    s.path = path.into();
}

/// Tìm file của dịch vụ trong registry. svchost.exe luôn là của Microsoft, còn mã thật của dịch vụ nằm trong DLL ghi ở
/// ServiceDll.
pub fn service_file(p: &Paths, name: &str) -> String {
    let mut image = String::new();
    // Dịch vụ theo người dùng có tên dạng "CDPUserSvc_3a5f2"; cấu hình nằm ở mục gốc.
    let base = name.rfind('_').filter(|i| *i > 0).map(|i| &name[..i]);
    for n in [Some(name), base].into_iter().flatten() {
        for sub in [r"\Parameters", ""] {
            let Some(k) = Key::open(HKLM, &format!(r"{SERVICES}\{n}{sub}")) else { continue };
            let file = k.text("ServiceDll");
            if !file.is_empty() {
                return p.program(&file);
            }
            if image.is_empty() && sub.is_empty() {
                image = k.text("ImagePath");
            }
        }
    }
    p.program(&image)
}
