//! Cài, chuyển chỗ và gỡ S-ware.
//!
//! S-ware nằm trong một thư mục mà chỉ quản trị viên ghi được, dù người dùng chọn cài ở đâu. Nếu không thì mã độc thường cũng
//! thay được file, rồi chờ người dùng cấp quyền quản trị cho bản giả.

use super::change::{exit_code, read_exit, run_elevated};
use super::com::{APARTMENT, Com, Object, child, com, create, hr};
use super::detail::is_elevated;
use super::ffi::*;
use super::paths::{data_dir, folder};
use super::reg::{Key, REG_DWORD, REG_SZ};
use super::sys::*;
use crate::codec::{base64_url, from_base64_url};
use crate::json::{Json, obj};
use crate::model::{Fail, InstallTarget};
use crate::sha;
use std::io::ErrorKind;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{fs, thread};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\S-ware";
const EXE: &str = "S-ware.exe";
const PUBLIC_DESKTOP: Guid = Guid(0xC4AA340D, 0xF20F, 0x4863, [0xAF, 0xEF, 0xF8, 0x7E, 0xF2, 0xE6, 0xBA, 0x25]);
const COMMON_PROGRAMS: Guid = Guid(0x0139D44E, 0x6AFE, 0x49F2, [0x86, 0x90, 0x3D, 0xAF, 0xCA, 0xE6, 0xFF, 0xB8]);

/// Lớp cửa sổ của khay và mã lệnh Thoát. Bộ cài của mọi phiên bản đều dùng hai giá trị này để bảo bản đang chạy tự thoát, nên
/// không được đổi.
pub const TRAY: &str = "SwareTray";
pub const QUIT: usize = 2;

// Việc của tiến trình có quyền quản trị, đi qua cùng tham số với danh sách thay đổi. Dấu chấm than không có trong base64 nên
// không lẫn với danh sách đó. Sau dấu hai chấm là Job.
const INSTALL: &str = "!cai-dat:";
const REMOVE: &str = "!go-bo:";
const CLEAN: &str = "!don:";

#[derive(Default)]
struct Job {
    dir: String,
    desktop: bool,
}

impl Job {
    fn arg(&self, kind: &str) -> String {
        kind.to_string() + &base64_url(obj([("Dir", (&self.dir).into()), ("Desktop", self.desktop.into())]).to_string().as_bytes())
    }
    fn parse(s: &str) -> Option<Job> {
        let v = Json::parse(&String::from_utf8(from_base64_url(s)?).ok()?)?;
        Some(Job { dir: v.get("Dir").str().into(), desktop: v.get("Desktop").bool() })
    }
}

/// Đọc từ HKLM, nơi chỉ quản trị viên ghi được. Rỗng nếu chưa cài.
fn info(name: &str) -> String {
    Key::open(HKLM, UNINSTALL).map_or(String::new(), |k| k.text(name))
}
pub fn installed_dir() -> String {
    info("InstallLocation")
}
pub fn installed_version() -> String {
    info("DisplayVersion")
}
pub fn has_desktop_link() -> bool {
    fs::metadata(desktop_link()).is_ok()
}

/// Bản đang chạy có phải bản đã cài không.
pub fn installed() -> bool {
    let dir = installed_dir();
    !dir.is_empty() && std::env::current_exe().is_ok_and(|e| dir_of(&e.to_string_lossy()).eq_ignore_ascii_case(&dir))
}

fn program_files() -> String {
    Key::open(HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion").map_or(String::new(), |k| k.text("ProgramFilesDir"))
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
fn within(dir: &str, parent: &str) -> bool {
    !parent.is_empty() && dir.to_lowercase().strip_prefix(&parent.to_lowercase()).is_some_and(|rest| rest.len() > 1 && rest.starts_with('\\'))
}

/// Đổi chữ người dùng nhập thành thư mục của S-ware. Luôn là một thư mục riêng tên S-ware, vì bộ cài khóa quyền ghi của nó và
/// gỡ cài đặt sẽ xóa nó.
fn clean_target(text: &str) -> Option<String> {
    let text = text.trim().trim_matches('"');
    let b = text.as_bytes();
    if !(3..=180).contains(&b.len()) || !b[0].is_ascii_alphabetic() || b[1] != b':' || !matches!(b[2], b'\\' | b'/') {
        return None;
    }
    if text[2..].contains(|c: char| c < ' ' || r#"<>:"|?*"#.contains(c)) {
        return None;
    }
    let mut parts: Vec<&str> = vec![];
    for p in text[3..].split(['\\', '/']) {
        match p {
            "" | "." => {}
            ".." => _ = parts.pop(),
            _ if p.ends_with(['.', ' ']) => return None, // Windows tự bỏ dấu chấm và dấu cách ở cuối tên
            _ => parts.push(p),
        }
    }
    if !parts.last().is_some_and(|p| p.eq_ignore_ascii_case("S-ware")) {
        parts.push("S-ware");
    }
    Some(format!(r"{}\{}", &text[..2], parts.join(r"\")))
}

/// Xét thư mục mà không thay đổi gì. Chữ rỗng thì lấy nơi đã cài, hoặc Program Files.
pub fn check_target(text: &str) -> InstallTarget {
    const FIXED: u32 = 3;
    const KEEPS_ACL: u32 = 0x8;
    let mine = installed_dir();
    let text = match text {
        "" if mine.is_empty() => program_files(),
        "" => mine.clone(),
        t => t.into(),
    };
    let Some(dir) = clean_target(&text) else { return InstallTarget { dir: text, problem: "path", ..Default::default() } };
    let root = wide(&dir[..3]);
    let (mut flags, mut free) = (0, 0u64);
    let good = unsafe {
        GetDriveTypeW(root.as_ptr()) == FIXED && {
            GetDiskFreeSpaceExW(root.as_ptr(), &mut free, 0, 0);
            GetVolumeInformationW(root.as_ptr(), 0, 0, 0, 0, &mut flags, 0, 0) != 0
        }
    };
    let problem = if !good {
        "drive"
    } else if flags & KEEPS_ACL == 0 {
        "format"
    } else if within(&dir, win_dir()) {
        "windows"
    } else if free < 50 << 20 {
        "space"
    } else if !vacant(&dir, same(&dir, &mine)) {
        "taken"
    } else {
        ""
    };
    InstallTarget { weak: !within(&dir, &program_files()), dir, free, problem }
}

/// Ở dir chưa có gì ngoài S-ware cũ, nếu ours. Thư mục còn file lạ thì không cài: Windows nạp DLL nằm cạnh chương trình, nên một
/// DLL đặt sẵn ở đó sẽ chạy cùng S-ware.
fn vacant(dir: &str, ours: bool) -> bool {
    match fs::symlink_metadata(dir) {
        Err(e) => e.kind() == ErrorKind::NotFound,
        Ok(m) if !m.is_dir() => false, // gồm cả thư mục chỉ trỏ sang nơi khác
        Ok(_) => fs::read_dir(dir).is_ok_and(|mut l| l.all(|e| ours && e.is_ok_and(|e| e.file_name().eq_ignore_ascii_case(EXE)))),
    }
}

fn as_admin(job: String) -> Result<(), Fail> {
    read_exit(run_elevated(&job)?, 0).1
}
/// Cài chính file đang chạy vào dir.
pub fn install(dir: &str, desktop: bool) -> Result<(), Fail> {
    as_admin(Job { dir: dir.into(), desktop }.arg(INSTALL))
}
/// Cài mà không hỏi nơi cài. Trống thì dùng nơi đã cài hoặc Program Files; lối tắt trên màn hình nền giữ như cũ.
pub fn install_here(dir: &str) -> Result<(), Fail> {
    let t = check_target(dir);
    if t.problem.is_empty() { install(&t.dir, has_desktop_link()) } else { Err(Fail::Gone) }
}
/// Gỡ bản đã cài. Dữ liệu của người dùng được giữ, vì nhật ký ở đó là đường duy nhất để biết đã đổi gì.
pub fn uninstall() -> Result<(), Fail> {
    as_admin(Job::default().arg(REMOVE))
}

/// Mở bản đã cài bằng quyền của người dùng, không phải quyền quản trị.
pub fn open_installed() -> Result<(), Fail> {
    let dir = installed_dir();
    if dir.is_empty() {
        return Err(Fail::Gone);
    }
    Command::new(format!(r"{dir}\{EXE}")).current_dir(&*SYS_DIR).spawn().map(|_| ()).map_err(io)
}

/// Bảo bản S-ware đang chạy tự thoát, vì Windows không cho ghi đè file đang chạy. Chỉ gọi sau khi người dùng đã cấp quyền: họ
/// bấm từ chối thì bản đang chạy phải còn nguyên.
fn close_other() -> Result<(), Fail> {
    const COMMAND: u32 = 0x111;
    let name = wide(TRAY);
    let find = || unsafe { FindWindowW(name.as_ptr(), std::ptr::null()) };
    let h = find();
    if h == 0 {
        return Ok(());
    }
    unsafe { PostMessageW(h, COMMAND, QUIT, 0) };
    for _ in 0..50 {
        thread::sleep(Duration::from_millis(100));
        if find() == 0 {
            return Ok(());
        }
    }
    Err(Fail::Slow)
}

/// Phần chạy trong tiến trình có quyền quản trị. Trả về mã thoát.
pub fn run_job(arg: &str, version: &str) -> i32 {
    let (kind, rest) = arg.split_at(arg.find(':').map_or(arg.len(), |i| i + 1));
    let Some(job) = Job::parse(rest) else { return exit_code(0, Err(Fail::Gone)) };
    if !is_elevated() {
        return exit_code(0, Err(Fail::Denied));
    }
    exit_code(
        0,
        match kind {
            INSTALL => close_other().and_then(|_| put(&job, version)),
            REMOVE => close_other().and_then(|_| take_away()),
            CLEAN => {
                clean(&job.dir, Duration::from_secs(600));
                Ok(())
            }
            _ => Err(Fail::Gone),
        },
    )
}

fn io(e: std::io::Error) -> Fail {
    fail(e.raw_os_error().unwrap_or(0) as u32, "file")
}
/// Xóa mà file vốn không có thì cũng coi như xong.
fn gone(r: std::io::Result<()>) -> Result<(), Fail> {
    match r {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(io(e)),
        _ => Ok(()),
    }
}

/// Tạo thư mục mà chỉ Windows và quản trị viên được sửa, người khác chỉ đọc và chạy. Không nhận quyền từ thư mục mẹ, vì ngoài
/// Program Files thì thư mục mẹ thường cho mọi chương trình ghi vào.
fn make_locked(dir: &str) -> Result<(), Fail> {
    const RULES: &str = "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";
    unsafe {
        let mut sd = 0;
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(RULES).as_ptr(), 1, &mut sd, 0) == 0 {
            return Err(os_fail("SecurityDescriptor"));
        }
        let sa = SecurityAttributes { size: size_of::<SecurityAttributes>() as u32, descriptor: sd, inherit: 0 };
        let r = if CreateDirectoryW(wide(dir).as_ptr(), &sa) == 0 { Err(os_fail("CreateDirectory")) } else { Ok(()) };
        LocalFree(sd as _);
        r
    }
}

fn put(job: &Job, version: &str) -> Result<(), Fail> {
    let t = check_target(&job.dir);
    if !t.problem.is_empty() || !same(&t.dir, &job.dir) {
        return Err(Fail::Gone);
    }
    let (dir, old) = (t.dir, installed_dir());
    let program = fs::read(std::env::current_exe().map_err(io)?).map_err(io)?;
    let exe = format!(r"{dir}\{EXE}");
    fs::create_dir_all(dir_of(&dir)).map_err(io)?;
    // Luôn tạo lại thư mục, kể cả khi cập nhật: thư mục có sẵn có thể do chương trình khác dựng lên để giữ quyền ghi. Lệnh xóa
    // thư mục chỉ làm được khi nó trống.
    remove_soon(&exe, Duration::from_secs(5))?;
    gone(fs::remove_dir(&dir))?;
    make_locked(&dir)?;
    fs::write(&exe, &program).map_err(io)?;
    shortcut(&menu_link(), &exe, &dir)?;
    if job.desktop {
        shortcut(&desktop_link(), &exe, &dir)?;
    } else {
        gone(fs::remove_file(desktop_link()))?;
    }
    let command = format!("\"{exe}\" --go-bo");
    let silent = format!("{command} --silent");
    for (name, v) in [
        ("DisplayName", "S-ware"),
        ("DisplayVersion", version),
        ("Publisher", "MoanKi-studycode"),
        ("DisplayIcon", &exe),
        ("InstallLocation", &dir),
        ("UninstallString", &command),
        ("QuietUninstallString", &silent),
        ("URLInfoAbout", "https://github.com/MoanKi-studycode/s-ware"),
    ] {
        let b: Vec<u8> = wide(v).into_iter().flat_map(u16::to_le_bytes).collect();
        write(name, REG_SZ, &b)?;
    }
    for (name, v) in [("EstimatedSize", program.len() as u32 >> 10), ("NoModify", 1), ("NoRepair", 1)] {
        write(name, REG_DWORD, &v.to_le_bytes())?;
    }
    if !old.is_empty() && !same(&old, &dir) {
        clean(&old, Duration::from_secs(5));
    }
    Ok(())
}

fn write(name: &str, kind: u32, b: &[u8]) -> Result<(), Fail> {
    const WRITE: u32 = 0x20006;
    let mut k = 0;
    unsafe {
        check(RegCreateKeyExW(HKLM, wide(UNINSTALL).as_ptr(), 0, std::ptr::null(), 0, WRITE, 0, &mut k, std::ptr::null_mut()), "RegCreateKeyEx")?;
        let k = Key(k);
        check(RegSetValueExW(k.0, wide(name).as_ptr(), 0, kind, b.as_ptr(), b.len() as u32), "RegSetValueEx")
    }
}

/// Chỉ xóa đúng những gì put đã tạo.
fn take_away() -> Result<(), Fail> {
    const NOT_FOUND: u32 = 2;
    let dir = installed_dir();
    if dir.is_empty() {
        return Err(Fail::Gone);
    }
    gone(fs::remove_file(menu_link()))?;
    gone(fs::remove_file(desktop_link()))?;
    for key in [UNINSTALL, super::change::REMOVED] {
        match unsafe { RegDeleteTreeW(HKLM, wide(key).as_ptr()) } {
            NOT_FOUND => {}
            r => check(r, "RegDeleteTree")?,
        }
    }
    if std::env::current_exe().is_ok_and(|e| same(dir_of(&e.to_string_lossy()), &dir)) {
        return clean_later(&dir);
    }
    clean(&dir, Duration::from_secs(5));
    Ok(())
}

/// Nhờ một bản sao trong thư mục tạm của Windows xóa dir, vì chương trình không tự xóa được file mà nó đang chạy từ đó. Bản sao
/// nằm trong thư mục bị khóa, để không ai thay được nó trước khi nó chạy.
fn clean_later(dir: &str) -> Result<(), Fail> {
    let program = fs::read(format!(r"{dir}\{EXE}")).map_err(io)?;
    // Tên chỉ cần chưa có ai dùng: thư mục đã có thì lệnh tạo báo lỗi chứ không dùng lại.
    let seed = format!("{} {}", now_ms(), std::process::id());
    let temp = format!(r"{}\Temp\S-ware-{}", win_dir(), &sha::hex(&sha::sha256(seed.as_bytes()))[..10]);
    make_locked(&temp)?;
    let exe = format!(r"{temp}\{EXE}");
    fs::write(&exe, program).map_err(io)?;
    delete_later(&exe);
    delete_later(&temp);
    let job = Job { dir: dir.into(), desktop: false }.arg(CLEAN);
    let mut c = Command::new(&exe);
    c.args(["--thuc-hien", &job]).current_dir(&*SYS_DIR).env_clear().env("SystemRoot", win_dir()).creation_flags(0);
    c.spawn().map(|_| ()).map_err(io)
}

/// Xóa file của S-ware trong dir. Chỉ xóa thư mục khi đã trống.
fn clean(dir: &str, patience: Duration) {
    let exe = format!(r"{dir}\{EXE}");
    if remove_soon(&exe, patience).is_err() {
        delete_later(&exe);
    }
    if gone(fs::remove_dir(dir)).is_err() {
        delete_later(dir);
    }
}

/// Xóa file, chờ tối đa patience nếu bản vừa thoát còn giữ nó.
fn remove_soon(path: &str, patience: Duration) -> Result<(), Fail> {
    let end = Instant::now() + patience;
    loop {
        match gone(fs::remove_file(path)) {
            Err(_) if Instant::now() < end => thread::sleep(Duration::from_millis(200)),
            r => return r,
        }
    }
}

/// Nhờ Windows xóa ở lần khởi động sau.
fn delete_later(path: &str) {
    const AFTER_RESTART: u32 = 4;
    unsafe { MoveFileExW(wide(path).as_ptr(), std::ptr::null(), AFTER_RESTART) };
}

fn menu_link() -> String {
    folder(&COMMON_PROGRAMS) + r"\S-ware.lnk"
}
fn desktop_link() -> String {
    folder(&PUBLIC_DESKTOP) + r"\S-ware.lnk"
}

/// Bộ nhớ đệm của phần hiển thị trang web, chỉ các bản trước 0.6 mới dùng.
pub fn drop_old_cache() {
    let dir = data_dir();
    if !dir.is_empty() {
        _ = fs::remove_dir_all(dir + r"\cua-so");
    }
}

/// Mở hộp chọn thư mục của Windows, bắt đầu từ start hoặc thư mục mẹ gần nhất đang có. None khi người dùng bấm Hủy.
pub fn pick_folder(title: &str, start: &str) -> Result<Option<String>, Fail> {
    const PICKER: Guid = Guid(0xDC1C5A9C, 0xE88A, 0x4DDE, [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7]);
    const DIALOG: Guid = Guid(0xD57C7288, 0xD4AD, 0x4768, [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60]);
    const ITEM: Guid = Guid(0x43826D1E, 0xE718, 0x42EE, [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE]);
    const FOLDERS_ON_DISK: u32 = 0x20 | 0x40;
    const AS_PATH: u32 = 0x80058000;
    const CANCELLED: i32 = 0x800704C7u32 as i32;
    let _com = Com::start(APARTMENT);
    let d = create(&PICKER, &DIALOG)?;
    unsafe {
        com!(d, 9, FOLDERS_ON_DISK => u32)?; // SetOptions
        _ = com!(d, 17, wide(title).as_ptr() => W); // SetTitle
        let mut dir = start;
        while dir.len() >= 2 {
            let mut item = std::ptr::null_mut();
            let path = if dir.len() == 2 { format!(r"{dir}\") } else { dir.into() };
            if SHCreateItemFromParsingName(wide(&path).as_ptr(), 0, &ITEM, &mut item) == 0 && !item.is_null() {
                let item = Object(item);
                _ = com!(d, 12, item.0 => P); // SetFolder
                break;
            }
            dir = dir_of(dir);
        }
        // Gắn vào cửa sổ người dùng vừa bấm, nếu không hộp thoại có thể nằm khuất phía sau.
        let show: unsafe extern "system" fn(P, H) -> i32 = std::mem::transmute(d.slot(3));
        match show(d.0, GetForegroundWindow()) {
            CANCELLED => return Ok(None),
            r => hr(r, "Show")?,
        }
        let item = child!(d, 20)?; // GetResult
        let mut p: *mut u16 = std::ptr::null_mut();
        com!(item, 5, AS_PATH => u32, &mut p => *mut *mut u16)?; // GetDisplayName
        let path = from_ptr(p);
        CoTaskMemFree(p.cast());
        Ok(Some(path))
    }
}

/// Tạo lối tắt.
fn shortcut(link: &str, exe: &str, dir: &str) -> Result<(), Fail> {
    const LINK: Guid = Guid(0x00021401, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const SHELL_LINK: Guid = Guid(0x000214F9, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const PERSIST_FILE: Guid = Guid(0x0000010B, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    let _com = Com::start(APARTMENT);
    let o = create(&LINK, &SHELL_LINK)?;
    unsafe {
        com!(o, 20, wide(exe).as_ptr() => W)?; // SetPath
        com!(o, 9, wide(dir).as_ptr() => W)?; // SetWorkingDirectory
        com!(o, 7, wide("S-ware").as_ptr() => W)?; // SetDescription
        let f = child!(o, 0, &PERSIST_FILE => *const Guid)?;
        com!(f, 6, wide(link).as_ptr() => W, 1 => i32) // Save
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::store::scratch;
    use crate::win::startup::lnk_target;

    #[test]
    fn link_points_at_the_program() {
        let dir = scratch("link");
        fs::create_dir_all(&dir).unwrap();
        let link = dir.join("S-ware thử.lnk");
        let exe = format!(r"{}\notepad.exe", *SYS_DIR);
        shortcut(&link.to_string_lossy(), &exe, &SYS_DIR).unwrap();
        assert!(same(&lnk_target(&fs::read(link).unwrap()).unwrap(), &exe));
    }

    /// Không có quyền quản trị thì không được bắt đầu cài hay gỡ, để không dở dang giữa chừng.
    #[test]
    fn needs_admin() {
        if is_elevated() {
            return;
        }
        for kind in [INSTALL, REMOVE, CLEAN] {
            let job = Job { dir: r"C:\S-ware".into(), desktop: false }.arg(kind);
            assert_eq!(read_exit(run_job(&job, "0.0.0") as u32, 0).1, Err(Fail::Denied), "{kind}");
        }
        assert_eq!(read_exit(run_job("!cai-dat:!!", "0.0.0") as u32, 0).1, Err(Fail::Gone));
    }

    #[test]
    fn targets() {
        for (text, want) in [
            (r"E:\Programs", r"E:\Programs\S-ware"),
            ("E:/Programs/", r"E:\Programs\S-ware"),
            (r#""D:\a b""#, r"D:\a b\S-ware"),
            (r"E:\", r"E:\S-ware"),
            (r"E:\x\s-WARE", r"E:\x\s-WARE"),
            (r"E:\a\..\b", r"E:\b\S-ware"),
        ] {
            assert_eq!(clean_target(text).as_deref(), Some(want), "{text}");
        }
        let long = format!(r"E:\{}", "a".repeat(300));
        for text in ["", "E:", "Programs", r"\\may\chung", r"\\?\E:\x", r"E:x\y", r"E:\a:b", r"E:\a*", r"E:\a. \b", "E:\\a\nb", &long] {
            assert_eq!(clean_target(text), None, "{text:?}");
        }
        assert_eq!(check_target(win_dir()).problem, "windows");
        assert!(!check_target(&program_files()).weak);
        assert!(within(r"C:\a\b", r"c:\A") && !within(r"C:\ab\c", r"C:\a") && !within(r"C:\a", r"C:\a"));
    }

    #[test]
    fn only_empty_folders() {
        let dir = scratch("vacant");
        fs::create_dir_all(&dir).unwrap();
        let d = dir.to_string_lossy();
        assert!(vacant(&d, false) && vacant(&format!(r"{d}\chưa có"), false));
        fs::write(dir.join(EXE), "").unwrap();
        assert!(!vacant(&d, false) && vacant(&d, true), "S-ware.exe có sẵn chỉ được chấp nhận ở nơi đã cài");
        fs::write(dir.join("version.dll"), "").unwrap();
        assert!(!vacant(&d, true), "DLL đặt sẵn cạnh S-ware phải bị từ chối");
    }

    /// Cài, chuyển chỗ rồi gỡ thật, nên chỉ chạy trên máy ảo của GitHub.
    #[test]
    #[ignore = "chỉ chạy trên máy ảo của GitHub"]
    fn live_install() {
        crate::win::live::on_ci();
        let run = |arg: String, version: &str| read_exit(run_job(&arg, version) as u32, 0).1.unwrap();
        let first = check_target("").dir;
        let second = r"C:\S-ware-thu\S-ware".to_string();
        for (i, dir) in [&first, &first, &second].into_iter().enumerate() {
            let version = format!("0.0.{i}"); // cài, cập nhật, chuyển chỗ
            run(Job { dir: dir.clone(), desktop: i != 1 }.arg(INSTALL), &version);
            assert_eq!(installed_version(), version);
            assert!(same(&installed_dir(), dir));
            assert_eq!(has_desktop_link(), i != 1, "lần {i}");
            let exe = format!(r"{dir}\{EXE}");
            assert!(same(&lnk_target(&fs::read(menu_link()).unwrap()).unwrap(), &exe));
            assert_eq!(info("UninstallString"), format!("\"{exe}\" --go-bo"));
            assert_eq!(info("QuietUninstallString"), format!("\"{exe}\" --go-bo --silent"));
            // Chỉ Windows và quản trị viên được ghi, và không có quyền nào lấy từ thư mục mẹ.
            // icacls ghi theo bảng mã của console, nhưng phần cần đếm chỉ là chữ ASCII.
            let acl = String::from_utf8_lossy(&super::run(Duration::from_secs(20), "icacls.exe", &[dir]).unwrap()).into_owned();
            let n = |s: &str| acl.matches(s).count();
            assert_eq!((n("(I)"), n(":(OI)(CI)"), n("(F)"), n("(RX)")), (0, 3, 2, 1), "{acl}");
        }
        assert!(fs::metadata(&first).is_err(), "chuyển chỗ rồi mà nơi cũ còn sót");
        run(Job::default().arg(REMOVE), "");
        for path in [second, menu_link(), desktop_link()] {
            assert!(fs::metadata(&path).is_err(), "còn sót {path}");
        }
        assert_eq!(installed_version(), "");
        _ = fs::remove_dir(r"C:\S-ware-thu");
    }
}
