//! Bật, tắt, đổi kiểu khởi động, và xin quyền quản trị cho từng việc.
//!
//! Mọi thay đổi là một bước chuyển từ trạng thái cũ sang trạng thái mới. Hoàn tác là đi ngược lại, và bước nào cũng bị từ chối
//! nếu trạng thái hiện tại không đúng như lúc người dùng đồng ý.

use super::com::{Com, MULTI_THREADED};
use super::detail::is_elevated;
use super::ffi::*;
use super::identity::inspect;
use super::paths::Paths;
use super::reg::{Key, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_SZ};
use super::services::{Config, SERVICES, Sc, delayed, manager, start_name};
use super::startup::{APPROVED, RUN, RUN32, STORE, approved, dead};
use super::sys::*;
use super::{services, tasks};
use crate::codec::{base64_url, from_base64_url, from_hex};
use crate::engine::rules;
use crate::json::Json;
use crate::model::{Change, Fail, Service};
use crate::sha::hex;
use std::time::{Duration, Instant};

pub(super) const ABSENT: &str = "-"; // giá trị registry chưa có

// ---- Mục khởi động ----

/// Nơi Windows ghi một mục khởi động đang bật hay tắt.
#[derive(Debug, Default)]
pub(super) struct Slot {
    root: H,
    path: String,
    name: String,
    store: bool,
}

pub(super) fn slot(id: &str) -> Result<Slot, Fail> {
    let (from, name) = id.split_once('|').filter(|(_, n)| !n.is_empty()).ok_or(Fail::Gone)?;
    let (root, list) = match from {
        "user" => (HKCU, "Run"),
        "machine" => (HKLM, "Run"),
        "machine32" => (HKLM, "Run32"),
        "folder" => (HKCU, "StartupFolder"),
        "folderAll" => (HKLM, "StartupFolder"),
        "store" => {
            let (pkg, task) = name.split_once('!').filter(|_| !name.contains(['\\', '/'])).ok_or(Fail::Gone)?;
            return Ok(Slot { root: HKCU, path: format!(r"{STORE}\{pkg}\{task}"), name: "State".into(), store: true });
        }
        _ => return Err(Fail::ViewOnly),
    };
    Ok(Slot { root, path: format!(r"{APPROVED}\{list}"), name: name.into(), store: false })
}

impl Slot {
    /// Nguyên các byte đang có, để hoàn tác trả lại đúng từng byte.
    pub(super) fn get(&self) -> String {
        match Key::open(self.root, &self.path).and_then(|k| k.raw(&self.name)) {
            Some((REG_BINARY | REG_DWORD, b)) if !b.is_empty() => hex(&b),
            _ => ABSENT.into(),
        }
    }

    fn set(&self, state: &str) -> Result<(), Fail> {
        // Khóa của gói do Windows tạo. Thiếu khóa nghĩa là gói đã bị gỡ, không tự tạo lại.
        let k = writable(self.root, &self.path, !self.store)?;
        if state == ABSENT {
            return drop_value(&k, &self.name);
        }
        let b = from_hex(state).filter(|b| !b.is_empty() && (!self.store || b.len() == 4)).ok_or(Fail::Gone)?;
        put_value(&k, &self.name, if self.store { REG_DWORD } else { REG_BINARY }, &b)
    }

    /// Trạng thái mới khi bật hoặc tắt.
    fn want(&self, now: &str, on: bool) -> Result<String, Fail> {
        let b = from_hex(now).unwrap_or_default();
        if self.store {
            const OFF: u32 = 1;
            const ENABLED: u32 = 2;
            const OFF_BY_POLICY: u32 = 3;
            const ON_BY_POLICY: u32 = 4;
            if b.len() != 4 {
                return Err(Fail::Gone);
            }
            return match u32at(&b, 0) {
                OFF_BY_POLICY | ON_BY_POLICY => Err(Fail::ViewOnly), // do người quản trị máy đặt
                v if (v == ENABLED) == on => Err(Fail::Same),
                _ => Ok(hex(&(if on { ENABLED } else { OFF }).to_le_bytes())),
            };
        }
        if approved(&b) == on {
            return Err(Fail::Same);
        }
        // 12 byte như Task Manager ghi: bật hay tắt, rồi thời điểm tắt.
        let mut out = [0; 12];
        out[0] = 2;
        if !on {
            out[0] = 3;
            out[4..].copy_from_slice(&((now_ms() as u64 + 11_644_473_600_000) * 10_000).to_le_bytes());
        }
        Ok(hex(&out))
    }
}

fn writable(root: H, path: &str, create: bool) -> Result<Key, Fail> {
    const WRITE: u32 = 0x20006;
    let path = wide(path);
    let mut k = 0;
    let r = unsafe {
        if create {
            RegCreateKeyExW(root, path.as_ptr(), 0, std::ptr::null(), 0, WRITE, 0, &mut k, std::ptr::null_mut())
        } else {
            RegOpenKeyExW(root, path.as_ptr(), 0, WRITE, &mut k)
        }
    };
    check(r, "RegCreateKeyEx")?;
    Ok(Key(k))
}

fn put_value(k: &Key, name: &str, kind: u32, b: &[u8]) -> Result<(), Fail> {
    check(unsafe { RegSetValueExW(k.0, wide(name).as_ptr(), 0, kind, b.as_ptr(), b.len() as u32) }, "RegSetValueEx")
}

fn drop_value(k: &Key, name: &str) -> Result<(), Fail> {
    const NOT_FOUND: u32 = 2;
    match unsafe { RegDeleteValueW(k.0, wide(name).as_ptr()) } {
        NOT_FOUND => Ok(()),
        r => check(r, "RegDeleteValue"),
    }
}

// ---- Xóa mục khởi động đã hỏng ----

/// Bản sao các mục đã xóa khỏi phần chung của máy. Chỉ quản trị viên ghi được chỗ này. Hoàn tác phải khớp với nó, vì nhật ký của
/// S-ware nằm trong thư mục người dùng: tin vào nhật ký là để kẻ xấu mượn nút Hoàn tác mà tự thêm mục khởi động cho cả máy.
pub const REMOVED: &str = r"SOFTWARE\S-ware";

/// Một dòng lệnh trong khóa Run. Trạng thái của nó là kiểu dữ liệu rồi tới nguyên các byte, viết dạng hex.
struct Entry<'a> {
    id: &'a str,
    root: H,
    path: &'static str,
    name: &'a str,
}

fn entry(id: &str) -> Result<Entry<'_>, Fail> {
    let (from, name) = id.split_once('|').filter(|(_, n)| !n.is_empty()).ok_or(Fail::Gone)?;
    let (root, path) = match from {
        "user" => (HKCU, RUN),
        "machine" => (HKLM, RUN),
        "machine32" => (HKLM, RUN32),
        _ => return Err(Fail::ViewOnly),
    };
    Ok(Entry { id, root, path, name })
}

impl Entry<'_> {
    fn get(&self) -> String {
        const LONGEST: usize = 4096; // đi vừa trong dòng lệnh của tiến trình có quyền cao
        match Key::open(self.root, self.path).and_then(|k| k.raw(self.name)) {
            Some((kind @ (REG_SZ | REG_EXPAND_SZ), b)) if b.len() <= LONGEST => hex(&[&kind.to_le_bytes()[..], &b].concat()),
            _ => ABSENT.into(),
        }
    }

    /// Chỉ xóa được mục mà chương trình của nó chắc chắn không còn. Bên có quyền cao cũng đi qua đây.
    fn set(&self, state: &str) -> Result<(), Fail> {
        let shared = self.root == HKLM;
        let run = writable(self.root, self.path, false)?;
        if state == ABSENT {
            let command = Key::open(self.root, self.path).map_or(String::new(), |k| k.text(self.name));
            if !dead(&Paths::new(), &command) {
                return Err(Fail::Changed);
            }
            if shared {
                put_value(&writable(HKLM, REMOVED, true)?, self.id, REG_SZ, &bytes_of(&self.get()))?;
            }
            return drop_value(&run, self.name);
        }
        let b = from_hex(state).filter(|b| b.len() > 4).ok_or(Fail::Gone)?;
        let kind = u32at(&b, 0);
        let kept = || Key::open(HKLM, REMOVED).is_some_and(|k| k.text(self.id) == state);
        if !matches!(kind, REG_SZ | REG_EXPAND_SZ) || shared && !kept() {
            return Err(Fail::Gone);
        }
        put_value(&run, self.name, kind, &b[4..])?;
        if shared {
            _ = writable(HKLM, REMOVED, false).and_then(|k| drop_value(&k, self.id));
        }
        Ok(())
    }
}

/// Dòng lệnh nằm trong trạng thái của một mục đã xóa.
pub fn command_in(state: &str) -> Option<String> {
    let b = from_hex(state).filter(|b| b.len() > 4)?;
    Some(decode(&b[4..]).trim_end_matches('\0').into())
}

fn bytes_of(s: &str) -> Vec<u8> {
    wide(s).iter().flat_map(|c| c.to_le_bytes()).collect()
}

// ---- Dịch vụ ----

const QUERY_CONFIG: u32 = 1;
const CHANGE_CONFIG: u32 = 2;
pub const QUERY_STATUS: u32 = 4;
const DEPENDENTS: u32 = 8;
const START: u32 = 0x10;
const STOP: u32 = 0x20;
const STOPPED: u32 = 1;
const RUNNING: u32 = 4;

pub(super) fn service(name: &str, access: u32) -> Result<Sc, Fail> {
    manager()?.open(name, access)
}

pub(super) fn state_of(h: &Sc) -> Result<u32, Fail> {
    let mut st = ServiceStatus::default();
    if unsafe { QueryServiceStatus(h.0, &mut st) } == 0 { Err(os_fail("QueryServiceStatus")) } else { Ok(st.state) }
}

pub(super) fn is_running(name: &str) -> Result<bool, Fail> {
    Ok(state_of(&service(name, QUERY_STATUS)?)? != STOPPED)
}

pub(super) fn set_running(name: &str, run: bool) -> Result<(), Fail> {
    const CONTROL_STOP: u32 = 1;
    const NOT_ACTIVE: u32 = 1062;
    const ALREADY_RUNNING: u32 = 1056;
    let h = service(name, QUERY_STATUS | if run { START } else { STOP })?;
    let mut st = ServiceStatus::default();
    let ok = unsafe { if run { StartServiceW(h.0, 0, 0) } else { ControlService(h.0, CONTROL_STOP, &mut st) } };
    if ok == 0 && !matches!(last_error(), NOT_ACTIVE | ALREADY_RUNNING) {
        return Err(os_fail("ControlService"));
    }
    let end = Instant::now() + Duration::from_secs(25);
    while Instant::now() < end {
        match state_of(&h)? {
            s if s == if run { RUNNING } else { STOPPED } => return Ok(()),
            STOPPED => return Err(Fail::Refused), // dịch vụ tự thoát ngay sau khi chạy
            _ => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    Err(Fail::Slow)
}

fn start_code(mode: &str) -> Option<u32> {
    match mode {
        "auto" | "delayed" => Some(2),
        "manual" => Some(3),
        "disabled" => Some(4),
        _ => None,
    }
}

pub(super) fn mode_of(name: &str) -> Result<&'static str, Fail> {
    let h = service(name, QUERY_CONFIG)?;
    match Config::read(&h)?.start() {
        0 | 1 => Err(Fail::ViewOnly), // driver nạp trước khi Windows chạy
        2 if delayed(&h) => Ok("delayed"),
        s => Ok(start_name(s)),
    }
}

pub(super) fn set_mode(name: &str, mode: &str) -> Result<(), Fail> {
    const NO_CHANGE: u32 = u32::MAX;
    const DELAYED: u32 = 3;
    let start = start_code(mode).ok_or(Fail::Gone)?;
    let before = mode_of(name)?;
    let h = service(name, CHANGE_CONFIG | QUERY_CONFIG)?;
    let none = std::ptr::null();
    let change = |start| {
        let ok = unsafe { ChangeServiceConfigW(h.0, NO_CHANGE, start, NO_CHANGE, none, none, std::ptr::null_mut(), none, none, none, none) };
        if ok == 0 { Err(os_fail("ChangeServiceConfig")) } else { Ok(()) }
    };
    change(start)?;
    let late = mode == "delayed";
    // Cờ "trễ" chỉ có nghĩa với kiểu tự động, và Windows vẫn giữ nguyên nó.
    if start != 2 || delayed(&h) == late {
        return Ok(());
    }
    let late = late as u32;
    if unsafe { ChangeServiceConfig2W(h.0, DELAYED, (&raw const late).cast()) } == 0 {
        let e = last_error();
        let _ = change(start_code(before).unwrap_or(start)); // không để lại trạng thái đổi dở dang
        // Dịch vụ thuộc nhóm khởi động theo thứ tự thì không đặt trễ được.
        return Err(if e == ERROR_INVALID_PARAMETER { Fail::NoDelay } else { fail(e, "ChangeServiceConfig2") });
    }
    Ok(())
}

/// Các dịch vụ đang chạy mà cần tới name, theo đúng thứ tự phải dừng.
pub(super) fn dependents(name: &str) -> Result<Vec<String>, Fail> {
    const ACTIVE: u32 = 1;
    const ENTRY: usize = 48;
    let h = service(name, DEPENDENTS)?;
    let mut buf = Blob::new(64 << 10);
    let (mut need, mut count) = (0, 0);
    if unsafe { EnumDependentServicesW(h.0, ACTIVE, buf.ptr(), buf.len() as u32, &mut need, &mut count) } == 0 {
        return Err(os_fail("EnumDependentServices"));
    }
    Ok(buf.bytes().chunks_exact(ENTRY).take(count as usize).map(|e| buf.text(u64at(e, 0))).collect())
}

// ---- Lập kế hoạch và thực hiện ----

fn current(kind: &str, id: &str) -> Result<String, Fail> {
    let pick = |on: bool, yes: &str, no: &str| if on { yes } else { no }.to_string();
    match kind {
        "startup" => Ok(slot(id)?.get()),
        "entry" => Ok(entry(id)?.get()),
        "task" => Ok(pick(tasks::is_on(id)?, "on", "off")),
        "run" => Ok(pick(is_running(id)?, "running", "stopped")),
        "mode" => Ok(mode_of(id)?.into()),
        _ => Err(Fail::Gone),
    }
}

fn set(c: &Change) -> Result<(), Fail> {
    match c.kind.as_str() {
        "startup" => slot(&c.id)?.set(&c.to),
        "entry" => entry(&c.id)?.set(&c.to),
        "task" => tasks::set(&c.id, c.to == "on"),
        "run" => set_running(&c.id, c.to == "running"),
        "mode" => set_mode(&c.id, &c.to),
        _ => Err(Fail::Gone),
    }
}

/// Đọc trạng thái hiện tại và trả về các bước cần làm, chưa thay đổi gì.
pub fn plan(kind: &str, id: &str, to: &str) -> Result<Vec<Change>, Fail> {
    let from = current(kind, id)?;
    let mut to = to.to_string();
    match (kind, to.as_str()) {
        ("startup", _) => to = slot(id)?.want(&from, to == "on")?,
        ("entry", "gone") => to = ABSENT.into(),
        ("mode", _) => {
            start_code(&to).ok_or(Fail::Gone)?;
            // "CDPUserSvc_3a5f2" được tạo lại từ mẫu "CDPUserSvc" mỗi lần đăng nhập, đổi nó không có tác dụng.
            if let Some(i) = id.rfind('_').filter(|i| *i > 0)
                && Key::open(HKLM, &format!(r"{SERVICES}\{}", &id[..i])).is_some()
            {
                return Err(Fail::ViewOnly);
            }
        }
        ("run", "running" | "stopped") | ("task", "on" | "off") => {}
        _ => return Err(Fail::Gone),
    }
    if from == to {
        return Err(Fail::Same);
    }
    let mut out = vec![];
    if kind == "run" && to == "stopped" {
        let stop = |id| Change { kind: "run".into(), id, from: "running".into(), to: "stopped".into() };
        out.extend(dependents(id)?.into_iter().map(stop));
    }
    out.push(Change { kind: kind.into(), id: id.into(), from, to });
    Ok(out)
}

/// Làm từng bước, trả về số bước đã xong.
fn run(list: &[Change]) -> (usize, Result<(), Fail>) {
    for (done, c) in list.iter().enumerate() {
        let step = current(&c.kind, &c.id).and_then(|now| {
            if now == c.to {
                Ok(()) // đã ở trạng thái cần tới, ví dụ dịch vụ phụ thuộc tự dừng theo
            } else if now != c.from {
                Err(Fail::Changed)
            } else {
                set(c)
            }
        });
        if step.is_err() {
            return (done, step);
        }
    }
    (list.len(), Ok(()))
}

/// Làm bằng quyền hiện có trước. Chỉ khi Windows từ chối mới xin quyền quản trị, và chỉ cho đúng các bước còn lại.
pub fn apply(list: &[Change]) -> (usize, Result<(), Fail>) {
    let (done, r) = run(list);
    if r != Err(Fail::Denied) || is_elevated() {
        return (done, r);
    }
    let rest = &list[done..];
    let job = Json::from(rest.iter().map(Change::to_json).collect::<Vec<_>>()).to_string();
    match run_elevated(&base64_url(job.as_bytes())) {
        Ok(code) => {
            let (more, r) = read_exit(code, rest.len());
            (done + more, r)
        }
        Err(e) => (done, Err(e)),
    }
}

// ---- Xin quyền quản trị ----

/// Nối lỗi với mã thoát, vì tiến trình có quyền cao chỉ trả lời được bằng một con số. Số 1 là mã thoát khi tiến trình bị dừng
/// ngang, nên mang nghĩa "không rõ kết quả". Số 2 là lỗi khác của Windows.
const JOB_FAILS: [Option<Fail>; 13] = [
    None,
    Some(Fail::Slow),
    Some(Fail::Busy),
    Some(Fail::Gone),
    Some(Fail::Denied),
    Some(Fail::ViewOnly),
    Some(Fail::Same),
    Some(Fail::Changed),
    Some(Fail::Refused),
    Some(Fail::Protected),
    Some(Fail::Off),
    Some(Fail::NoDelay),
    Some(Fail::Core),
];

pub fn exit_code(done: usize, r: Result<(), Fail>) -> i32 {
    let e = r.err();
    let code = JOB_FAILS.iter().position(|f| *f == e).unwrap_or(2);
    (done << 8 | code) as i32
}

pub fn read_exit(code: u32, most: usize) -> (usize, Result<(), Fail>) {
    let (done, kind) = (code as usize >> 8, code as usize & 0xff);
    match JOB_FAILS.get(kind) {
        Some(f) if done <= most => (done, f.clone().map_or(Ok(()), Err)),
        _ => (0, Err(Fail::Slow)),
    }
}

/// Chạy lại chính S-ware bằng quyền quản trị với đúng một việc. Cửa sổ chính không bao giờ có quyền cao.
pub fn launch_elevated(job: &str) -> Result<Handle, Fail> {
    const KEEP_PROCESS: u32 = 0x40;
    const NO_ASYNC: u32 = 0x100;
    const CANCELLED: u32 = 1223;
    let exe = std::env::current_exe().map_err(|_| Fail::Gone)?;
    let (verb, file, params, dir) = (wide("runas"), wide(&exe.to_string_lossy()), wide(&format!("--thuc-hien {job}")), wide(&SYS_DIR));
    let mut info = ShellExec {
        size: size_of::<ShellExec>() as u32,
        mask: KEEP_PROCESS | NO_ASYNC,
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        params: params.as_ptr(),
        directory: dir.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    let ok = {
        let _com = Com::start(MULTI_THREADED);
        unsafe { ShellExecuteExW(&mut info) }
    };
    if ok == 0 {
        return Err(if last_error() == CANCELLED { Fail::Declined } else { os_fail("ShellExecuteEx") });
    }
    if info.process == 0 { Err(Fail::Denied) } else { Ok(Handle(info.process)) }
}

/// Như trên, rồi chờ mã thoát.
pub fn run_elevated(job: &str) -> Result<u32, Fail> {
    const PATIENCE: u32 = 3 * 60 * 1000;
    let h = launch_elevated(job)?;
    let mut code = 0;
    unsafe {
        if WaitForSingleObject(h.0, PATIENCE) != 0 {
            return Err(Fail::Slow);
        }
        if GetExitCodeProcess(h.0, &mut code) == 0 { Err(os_fail("GetExitCodeProcess")) } else { Ok(code) }
    }
}

/// Phần việc của tiến trình có quyền quản trị. Trả về mã thoát.
pub fn run_job(arg: &str) -> i32 {
    if let Some(rest) = arg.strip_prefix(super::traffic::JOB) {
        return super::traffic::run_job(rest);
    }
    if let Some(rest) = arg.strip_prefix(super::posture::JOB) {
        return super::posture::run_job(rest);
    }
    if arg.starts_with('!') {
        return super::install::run_job(arg, crate::VERSION);
    }
    let list: Option<Vec<Change>> = (|| {
        let raw = String::from_utf8(from_base64_url(arg)?).ok()?;
        Some(Json::parse(&raw)?.list().iter().map(Change::from_json).collect())
    })();
    let Some(list) = list.filter(|l| (1..=200).contains(&l.len())) else { return exit_code(0, Err(Fail::Gone)) };
    // Khi người dùng nhập tài khoản quản trị khác, phần "của bạn" ở đây là của tài khoản đó.
    let root = |c: &Change| if c.kind == "entry" { entry(&c.id).map(|e| e.root) } else { slot(&c.id).map(|s| s.root) };
    if list.iter().any(|c| matches!(&*c.kind, "startup" | "entry") && root(c) != Ok(HKLM)) {
        return exit_code(0, Err(Fail::Gone));
    }
    if let Err(e) = spare_core(&list) {
        return exit_code(0, Err(e));
    }
    let (done, r) = run(&list);
    exit_code(done, r)
}

/// Từ chối bước tắt phần lõi của Windows. Giao diện đã chặn việc này, nhưng chương trình khác cũng mở được S-ware với danh
/// sách do nó tự viết, rồi mượn tên S-ware trong hộp xin quyền của Windows. Vì vậy bên có quyền cao phải tự xét lại.
fn spare_core(list: &[Change]) -> Result<(), Fail> {
    let off: Vec<&Change> = list.iter().filter(|c| c.to != "running" && c.to != "on").collect();
    let p = Paths::new();
    let look = |path: &str| {
        let nt = p.drives.nt(path);
        (Some(inspect(&nt, None)), in_system(&WINDOWS_NT, &nt))
    };
    let named = |s: &Service| off.iter().any(|c| matches!(&*c.kind, "run" | "mode") && c.id.eq_ignore_ascii_case(&s.name));
    if off.iter().any(|c| c.kind == "run" || c.kind == "mode") {
        for mut s in services::all(&p)?.into_iter().filter(named) {
            (s.file, s.system) = look(&s.path);
            rules::service(&mut s);
            if s.locked {
                return Err(Fail::Core);
            }
        }
    }
    for c in off.iter().filter(|c| c.kind == "task") {
        let mut t = tasks::one(&p, &c.id)?;
        for s in &mut t.steps {
            (s.file, s.system) = look(&s.program);
        }
        rules::task(&mut t);
        if t.locked {
            return Err(Fail::Core);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_states() {
        let run = Slot { name: "x".into(), ..Default::default() };
        let store = Slot { store: true, ..Default::default() };
        let off = run.want(ABSENT, false).unwrap();
        assert!(off.len() == 24 && off.starts_with("03000000") && !off.ends_with("0000000000000000"), "tắt phải ghi 12 byte kèm thời điểm: {off}");
        assert_eq!(run.want(&off, true).unwrap(), "020000000000000000000000");
        for (s, now, on, want) in [
            (&run, ABSENT, true, Fail::Same),
            (&run, &off, false, Fail::Same),
            (&store, "02000000", true, Fail::Same),
            (&store, "03000000", true, Fail::ViewOnly),
            (&store, "04000000", false, Fail::ViewOnly),
            (&store, ABSENT, false, Fail::Gone),
        ] {
            assert_eq!(s.want(now, on), Err(want), "{now} {on}");
        }
        assert_eq!(store.want("01000000", true).unwrap(), "02000000");
        for (id, want) in
            [("", Fail::Gone), ("user", Fail::Gone), ("user|", Fail::Gone), ("wmi|x", Fail::ViewOnly), (r"store|a!..\b", Fail::Gone), ("store|a", Fail::Gone)]
        {
            assert_eq!(slot(id).unwrap_err(), want, "{id}");
        }
    }

    #[test]
    fn removed_entries() {
        let state = hex(&[&[2, 0, 0, 0][..], &bytes_of(r"%x%\a.exe -b")].concat());
        assert_eq!(command_in(&state).as_deref(), Some(r"%x%\a.exe -b"));
        assert_eq!((command_in(ABSENT), command_in("01000000")), (None, None));
        for (id, want) in [("folder|x.lnk", Fail::ViewOnly), ("store|a!b", Fail::ViewOnly), ("user|", Fail::Gone), ("x", Fail::Gone)] {
            assert_eq!(entry(id).err(), Some(want), "{id}");
        }
        assert_eq!(plan("entry", "user|S-ware khong co", "gone").err(), Some(Fail::Same), "không có gì để xóa");
    }

    /// Chỉ đọc cấu hình và chữ ký, không đổi gì.
    #[test]
    fn elevated_side_spares_core() {
        let c = |kind: &str, id: &str, to: &str| Change { kind: kind.into(), id: id.into(), from: "x".into(), to: to.into() };
        for (kind, id, to) in [("run", "RpcSs", "stopped"), ("mode", "rpcss", "disabled"), ("mode", "EventLog", "manual")] {
            assert_eq!(spare_core(&[c("run", "Spooler", "stopped"), c(kind, id, to)]), Err(Fail::Core), "{id}");
        }
        assert_eq!(spare_core(&[c("run", "Spooler", "stopped"), c("mode", "Spooler", "manual"), c("run", "RpcSs", "running")]), Ok(()));
    }

    #[test]
    fn exit_codes() {
        for want in [Fail::Gone, Fail::Denied, Fail::Changed, Fail::Refused, Fail::Off, Fail::Slow] {
            assert_eq!(read_exit(exit_code(3, Err(want.clone())) as u32, 5), (3, Err(want)));
        }
        assert_eq!(read_exit(exit_code(3, Ok(())) as u32, 5), (3, Ok(())));
        assert_eq!(read_exit(exit_code(1, Err(Fail::Os(9, "x".into()))) as u32, 5), (1, Err(Fail::Busy)));
        assert_eq!(read_exit(1, 5).1, Err(Fail::Slow), "bị dừng ngang thì không rõ kết quả, không được coi là chưa làm gì");
        assert!(read_exit(exit_code(9, Ok(())) as u32, 5).1.is_err(), "số bước vô lý phải bị từ chối");
        // Tiến trình có quyền cao không nhận việc ở phần của người dùng, vì có thể là tài khoản khác.
        let user = base64_url(br#"[{"kind":"startup","id":"user|x"}]"#);
        let entry = base64_url(br#"[{"kind":"entry","id":"user|x"}]"#);
        for arg in ["", "!!", &base64_url(b"[]"), &user, &entry] {
            assert_eq!(read_exit(run_job(arg) as u32, 5), (0, Err(Fail::Gone)), "{arg}");
        }
    }
}
