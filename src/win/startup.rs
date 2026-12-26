//! Mục khởi động: khóa Run, thư mục Startup, ứng dụng Store và bộ kích hoạt WMI.

use super::com::{Com, MULTI_THREADED, Record, wmi};
use super::ffi::*;
use super::paths::{COMMON_STARTUP, Paths, STARTUP, folder, split_args};
use super::reg::{Key, REG_DWORD};
use super::sys::*;
use super::xml::Node;
use super::{Machine, paths};
use crate::model::{Startup, Str};
use std::collections::HashMap;

pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
pub const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
pub const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
pub const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

/// Trạng thái mà Task Manager lưu. Không có giá trị nghĩa là chưa ai tắt.
pub fn approved(b: &[u8]) -> bool {
    b.first().is_none_or(|b| b & 1 == 0)
}

impl Machine {
    pub fn startup(&self) -> Vec<Startup> {
        let p = Paths::new();
        let mut out = registry(&p);
        out.extend(folders());
        out.extend(store());
        out.extend(consumers(&p));
        for s in &mut out {
            (s.file, s.system, s.guard) = self.origin(&p, &s.path);
        }
        out
    }
}

fn is_on(root: H, list: &str, name: &str) -> bool {
    Key::open(root, &format!(r"{APPROVED}\{list}")).and_then(|k| k.raw(name)).is_none_or(|(_, b)| approved(&b))
}

fn aim(s: &mut Startup, t: paths::Target) {
    (s.path, s.via, s.inline) = (t.path.into(), t.via.into(), t.inline);
}

/// Chương trình mà dòng lệnh này mở chắc chắn không còn. Không chắc thì trả lời là còn: ổ rút ra được, ổ mạng, lệnh nhờ chương
/// trình khác chạy hộ, và lệnh không ghi đủ đường dẫn đều có thể vẫn chạy được vào lúc khác.
pub fn dead(p: &Paths, command: &str) -> bool {
    const FIXED: u32 = 3;
    let t = p.target(command);
    let full = t.path.as_bytes();
    if !t.via.is_empty() || full.len() < 4 || !full[0].is_ascii_alphabetic() || &full[1..3] != br":\" {
        return false;
    }
    let base = t.path.to_lowercase();
    let said = p.expand(command).to_lowercase();
    said.contains(base.strip_suffix(".exe").unwrap_or(&base))
        && unsafe { GetDriveTypeW(wide(&t.path[..3]).as_ptr()) } == FIXED
        && matches!(std::fs::symlink_metadata(&t.path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

fn registry(p: &Paths) -> Vec<Startup> {
    let mut out = vec![];
    for (root, path, list, from) in [(HKCU, RUN, "Run", "user"), (HKLM, RUN, "Run", "machine"), (HKLM, RUN32, "Run32", "machine32")] {
        let Some(k) = Key::open(root, path) else { continue };
        for name in k.values() {
            let cmd = k.text(&name);
            if cmd.is_empty() {
                continue;
            }
            let mut s = Startup { id: format!("{from}|{name}").into(), enabled: is_on(root, list, &name), name: name.into(), from, ..Default::default() };
            aim(&mut s, p.target(&cmd));
            s.dead = dead(p, &cmd);
            s.command = cmd.into();
            out.push(s);
        }
    }
    out
}

fn folders() -> Vec<Startup> {
    let mut out = vec![];
    for (id, root, from) in [(&STARTUP, HKCU, "folder"), (&COMMON_STARTUP, HKLM, "folderAll")] {
        let dir = folder(id);
        let Some(files) = Some(&dir).filter(|d| !d.is_empty()).and_then(|d| std::fs::read_dir(d).ok()) else { continue };
        for e in files.flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_dir())) {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let full = format!(r"{dir}\{name}");
            let ext = ext_of(&name);
            let mut path = full.clone();
            if ext == ".lnk"
                && let Ok(b) = std::fs::read(&full)
                && let Some(target) = lnk_target(&b)
            {
                path = target;
            }
            out.push(Startup {
                id: format!("{from}|{name}").into(),
                name: name[..name.rfind('.').unwrap_or(name.len())].into(),
                command: full.into(),
                path: path.into(),
                from,
                enabled: is_on(root, "StartupFolder", &name),
                ..Default::default()
            });
        }
    }
    out
}

/// Ứng dụng Store tự khai mục khởi động trong gói của nó.
fn store() -> Vec<Startup> {
    let mut out = vec![];
    let Some(k) = Key::open(HKCU, STORE) else { return out };
    let known = packages();
    for pkg in k.keys() {
        let Some(pk) = Key::open(k.0, &pkg) else { continue };
        let found = known.get(&pkg.to_lowercase());
        let mut parts: Option<Vec<StoreTask>> = None; // chỉ đọc bản kê của gói có mục khởi động
        for task in pk.keys() {
            let Some((REG_DWORD, b)) = Key::open(pk.0, &task).and_then(|t| t.raw("State")) else { continue };
            let name = found.map(|f| &*f.name).filter(|n| !n.is_empty()).unwrap_or_else(|| pkg.split('_').next().unwrap_or(""));
            let root = found.map_or("", |f| &f.root);
            let parts = parts.get_or_insert_with(|| if root.is_empty() { vec![] } else { store_tasks(&manifest(root)) });
            let part = parts.iter().find(|t| t.id == task);
            let full = |file: &str| if file.is_empty() { Str::default() } else { format!(r"{root}\{file}").into() };
            out.push(Startup {
                id: format!("store|{pkg}!{task}").into(),
                name: name.into(),
                command: format!("{pkg}!{task}").into(),
                path: part.map_or(Str::default(), |t| full(&t.exe)),
                icon: part.map_or(Str::default(), |t| full(&t.app)),
                from: "store",
                enabled: matches!(u32at(&b, 0), 2 | 4),
                ..Default::default()
            });
        }
    }
    out
}

/// Chuỗi dạng "@{...}" hoặc "@file.dll,-100" mà Windows cất trong tài nguyên. None nếu không đọc được.
pub fn load_string(source: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    (unsafe { SHLoadIndirectString(wide(source).as_ptr(), buf.as_mut_ptr(), buf.len() as u32, 0) } == 0).then(|| from_wide(&buf))
}

/// Một mục khởi động ghi trong bản kê của gói.
#[derive(PartialEq, Debug)]
struct StoreTask {
    id: String,
    exe: String, // file sẽ được chạy
    app: String, // file chính của ứng dụng
}

fn manifest(root: &str) -> String {
    const MOST: u64 = 4 << 20;
    let file = format!(r"{root}\AppxManifest.xml");
    let small = std::fs::metadata(&file).is_ok_and(|m| m.len() <= MOST);
    small.then(|| std::fs::read_to_string(&file).ok()).flatten().unwrap_or_default()
}

fn store_tasks(xml: &str) -> Vec<StoreTask> {
    // Đường dẫn luôn tính từ thư mục của gói. Có ".." hoặc ổ đĩa thì không phải bản kê hợp lệ.
    let inside = |s: &str| {
        let s = s.replace('/', r"\");
        if s.contains(':') || s.starts_with('\\') || s.split('\\').any(|d| d == "..") { String::new() } else { s }
    };
    let Some(n) = Node::parse(xml.trim_start_matches('\u{feff}')) else { return vec![] };
    let mut out = vec![];
    for app in n.at("Applications").iter().flat_map(|a| a.all("Application")) {
        let main = inside(app.attr("Executable"));
        for e in app.at("Extensions").iter().flat_map(|e| e.all("Extension")).filter(|e| e.attr("Category") == "windows.startupTask") {
            let own = inside(e.attr("Executable"));
            for t in e.all("StartupTask") {
                out.push(StoreTask { id: t.attr("TaskId").into(), exe: if own.is_empty() { main.clone() } else { own.clone() }, app: main.clone() });
            }
        }
    }
    out
}

struct Package {
    name: String,
    root: String,
}

/// Các gói đã cài, theo mã họ gói viết thường.
fn packages() -> HashMap<String, Package> {
    let mut out = HashMap::new();
    let Some(k) = Key::open(HKCU, PACKAGES) else { return out };
    for full in k.keys() {
        // Tên đầy đủ: tên_phiênbản_kiếntrúc_tàinguyên_mãhãng. Mã họ gói: tên_mãhãng.
        let part: Vec<&str> = full.split('_').collect();
        let Some(pk) = Key::open(k.0, &full).filter(|_| part.len() == 5) else { continue };
        let (mut name, root) = (pk.text("DisplayName"), pk.text("PackageRootFolder"));
        if name.starts_with("@{") {
            name = load_string(&name).unwrap_or_default();
        }
        // Gói tài nguyên cùng họ không chứa chương trình nào.
        if part[3].is_empty() && !(name.is_empty() && root.is_empty()) {
            out.insert(format!("{}_{}", part[0], part[4]).to_lowercase(), Package { name, root });
        }
    }
    out
}

/// Thư mục của một gói đã cài.
pub fn package_root(full: &str) -> String {
    Key::open(HKCU, &format!(r"{PACKAGES}\{full}")).map_or(String::new(), |k| k.text("PackageRootFolder"))
}

/// Đường dẫn đích trong file lối tắt, theo tài liệu MS-SHLLINK.
pub fn lnk_target(b: &[u8]) -> Option<String> {
    const HAS_LIST: u32 = 1;
    const HAS_INFO: u32 = 2;
    if b.len() < 76 || u32at(b, 0) != 76 {
        return None;
    }
    let flags = u32at(b, 20);
    let mut at = 76;
    if flags & HAS_LIST != 0 {
        b.get(at..at + 2)?;
        at += 2 + u16at(b, at) as usize;
    }
    let mut info = b.get(at..).filter(|i| flags & HAS_INFO != 0 && i.len() >= 28)?;
    info = info.get(..u32at(info, 0) as usize).unwrap_or(info);
    if info.len() < 28 || u32at(info, 8) & 1 == 0 {
        return None; // không phải ổ trên máy này
    }
    if u32at(info, 4) >= 0x24 && info.len() >= 36 {
        // Có thêm bản Unicode.
        let p = u32at(info, 28) as usize;
        let s = info.get(p..).filter(|_| p > 0).map_or(String::new(), text_z);
        if !s.is_empty() {
            return Some(s);
        }
    }
    let s = info.get(u32at(info, 16) as usize..)?;
    Some(ansi(&s[..s.iter().position(|c| *c == 0)?])).filter(|s| !s.is_empty())
}

/// Đổi chuỗi theo bảng mã của máy.
pub fn ansi(b: &[u8]) -> String {
    let mut buf = vec![0u16; b.len() + 1];
    let n = if b.is_empty() { 0 } else { unsafe { MultiByteToWideChar(0, 0, b.as_ptr(), b.len() as i32, buf.as_mut_ptr(), buf.len() as i32) } };
    from_wide(&buf[..n.max(0) as usize])
}

// ---- Bộ kích hoạt WMI ----

/// Các bộ kích hoạt WMI có chạy chương trình hoặc kịch bản. Chúng không hiện trong Task Manager hay danh sách tác vụ, nên là
/// chỗ bám quen thuộc của mã độc. Loại chỉ ghi nhật ký thì bỏ qua.
fn consumers(p: &Paths) -> Vec<Startup> {
    let _com = Com::start(MULTI_THREADED);
    let mut out = vec![];
    for space in [r"root\subscription", r"root\default"] {
        let names = ["__CLASS", "Name", "CommandLineTemplate", "ExecutablePath", "ScriptText", "ScriptFileName"];
        let list = wmi(space, "SELECT * FROM __EventConsumer", &names).unwrap_or_default();
        if list.is_empty() {
            continue;
        }
        let links = wmi(space, "SELECT * FROM __FilterToConsumerBinding", &["Consumer"]).unwrap_or_default();
        for r in &list {
            let Some(mut s) = consumer(p, r) else { continue };
            // Đường dẫn dạng CommandLineEventConsumer.Name="..."
            let link = format!(".name=\"{}\"", r.text("Name").replace('\\', r"\\").replace('"', "\\\"").to_lowercase());
            s.enabled = links.iter().any(|l| l.text("Consumer").to_lowercase().contains(&link));
            out.push(s);
        }
    }
    out
}

fn consumer(p: &Paths, r: &Record) -> Option<Startup> {
    let name = r.text("Name");
    let mut s = Startup { id: format!("wmi|{name}").into(), name: name.into(), from: "wmi", ..Default::default() };
    match r.text("__CLASS") {
        "CommandLineEventConsumer" => {
            let mut cmd = r.text("CommandLineTemplate").to_string();
            let exe = r.text("ExecutablePath");
            if !exe.is_empty() {
                let args = split_args(&cmd);
                cmd = format!("\"{exe}\" {}", args.get(1..).unwrap_or(&[]).join(" ")).trim_end().into();
            }
            aim(&mut s, p.target(&cmd));
            s.command = cmd.into();
        }
        "ActiveScriptEventConsumer" => {
            s.via = "scrcons.exe".into();
            s.path = r.text("ScriptFileName").into();
            s.inline = s.path.is_empty();
            s.command = if s.inline { r.text("ScriptText").into() } else { s.path.clone() };
        }
        _ => return None,
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::com::Value;

    #[test]
    fn approved_states() {
        for (b, want) in [(&[][..], true), (&[2, 0, 0, 0], true), (&[6, 0], true), (&[3, 0, 0, 0, 1], false), (&[7], false)] {
            assert_eq!(approved(b), want, "{b:?}");
        }
    }

    #[test]
    fn only_sure_things_are_dead() {
        let p = Paths::new();
        let here = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let gone = format!("{here}.khong-co.exe");
        assert!(dead(&p, &format!("\"{gone}\" -min")) && dead(&p, &gone));
        for alive in [here.as_str(), &format!("rundll32.exe \"{gone}\",x"), "khongco.exe -a", r"\\may-khac\x\a.exe", r"%KHONG_CO%\a.exe", ""] {
            assert!(!dead(&p, alive), "{alive}");
        }
    }

    #[test]
    fn store_manifests() {
        let app = |exe: &str, own: &str| {
            format!(
                r#"<Package xmlns:u="x"><Applications><Application Id="A" Executable="{exe}"><Extensions><u:Extension Category="windows.protocol"/><u:Extension Category="windows.startupTask"{own}><u:StartupTask TaskId="T" Enabled="false"/></u:Extension></Extensions></Application></Applications></Package>"#
            )
        };
        let one = |xml: &str| store_tasks(xml).pop().map(|t| (t.id, t.exe, t.app));
        let want = |exe: &str, app: &str| Some(("T".to_string(), exe.to_string(), app.to_string()));
        assert_eq!(one(&app("gui/a.exe", r#" Executable="agent\b.exe""#)), want(r"agent\b.exe", r"gui\a.exe"));
        assert_eq!(one(&format!("\u{feff}{}", app("a.exe", ""))), want("a.exe", "a.exe"));
        // Bản kê không được trỏ ra ngoài thư mục của gói.
        for bad in [r"..\x.exe", r"a\..\..\x.exe", r"C:\x.exe", r"\\may\x.exe"] {
            assert_eq!(one(&app(bad, "")), want("", ""), "{bad}");
        }
        assert!(store_tasks("").is_empty() && store_tasks("<Package>").is_empty());
    }

    #[test]
    fn shortcuts() {
        const TARGET: &str = r"C:\x\a.exe";
        let mut b = vec![0u8; 76];
        (b[0], b[20]) = (76, 1 | 2);
        b.extend([3, 0, 9, 9, 9]); // danh sách mục, phải bỏ qua
        let mut info = vec![0u8; 28];
        (info[4], info[8], info[16]) = (28, 1, 28);
        info.extend(TARGET.as_bytes());
        info.push(0);
        info[0] = info.len() as u8;
        b.extend(info);
        assert_eq!(lnk_target(&b).as_deref(), Some(TARGET));
        // Người lạ đặt được file vào thư mục Startup, nên file cụt hay hỏng không được làm sập S-ware.
        for n in 0..b.len() {
            lnk_target(&b[..n]);
            let mut bad = b.clone();
            bad[n] = 0xff;
            lnk_target(&bad);
        }
    }

    #[test]
    fn wmi_consumers() {
        let p = paths::sample();
        let rec = |fields: &[(&'static str, &str)]| Record(fields.iter().map(|(k, v)| (*k, Value::Text(v.to_string()))).collect());
        let s = consumer(
            &p,
            &rec(&[("__CLASS", "CommandLineEventConsumer"), ("Name", "a"), ("ExecutablePath", r"C:\x y\a.exe"), ("CommandLineTemplate", "a.exe /b c")]),
        );
        let s = s.unwrap();
        assert_eq!((&*s.id, &*s.command, &*s.path, s.inline), ("wmi|a", r#""C:\x y\a.exe" /b c"#, r"C:\x y\a.exe", false));
        let s = consumer(&p, &rec(&[("__CLASS", "ActiveScriptEventConsumer"), ("ScriptText", "x = 1")])).unwrap();
        assert_eq!((&*s.via, &*s.command, s.inline), ("scrcons.exe", "x = 1", true));
        assert!(consumer(&p, &rec(&[("__CLASS", "NTEventLogEventConsumer")])).is_none());
    }
}
