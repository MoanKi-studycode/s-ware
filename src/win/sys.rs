//! Thư mục hệ thống, đường dẫn thiết bị, chạy công cụ của Windows, và vài hàm nhỏ mà mọi phần khác đều cần.

use super::ffi::*;
use crate::model::Fail;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Đổi sang chuỗi của Windows. Chữ có ký tự NUL ở giữa thì trả về rỗng: Windows sẽ cắt ở đó, và phần còn lại là một tên khác.
pub fn wide(s: &str) -> Vec<u16> {
    if s.contains('\0') {
        return vec![0];
    }
    s.encode_utf16().chain([0]).collect()
}

/// Đọc chuỗi tới ký tự NUL.
pub fn from_wide(b: &[u16]) -> String {
    let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}

/// Đọc chuỗi mà Windows trả về bằng con trỏ.
///
/// # Safety
/// p phải là null, hoặc trỏ tới một chuỗi kết thúc bằng NUL.
pub unsafe fn from_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

// Đọc số trong vùng nhớ do Windows điền. Vượt biên thì trả về 0, vì dữ liệu cụt không được làm sập S-ware.
pub fn u16at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
pub fn u32at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
pub fn u64at(b: &[u8], at: usize) -> u64 {
    u32at(b, at) as u64 | (u32at(b, at + 4) as u64) << 32
}

/// Đọc chuỗi UTF-16 trong một dãy byte.
pub fn decode(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u)
}

/// Như trên nhưng dừng ở ký tự NUL. Không có NUL thì coi như dữ liệu cụt.
pub fn text_z(b: &[u8]) -> String {
    b.chunks_exact(2).position(|c| c == [0, 0]).map_or(String::new(), |n| decode(&b[..2 * n]))
}

/// Vùng nhớ Windows điền vào, trong đó các con trỏ trỏ ngược lại chính nó. Lưu bằng u64 để đúng ranh giới 8 byte.
pub struct Blob(Vec<u64>);

impl Blob {
    pub fn new(bytes: usize) -> Blob {
        Blob(vec![0; bytes.div_ceil(8)])
    }
    pub fn len(&self) -> usize {
        self.0.len() * 8
    }
    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.0.as_ptr().cast(), self.len()) }
    }
    pub fn ptr(&mut self) -> *mut u8 {
        self.0.as_mut_ptr().cast()
    }
    pub fn clear(&mut self) {
        self.0.fill(0);
    }
    /// Chuỗi mà con trỏ ptr trỏ tới, nếu nó nằm trong vùng này.
    pub fn text(&self, ptr: u64) -> String {
        let base = self.0.as_ptr() as u64;
        match ptr.checked_sub(base) {
            Some(at) if (at as usize) < self.len() => text_z(&self.bytes()[at as usize..]),
            _ => String::new(),
        }
    }
}

/// Handle tự đóng khi dùng xong.
pub struct Handle(pub H);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub fn last_error() -> u32 {
    unsafe { GetLastError() }
}

/// Lỗi vừa xảy ra ở hàm tên name.
pub fn os_fail(name: &str) -> Fail {
    fail(last_error(), name)
}

/// Đổi mã lỗi của Windows, kể cả mã của COM, thành lỗi mà giao diện giải thích được.
pub fn fail(code: u32, name: &str) -> Fail {
    match if code >> 16 == 0x8007 { code & 0xffff } else { code } {
        ERROR_ACCESS_DENIED => Fail::Denied,
        2 | 3 | 1060 => Fail::Gone,
        1051 | 1052 | 1053 | 1061 | 1067 | 1068 | 1069 => Fail::Refused,
        1058 => Fail::Off,
        code => Fail::Os(code, name.into()),
    }
}

/// Kết quả của hàm trả về thẳng mã lỗi, 0 là thành công.
pub fn check(code: u32, name: &str) -> Result<(), Fail> {
    if code == 0 { Ok(()) } else { Err(fail(code, name)) }
}

/// Thư mục System32, hỏi từ Windows chứ không lấy từ biến môi trường.
pub static SYS_DIR: LazyLock<String> = LazyLock::new(|| {
    let mut buf = [0u16; 300];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    assert!(n > 0 && n < buf.len(), "không hỏi được thư mục hệ thống của Windows");
    from_wide(&buf[..n])
});

/// Thư mục Windows. Windows trả về "system32" hay "System32" tùy máy, nên cắt theo dấu \.
pub fn win_dir() -> &'static str {
    dir_of(&SYS_DIR)
}

/// Thư mục Windows dạng \Device\HarddiskVolume3\Windows. Trống nếu không hỏi được.
///
/// Không dùng C:\Windows: người dùng thường gán lại được ổ C: trong phiên của mình, khi đó một thư mục giả sẽ hiện thành
/// C:\Windows. Liên kết \SystemRoot do nhân tạo nên không sửa được.
pub static WINDOWS_NT: LazyLock<String> = LazyLock::new(|| {
    const BACKUP_SEMANTICS: u32 = 0x0200_0000; // cần có để mở thư mục
    open_file(r"\\?\GLOBALROOT\SystemRoot", 0, BACKUP_SEMANTICS).map_or(String::new(), |h| final_path(&h))
});

/// Mở một file hay thư mục có sẵn mà không cản chương trình khác đọc, ghi hay xóa nó.
pub fn open_file(path: &str, access: u32, flags: u32) -> Option<Handle> {
    const SHARE_ALL: u32 = 7;
    const OPEN_EXISTING: u32 = 3;
    let h = unsafe { CreateFileW(wide(path).as_ptr(), access, SHARE_ALL, 0, OPEN_EXISTING, flags, 0) };
    (h != INVALID).then_some(Handle(h))
}

pub const READ: u32 = 0x8000_0000;

/// Mở file chỉ đọc bằng đường dẫn của nhân, không qua tên ổ, vì tên ổ có thể bị gán lại.
pub fn open_nt(nt: &str) -> Option<Handle> {
    open_file(&format!(r"\\?\GLOBALROOT{nt}"), READ, 0)
}

impl Handle {
    /// Đọc vào buf, trả về số byte đọc được. Hết file thì là 0.
    pub fn read(&self, buf: &mut [u8]) -> Option<usize> {
        let mut n = 0;
        let ok = unsafe { ReadFile(self.0, buf.as_mut_ptr(), buf.len() as u32, &mut n, 0) };
        (ok != 0).then_some(n as usize)
    }
    /// Đọc tới khi đầy buf hoặc hết file.
    pub fn fill(&self, buf: &mut [u8]) -> Option<usize> {
        let mut got = 0;
        while got < buf.len() {
            match self.read(&mut buf[got..])? {
                0 => break,
                n => got += n,
            }
        }
        Some(got)
    }
    pub fn rewind(&self) {
        unsafe { SetFilePointerEx(self.0, 0, std::ptr::null_mut(), 0) };
    }
    /// Đọc cả file, từ chối file lớn hơn most.
    pub fn read_all(&self, most: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = vec![0; 64 << 10];
        loop {
            match self.read(&mut buf)? {
                0 => return Some(out),
                n => out.extend_from_slice(&buf[..n]),
            }
            if out.len() > most {
                return None;
            }
        }
    }
    pub fn stat(&self) -> Option<FileStat> {
        let mut st = FileStat::default();
        (unsafe { GetFileInformationByHandle(self.0, &mut st) } != 0).then_some(st)
    }
}

/// Chặn các DLL mà Windows tự nạp kèm khỏi thư mục chứa S-ware.exe. Gọi đầu tiên trong main.
pub fn harden() {
    const SEARCH_SYSTEM32: u32 = 0x800;
    unsafe { SetDefaultDllDirectories(SEARCH_SYSTEM32) };
}

/// SHA-256 của Windows, dùng lệnh băm có sẵn của CPU nên nhanh gấp nhiều lần `crate::sha`. Một ứng dụng Store có thể nặng
/// hàng trăm MB, băm chậm là máy nóng lên mỗi lần mở S-ware. Băm không được thì là None, không phải là "không khớp".
pub fn fast_sha256(data: &[u8]) -> Option<[u8; 32]> {
    const SHA256: H = 0x41;
    let mut out = [0; 32];
    let r = unsafe { BCryptHash(SHA256, std::ptr::null_mut(), 0, data.as_ptr(), data.len().try_into().ok()?, out.as_mut_ptr(), 32) };
    (r == 0).then_some(out)
}

#[test]
fn both_hashes_agree() {
    for n in [0, 1, 55, 56, 64, 1000, 64 << 10] {
        let b: Vec<u8> = (0..n).map(|i| (i * 7 % 251) as u8).collect();
        assert_eq!(fast_sha256(&b), Some(crate::sha::sha256(&b)), "{n}");
    }
}

/// Trả lại cho Windows phần bộ nhớ đã dùng xong mà bộ cấp phát còn giữ.
pub fn give_back_memory() {
    const OPTIMIZE: u32 = 3;
    unsafe { HeapSetInformation(0, OPTIMIZE, [1, 0].as_ptr(), 8) };
}

/// Chạy một công cụ có sẵn trong System32 và trả về những gì nó in ra. Dùng đường dẫn tuyệt đối và môi trường sạch, vì biến
/// môi trường của người dùng có thể đã bị sửa để trỏ sang chỗ khác.
pub fn run(limit: Duration, name: &str, args: &[&str]) -> Result<Vec<u8>, Fail> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(format!(r"{}\{name}", *SYS_DIR))
        .args(args)
        .current_dir(&*SYS_DIR)
        .env_clear()
        .env("SystemRoot", win_dir())
        .env("PATH", &*SYS_DIR)
        .env("WSL_UTF8", "1")
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Fail::Os(e.raw_os_error().unwrap_or(0) as u32, name.into()))?;
    let pipe = child.stdout.take();
    // Đọc ở luồng khác, để công cụ in nhiều không bị nghẽn và công cụ treo không giữ S-ware lại.
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(p) = pipe {
            let _ = p.take(4 << 20).read_to_end(&mut out);
        }
        out
    });
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(reader.join().unwrap_or_default()),
            Ok(Some(status)) => return Err(Fail::Os(status.code().unwrap_or(-1) as u32, name.into())),
            _ if Instant::now() > end => {
                let _ = child.kill();
                return Err(Fail::Slow);
            }
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Thư mục chứa path, không có dấu \ ở cuối.
pub fn dir_of(path: &str) -> &str {
    path.rfind('\\').map_or("", |i| &path[..i])
}

/// Đuôi file viết thường, kèm dấu chấm.
pub fn ext_of(path: &str) -> String {
    let name = crate::engine::text::file_name(path);
    name.rfind('.').map_or(String::new(), |i| name[i..].to_lowercase())
}

/// So phần đầu không phân biệt hoa thường, và không bao giờ cắt vào giữa một chữ.
pub fn cut_prefix<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

/// Thư mục con của Windows mà người dùng thường không ghi được. Không lấy cả C:\Windows, vì bên trong có những chỗ ai cũng
/// ghi được như Temp và Tasks.
const EXACT_DIRS: [&str; 13] = [
    r"",
    r"\System32",
    r"\SysWOW64",
    r"\System32\wbem",
    r"\System32\oobe",
    r"\System32\OpenSSH",
    r"\SysWOW64\wbem",
    r"\servicing",
    r"\System32\spool\drivers\x64\3",
    r"\Microsoft.NET\Framework64\v3.0\WPF",
    r"\Microsoft.NET\Framework\v3.0\WPF",
    r"\Microsoft.NET\Framework64\v4.0.30319",
    r"\Microsoft.NET\Framework\v4.0.30319",
];
const TREE_DIRS: [&str; 4] = [r"\SystemApps\", r"\ImmersiveControlPanel\", r"\WinSxS\", r"\System32\DriverStore\FileRepository\"];

/// File có nằm trong thư mục được Windows bảo vệ không. Không xác định được thư mục Windows thì trả về false: thà ghi thiếu
/// còn hơn nhận nhầm file giả.
pub fn in_system(root: &str, nt: &str) -> bool {
    if root.is_empty() {
        return false;
    }
    let Some(rest) = cut_prefix(nt, root).filter(|r| r.starts_with('\\')) else { return false };
    // Đường dẫn có ".." thì nơi nó trỏ tới không phải nơi nó ghi.
    if rest.split('\\').any(|p| p == ".." || p == ".") {
        return false;
    }
    let dir = dir_of(rest);
    EXACT_DIRS.iter().any(|d| dir.eq_ignore_ascii_case(d)) || TREE_DIRS.iter().any(|d| cut_prefix(rest, d).is_some_and(|r| !r.is_empty()))
}

/// Đổi qua lại giữa đường dẫn thiết bị và đường dẫn có tên ổ.
#[derive(Default)]
pub struct Drives {
    letter: HashMap<String, String>, // thiết bị viết thường -> "C:"
    root: HashMap<String, String>,   // "C:" -> thiết bị
}

pub fn drive_letters() -> impl Iterator<Item = String> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(move |i| mask & (1 << i) != 0).map(|i| format!("{}:", (b'A' + i) as char))
}

impl Drives {
    pub fn load() -> Drives {
        let mut d = Drives::default();
        let mut buf = [0u16; 1024];
        for name in drive_letters() {
            let n = unsafe { QueryDosDeviceW(wide(&name).as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
            if n > 0 {
                d.add(&name, &from_wide(&buf));
            }
        }
        d
    }

    /// Chỉ nhận ổ trỏ thẳng tới một thiết bị. Ổ do lệnh subst tạo ra trỏ vào giữa một thư mục và có thể dùng để dựng đường
    /// dẫn giả.
    pub fn add(&mut self, letter: &str, target: &str) {
        if let Some(rest) = target.strip_prefix(r"\Device\")
            && !rest.is_empty()
            && !rest.contains('\\')
        {
            self.letter.insert(target.to_lowercase(), letter.into());
            self.root.insert(letter.to_uppercase(), target.into());
        }
    }

    /// Đường dẫn có tên ổ, chỉ để hiển thị.
    pub fn dos(&self, nt: &str) -> String {
        if let Some(rest) = nt.strip_prefix(r"\Device\Mup\") {
            return format!(r"\\{rest}");
        }
        let Some(rest) = nt.strip_prefix(r"\Device\") else { return nt.into() };
        let Some(cut) = rest.find('\\') else { return nt.into() };
        let device = &nt[..nt.len() - rest.len() + cut];
        match self.letter.get(&device.to_lowercase()) {
            Some(l) => format!("{l}{}", &rest[cut..]),
            None => nt.into(),
        }
    }

    /// Đổi đường dẫn thường thành đường dẫn thiết bị. Phần nằm trong thư mục Windows đổi theo WINDOWS_NT, vì chữ cái ổ đĩa
    /// có thể bị gán lại. Trống nếu không đổi được.
    pub fn nt(&self, path: &str) -> String {
        if let Some(rest) = cut_prefix(path, win_dir()).filter(|r| r.starts_with('\\') && !WINDOWS_NT.is_empty()) {
            return format!("{}{rest}", *WINDOWS_NT);
        }
        if path.get(1..).is_some_and(|p| p.starts_with(r":\")) {
            return self.root.get(&path[..2].to_uppercase()).map_or(String::new(), |d| format!("{d}{}", &path[2..]));
        }
        match path.strip_prefix(r"\\") {
            Some(rest) if !rest.starts_with(r"?\") && !rest.starts_with(r".\") => format!(r"\Device\Mup\{rest}"),
            _ => String::new(),
        }
    }
}

/// File nằm trên máy khác. Mở nó là gửi tài khoản Windows tới máy đó, nên S-ware không tự mở: một mục khởi động trỏ tới máy
/// của kẻ xấu là đủ để lấy thông tin này.
pub fn on_network(nt: &str) -> bool {
    [r"\device\mup\", r"\device\lanmanredirector\", r"\device\webdavredirector\"].iter().any(|p| cut_prefix(nt, p).is_some())
}

/// Giờ hiện tại, mili giây Unix.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Mốc FILETIME sang mili giây Unix.
pub fn unix_ms(filetime: u64) -> i64 {
    (filetime / 10_000) as i64 - 11_644_473_600_000
}

/// Mốc thời gian quốc tế sang mili giây Unix. None nếu ngày giờ không có thật.
pub fn utc_ms(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16, ms: u16) -> Option<i64> {
    let s = SystemTime { year, month, day, hour, minute, second, ms, weekday: 0 };
    let mut f = FileTime::default();
    (unsafe { SystemTimeToFileTime(&s, &mut f) } != 0).then(|| unix_ms(f.get()))
}

fn from_unix(ms: i64) -> SystemTime {
    let ft = (ms.max(0) as u64 + 11_644_473_600_000) * 10_000;
    let mut s = SystemTime::default();
    unsafe { FileTimeToSystemTime(&FileTime { low: ft as u32, high: (ft >> 32) as u32 }, &mut s) };
    s
}

/// Ngày giờ ở nơi người dùng đang ở.
pub fn local_time(ms: i64) -> SystemTime {
    let mut out = SystemTime::default();
    unsafe { SystemTimeToTzSpecificLocalTime(0, &from_unix(ms), &mut out) };
    out
}

/// Số mili giây tính theo giờ địa phương sang mốc Unix thật.
pub fn from_local(ms: i64) -> i64 {
    let (local, mut u) = (from_unix(ms), SystemTime::default());
    if unsafe { TzSpecificLocalTimeToSystemTime(0, &local, &mut u) } == 0 {
        return 0;
    }
    utc_ms(u.year, u.month, u.day, u.hour, u.minute, u.second, u.ms).unwrap_or(0)
}

/// Đường dẫn thật của một file hay thư mục đang mở, dạng thiết bị, sau khi đi hết mọi liên kết.
pub fn final_path(h: &Handle) -> String {
    const VOLUME_NAME_NT: u32 = 2;
    let mut buf = vec![0u16; 600];
    loop {
        let n = unsafe { GetFinalPathNameByHandleW(h.0, buf.as_mut_ptr(), buf.len() as u32, VOLUME_NAME_NT) } as usize;
        if n < buf.len() {
            return from_wide(&buf[..n]);
        }
        buf.resize(n + 1, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_folder() {
        const ROOT: &str = r"\Device\HarddiskVolume3\Windows";
        for (path, want) in [
            (r"\System32\svchost.exe", true),
            (r"\system32\SVCHOST.EXE", true),
            (r"\explorer.exe", true),
            (r"\SystemApps\a\b.exe", true),
            (r"\System32\DriverStore\FileRepository\nv\nv.exe", true),
            (r"\Temp\a.exe", false),
            (r"\Tasks\a.exe", false),
            (r"\System32\Tasks\a.exe", false),
            (r"\System32\..\Temp\a.exe", false),
            (r"2\System32\svchost.exe", false),
            ("", false),
        ] {
            assert_eq!(in_system(ROOT, &format!("{ROOT}{path}")), want, "{path}");
        }
        assert!(!in_system(ROOT, r"\Device\HarddiskVolume9\Windows\System32\svchost.exe"), "ổ khác có thư mục trùng tên");
        assert!(!in_system("", r"\System32\svchost.exe"), "không biết thư mục Windows ở đâu thì không được nhận");
    }

    #[test]
    fn drive_names() {
        let mut d = Drives::default();
        d.add("C:", r"\Device\HarddiskVolume3");
        d.add("X:", r"\??\C:\gia-mao");
        d.add("Y:", r"\Device\HarddiskVolume3\gia-mao");
        assert_eq!(d.dos(r"\Device\HarddiskVolume3\a\b.exe"), r"C:\a\b.exe");
        assert_eq!(d.dos(r"\Device\harddiskvolume3\a.exe"), r"C:\a.exe");
        assert_eq!(d.dos(r"\Device\HarddiskVolume31\a.exe"), r"\Device\HarddiskVolume31\a.exe");
        assert_eq!(d.dos(r"\Device\Mup\may\chia\a.exe"), r"\\may\chia\a.exe");
        assert_eq!(d.nt(r"c:\a.exe"), r"\Device\HarddiskVolume3\a.exe");
        assert_eq!(d.nt(r"X:\a.exe"), "", "ổ do subst tạo ra không được tin");
        assert_eq!(d.nt(r"\\may\chia\a.exe"), r"\Device\Mup\may\chia\a.exe");
        assert_eq!(d.nt(r"\\?\C:\a.exe"), "");
        assert_eq!(d.nt("đường dẫn lạ"), "");
        assert!(on_network(r"\Device\Mup\may\a.exe") && !on_network(r"\Device\HarddiskVolume3\a.exe"));
    }

    #[test]
    fn windows_folder_is_known() {
        assert!(WINDOWS_NT.starts_with(r"\Device\"), "{}", *WINDOWS_NT);
        let nt = Drives::load().nt(&format!(r"{}\kernel32.dll", *SYS_DIR));
        assert!(in_system(&WINDOWS_NT, &nt) && open_nt(&nt).is_some(), "{nt}");
    }

    #[test]
    fn dates() {
        let at = utc_ms(2026, 12, 26, 3, 4, 5, 678).unwrap();
        assert_eq!(at, 1_798_254_245_678);
        assert_eq!(utc_ms(2026, 13, 1, 0, 0, 0, 0), None);
        let l = local_time(at);
        let local = utc_ms(l.year, l.month, l.day, l.hour, l.minute, l.second, l.ms).unwrap();
        assert_eq!(from_local(local), at);
    }

    #[test]
    fn broken_text() {
        assert_eq!(text_z(&[65, 0, 66, 0]), "", "thiếu ký tự kết thúc thì là dữ liệu cụt");
        assert_eq!(text_z(&[65, 0, 0, 0, 66, 0]), "A");
        assert_eq!((u32at(&[1, 2], 0), u64at(&[1; 8], 4)), (0, 0x01010101));
        assert_eq!(wide("a\0b"), [0]);
    }
}
