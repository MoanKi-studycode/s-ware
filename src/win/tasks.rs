//! Tác vụ theo lịch.

use super::Machine;
use super::com::*;
use super::ffi::*;
use super::paths::Paths;
use super::reg::Key;
use super::services::service_file;
use super::startup::{load_string, package_root};
use super::sys::{cut_prefix, from_local};
use super::xml::Node;
use crate::model::{Fail, Step, Task};

// Vị trí hàm trong bảng COM của bộ lập lịch, theo taskschd.h.
const GET_FOLDER: usize = 7;
const CONNECT: usize = 10;
const FOLDERS: usize = 10;
const TASK: usize = 13;
const TASKS: usize = 14;
const COUNT: usize = 7;
const ITEM: usize = 8;
const PATH: usize = 8;
const STATE: usize = 9;
const ENABLED: usize = 10;
const SET_ENABLED: usize = 11;
const LAST_RUN: usize = 15;
const RESULT: usize = 16;
const NEXT_RUN: usize = 18;
const XML: usize = 20;

const CLSID_SERVICE: Guid = Guid(0x0f87369f, 0xa4e5, 0x4cfc, [0xbd, 0x3e, 0x73, 0xe6, 0x15, 0x45, 0x72, 0xdd]);
const IID_SERVICE: Guid = Guid(0x2faba4c7, 0x4da9, 0x4013, [0x96, 0x97, 0x20, 0xcc, 0x3f, 0xd4, 0x0f, 0x85]);

/// Nối tới bộ lập lịch của máy này, trả về thư mục gốc. Luồng gọi phải đang giữ Com.
fn root() -> Result<Object, Fail> {
    let service = create(&CLSID_SERVICE, &IID_SERVICE)?;
    let none = Variant::default();
    unsafe {
        com!(service, CONNECT, none => Variant, none => Variant, none => Variant, none => Variant)?;
        child!(service, GET_FOLDER, Bstr::new(r"\").0 => *mut u16)
    }
}

fn items(list: &Object) -> impl Iterator<Item = Object> {
    (1..=list.number(COUNT)).filter_map(move |i| unsafe { child!(list, ITEM, Variant::int(i) => Variant) }.ok())
}

impl Machine {
    pub fn tasks(&self) -> Result<Vec<Task>, Fail> {
        const HIDDEN: i32 = 1;
        let _com = Com::start(MULTI_THREADED);
        let p = Paths::new();
        let mut out = vec![];
        let mut todo = vec![(root()?, 0)];
        while let Some((folder, depth)) = todo.pop() {
            if let Ok(list) = unsafe { child!(folder, TASKS, HIDDEN => i32) } {
                out.extend(items(&list).map(|t| read(&p, &t)));
            }
            if depth < 16
                && let Ok(list) = unsafe { child!(folder, FOLDERS, 0 => i32) }
            {
                todo.extend(items(&list).map(|f| (f, depth + 1)));
            }
        }
        for t in &mut out {
            if t.user.starts_with("S-1-") {
                let name = self.account(&t.user);
                if !name.is_empty() {
                    t.user = name;
                }
            }
            for s in &mut t.steps {
                (s.file, s.system, s.guard) = self.origin(&p, &s.program);
            }
        }
        Ok(out)
    }
}

fn read(p: &Paths, o: &Object) -> Task {
    let mut on = 0i16;
    let _ = unsafe { com!(o, ENABLED, &mut on => *mut i16) };
    let mut t = Task {
        path: o.text(PATH).into(),
        state: match o.number(STATE) {
            1 => "disabled",
            2 => "queued",
            3 => "ready",
            4 => "running",
            _ => "",
        },
        last_result: o.number(RESULT) as u32,
        enabled: on != 0,
        last_run: date(o, LAST_RUN),
        next_run: date(o, NEXT_RUN),
        ..Default::default()
    };
    parse(&o.text(XML), &mut t);
    for s in &mut t.steps {
        if let Some(class) = s.command.strip_prefix("COM ") {
            s.program = com_server(p, class.split(' ').next().unwrap_or("")).into();
        } else if !s.command.is_empty() {
            let t = p.target(&s.command);
            (s.program, s.via, s.inline) = (t.path.into(), t.via.into(), t.inline);
        }
    }
    t
}

fn date(o: &Object, method: usize) -> i64 {
    let mut d = 0f64;
    let _ = unsafe { com!(o, method, &mut d => *mut f64) };
    from_date(d)
}

/// Đổi kiểu DATE của COM (số ngày tính từ 30/12/1899, giờ địa phương) sang mili giây Unix.
fn from_date(d: f64) -> i64 {
    // Trước năm 2000: Windows dùng 30/11/1999 để nói "chưa chạy lần nào".
    if !(36526.0..200_000.0).contains(&d) { 0 } else { from_local(((d - 25569.0) * 86400.0).round() as i64 * 1000) }
}

/// Tìm file chạy bên trong một tác vụ kiểu COM. Chỉ đọc phần của máy, vì phần của người dùng thì ai cũng ghi được.
fn com_server(p: &Paths, class: &str) -> String {
    const CLASSES: &str = r"SOFTWARE\Classes";
    let text = |path: String, name: &str| Key::open(HKLM, &format!(r"{CLASSES}\{path}")).map_or(String::new(), |k| k.text(name));
    for sub in ["InprocServer32", "LocalServer32"] {
        let path = text(format!(r"CLSID\{class}\{sub}"), "");
        if !path.is_empty() {
            return p.program(&path);
        }
    }
    // Lớp nằm trong một dịch vụ.
    let app = text(format!(r"CLSID\{class}"), "AppID");
    if !app.is_empty() {
        let service = text(format!(r"AppID\{app}"), "LocalService");
        if !service.is_empty() {
            return service_file(p, &service);
        }
    }
    // Lớp nằm trong một gói ứng dụng. Bản cũ của gói vẫn còn tên trong danh sách, nên xét từ bản mới nhất.
    let Some(index) = Key::open(HKLM, &format!(r"{CLASSES}\PackagedCom\ClassIndex\{class}")) else { return String::new() };
    for full in index.keys().iter().rev() {
        let root = package_root(full);
        if root.is_empty() {
            continue;
        }
        let pkg = format!(r"PackagedCom\Package\{full}");
        let mut file = text(format!(r"{pkg}\Class\{class}"), "DllPath");
        if file.is_empty()
            && let Some(k) = Key::open(HKLM, &format!(r"{CLASSES}\{pkg}\Class\{class}"))
        {
            file = text(format!(r"{pkg}\Server\{}", k.number("ServerId")), "Executable");
        }
        if !file.is_empty() {
            return format!(r"{root}\{}", file.replace('/', r"\"));
        }
    }
    String::new()
}

/// Đọc phần khai báo của tác vụ. Dữ liệu do chương trình khác viết nên thiếu gì thì bỏ trống.
fn parse(xml: &str, t: &mut Task) {
    let Some(d) = Node::parse(xml) else { return };
    t.author = resource_text(d.text_at("RegistrationInfo/Author")).into();
    t.about = resource_text(d.text_at("RegistrationInfo/Description")).into();
    t.hidden = d.text_at("Settings/Hidden").trim() == "true";
    for x in d.at("Triggers").map_or(&[][..], |n| &n.kids) {
        let kind = match x.name.as_str() {
            "LogonTrigger" => "logon",
            "BootTrigger" => "boot",
            "TimeTrigger" | "CalendarTrigger" => "time",
            "IdleTrigger" => "idle",
            "EventTrigger" | "WnfStateChangeTrigger" | "RegistrationTrigger" => "event",
            "SessionStateChangeTrigger" => "session",
            _ => "other",
        };
        if !t.triggers.contains(&kind) {
            t.triggers.push(kind);
        }
    }
    if let Some(who) = d.at("Principals/Principal") {
        t.user = format!("{}{}", who.text_at("UserId"), who.text_at("GroupId")).into();
        t.elevated = who.text_at("RunLevel") == "HighestAvailable";
    }
    let Some(actions) = d.at("Actions") else { return };
    let mut step = |command: String| t.steps.push(Step { command: command.trim().into(), ..Default::default() });
    for a in actions.all("Exec") {
        let cmd = a.text_at("Command").trim();
        let quote = if cmd.contains(' ') && !cmd.starts_with('"') { "\"" } else { "" };
        step(format!("{quote}{cmd}{quote} {}", a.text_at("Arguments")));
    }
    for a in actions.all("ComHandler") {
        step(format!("COM {} {}", a.text_at("ClassId").trim(), a.text_at("Data").trim()));
    }
}

/// Đổi "$(@%SystemRoot%\system32\x.dll,-100)" thành chữ thật.
fn resource_text(s: &str) -> String {
    let Some(source) = s.trim().strip_prefix("$(").filter(|r| r.starts_with('@')) else { return s.into() };
    let source = source.strip_suffix(')').unwrap_or(source);
    // Chỉ mở file trong thư mục hệ thống: chuỗi này do tác vụ tự khai, có thể trỏ sang máy khác.
    let safe = [r"@%systemroot%\", r"@%windir%\"].iter().any(|d| cut_prefix(source, d).is_some());
    if !safe || source.contains("..") {
        return String::new();
    }
    load_string(source).unwrap_or_default()
}

// ---- Bật và tắt ----

fn with_task<T>(path: &str, f: impl FnOnce(&Object) -> Result<T, Fail>) -> Result<T, Fail> {
    let _com = Com::start(MULTI_THREADED);
    let top = root()?;
    let t = unsafe { child!(top, TASK, Bstr::new(path).0 => *mut u16) }?;
    f(&t)
}

/// Một tác vụ kèm cấu hình, chưa có thông tin file.
pub fn one(p: &Paths, path: &str) -> Result<Task, Fail> {
    with_task(path, |t| Ok(read(p, t)))
}

pub fn is_on(path: &str) -> Result<bool, Fail> {
    with_task(path, |t| {
        let mut on = 0i16;
        unsafe { com!(t, ENABLED, &mut on => *mut i16) }?;
        Ok(on != 0)
    })
}

pub fn set(path: &str, on: bool) -> Result<(), Fail> {
    // VARIANT_BOOL: đúng là -1.
    with_task(path, |t| unsafe { com!(t, SET_ENABLED, if on { -1 } else { 0 } => i16) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations() {
        const SRC: &str = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>Ai đó</Author><Description>Mô tả</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger><CalendarTrigger/><TimeTrigger/><LaTrigger/></Triggers>
  <Principals><Principal id="a"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><Hidden>true</Hidden></Settings>
  <Actions Context="a"><Exec><Command>C:\Program Files\X\x.exe</Command><Arguments>/a "b c"</Arguments></Exec><Exec><Command>y.exe</Command></Exec></Actions>
</Task>"#;
        let mut t = Task::default();
        parse(SRC, &mut t);
        assert_eq!((&*t.author, &*t.about, t.hidden, &*t.user, t.elevated), ("Ai đó", "Mô tả", true, "S-1-5-18", true));
        assert_eq!(t.steps.iter().map(|s| &*s.command).collect::<Vec<_>>(), [r#""C:\Program Files\X\x.exe" /a "b c""#, "y.exe"]);
        assert_eq!(t.triggers, ["logon", "time", "other"]);
        let mut t = Task::default();
        parse("<Task><Actions><ComHandler><ClassId>{A}</ClassId></ComHandler></Actions></Task>", &mut t);
        assert_eq!(&*t.steps[0].command, "COM {A}");
        parse("<Task><Actions><Exec>", &mut t); // khai báo hỏng không được làm sập
        assert_eq!(resource_text(r"$(@\\may-khac\x.dll,-1)"), "", "không được mở file do tác vụ chỉ định");
        assert_eq!(resource_text(r"$(@%windir%\..\x.dll,-1)"), "");
    }

    #[test]
    fn never_run() {
        assert_eq!((from_date(0.0), from_date(36494.0), from_date(f64::NAN), from_date(1e300)), (0, 0, 0, 0));
        assert!(from_date(46000.5) > 1_700_000_000_000);
    }
}
