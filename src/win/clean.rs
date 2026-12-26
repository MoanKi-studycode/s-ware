//! Đo và dọn file thừa, quét file lạ, đưa vào Thùng rác.
//!
//! Phần này xóa file nên được viết theo hướng thà bỏ sót còn hơn xóa nhầm:
//!   - chỉ đụng tới vài thư mục mà Windows và trình duyệt dùng để chứa đồ tạm, lấy đường dẫn từ Windows chứ không nhận từ giao
//!     diện;
//!   - xóa bằng chính file đang mở, sau khi hỏi Windows đường dẫn thật của nó, nên liên kết trỏ ra ngoài không dẫn việc xóa đi
//!     chỗ khác được;
//!   - một thư mục con chỉ bị xóa khi mọi thứ trong nó đều cũ và không file nào đang mở.

use super::Machine;
use super::com::{Com, MULTI_THREADED, hr};
use super::deep::is_program;
use super::ffi::*;
use super::identity::inspect;
use super::paths::*;
use super::sys::*;
use crate::engine::text::among;
use crate::model::{Fail, Junk, Stray};
use std::collections::HashSet;
use std::fs::{DirEntry, Metadata};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};

const DAY: i64 = 86_400_000;
const TEMP_AGE: i64 = 7 * DAY; // bằng Disk Cleanup của Windows
const CACHE_AGE: i64 = 30 * DAY;

/// Người dùng đã bấm hủy.
pub type Stop = AtomicBool;

fn stopped(stop: &Stop) -> Result<(), Fail> {
    if stop.load(Ordering::Relaxed) { Err(Fail::Cancelled) } else { Ok(()) }
}

/// Hạ mức ưu tiên của luồng đang chạy, để quét ổ đĩa không làm khựng thứ người dùng đang mở.
pub(super) struct BelowNormal;

impl BelowNormal {
    pub(super) fn start() -> Self {
        unsafe { SetThreadPriority(GetCurrentThread(), -1) };
        BelowNormal
    }
}

impl Drop for BelowNormal {
    fn drop(&mut self) {
        unsafe { SetThreadPriority(GetCurrentThread(), 0) };
    }
}

/// Một thư mục chứa đồ thừa.
#[derive(Default, Clone)]
struct Dump {
    kind: &'static str,
    base: String, // thư mục của tài khoản chứa nó, theo lời Windows
    dir: String,
    age: i64,          // phải cũ chừng này mới được xóa
    exe: &'static str, // trình duyệt sở hữu; nó đang mở thì để yên
    name: &'static str,
}

/// Liên kết, điểm nối thư mục và file chỉ có trên mạng.
fn odd(m: &Metadata) -> bool {
    const REPARSE_POINT: u32 = 0x400;
    m.file_attributes() & REPARSE_POINT != 0
}

fn entries(dir: &str) -> Vec<DirEntry> {
    std::fs::read_dir(dir).map(|d| d.flatten().collect()).unwrap_or_default()
}

fn name_of(e: &DirEntry) -> Option<String> {
    e.file_name().into_string().ok() // tên không đổi được sang chữ thì không đụng tới
}

fn subfolders(dir: &str) -> Vec<String> {
    entries(dir).iter().filter(|e| e.metadata().is_ok_and(|m| m.is_dir() && !odd(&m))).filter_map(name_of).collect()
}

/// Các chỗ chứa đồ thừa có thể có trên máy.
fn dumps(local: &str, low: &str) -> Vec<Dump> {
    if local.is_empty() {
        return vec![];
    }
    let old = |kind, dir, age| Dump { kind, base: local.into(), dir, age, ..Default::default() };
    let mut out = vec![
        old("temp", format!(r"{local}\Temp"), TEMP_AGE),
        old("crash", format!(r"{local}\CrashDumps"), TEMP_AGE),
        old("crash", format!(r"{local}\Microsoft\Windows\WER\ReportArchive"), TEMP_AGE),
        old("crash", format!(r"{local}\Microsoft\Windows\WER\ReportQueue"), TEMP_AGE),
    ];
    for d in ["D3DSCache", r"NVIDIA\DXCache", r"NVIDIA\GLCache", r"AMD\DxCache", r"AMD\DxcCache", r"AMD\VkCache", r"AMD\GLCache"] {
        out.push(old("shader", format!(r"{local}\{d}"), CACHE_AGE));
    }
    if !low.is_empty() {
        for d in [r"NVIDIA\PerDriverVersion\DXCache", r"Intel\ShaderCache", r"AMD\DxCache"] {
            out.push(Dump { base: low.into(), ..old("shader", format!(r"{low}\{d}"), CACHE_AGE) });
        }
    }
    for (name, exe, dir) in [
        ("Google Chrome", "chrome.exe", r"Google\Chrome\User Data"),
        ("Microsoft Edge", "msedge.exe", r"Microsoft\Edge\User Data"),
        ("Brave", "brave.exe", r"BraveSoftware\Brave-Browser\User Data"),
        ("Cốc Cốc", "browser.exe", r"CocCoc\Browser\User Data"),
    ] {
        for profile in subfolders(&format!(r"{local}\{dir}")) {
            // Chỉ có bộ nhớ đệm. Cookie, mật khẩu, lịch sử và dữ liệu của trang web nằm ở thư mục khác.
            for c in [r"Cache\Cache_Data", r"Code Cache\js", r"Code Cache\wasm", "GPUCache"] {
                out.push(Dump { exe, name, ..old("browser", format!(r"{local}\{dir}\{profile}\{c}"), 0) });
            }
        }
    }
    let firefox = format!(r"{local}\Mozilla\Firefox\Profiles");
    for profile in subfolders(&firefox) {
        out.push(Dump { exe: "firefox.exe", name: "Mozilla Firefox", ..old("browser", format!(r"{firefox}\{profile}\cache2\entries"), 0) });
    }
    out
}

/// Một file, hoặc một thư mục cùng mọi thứ bên trong, nằm ngay dưới dump. Xóa cả heap hoặc để nguyên cả heap, vì chương trình
/// đang chạy từ thư mục tạm mà mất vài file thì hỏng. Đường dẫn tính từ dump.
#[derive(Default)]
struct Heap {
    files: Vec<(String, u64)>,
    dirs: Vec<String>, // từ ngoài vào trong
    bytes: u64,
    newest: i64,
    whole: bool, // đã xem được hết, không có liên kết và không có file chỉ đọc
}

fn gather(root: &str, name: String, meta: Metadata, stop: &Stop) -> Heap {
    const READ_ONLY: u32 = 0x1;
    let mut h = Heap { whole: true, ..Default::default() };
    let mut todo = vec![(name, meta)];
    while let Some((path, m)) = todo.pop() {
        if odd(&m) || stop.load(Ordering::Relaxed) {
            h.whole = false;
            return h;
        }
        // Bộ cài giải nén ra file mang ngày sửa rất cũ, nên phải xét cả lúc file được tạo trên máy này.
        h.newest = h.newest.max(unix_ms(m.last_write_time().max(m.creation_time())));
        if !m.is_dir() {
            h.bytes += m.len();
            // Windows không cho xóa file chỉ đọc, cũng không cho biết nó có đang mở không. Xóa phần còn lại thì chỉ làm hỏng
            // thứ đang nguyên vẹn, ví dụ một kho mã đặt tạm ở đó.
            h.whole &= m.file_attributes() & READ_ONLY == 0;
            h.files.push((path, m.len()));
            continue;
        }
        let Ok(list) = std::fs::read_dir(format!(r"{root}\{path}")) else {
            h.whole = false;
            return h;
        };
        for e in list {
            let Some((name, meta)) = e.ok().and_then(|e| Some((name_of(&e)?, e.metadata().ok()?))) else {
                h.whole = false;
                return h;
            };
            todo.push((format!(r"{path}\{name}"), meta));
        }
        h.dirs.push(path);
    }
    h
}

/// Đường dẫn thật của dump. None nếu nó, hoặc một thư mục nằm giữa nó và thư mục của tài khoản, đã bị đổi thành liên kết trỏ đi
/// nơi khác: thứ ở nơi đó không chắc là đồ thừa.
fn real_dir(d: &Dump) -> Option<String> {
    let real = |path: &str| open_file(path, 0, BACKUP_SEMANTICS).map(|h| final_path(&h)).filter(|r| !r.is_empty());
    let want = real(&d.base)? + d.dir.strip_prefix(&d.base)?;
    real(&d.dir).filter(|r| r.to_lowercase() == want.to_lowercase())
}

/// Duyệt từng heap trong một dump.
fn each_heap(d: &Dump, stop: &Stop, mut f: impl FnMut(Heap)) -> Result<(), Fail> {
    if real_dir(d).is_none() {
        return Ok(());
    }
    for e in entries(&d.dir) {
        stopped(stop)?;
        if let (Some(name), Ok(m)) = (name_of(&e), e.metadata())
            && !odd(&m)
        {
            f(gather(&d.dir, name, m, stop));
        }
    }
    stopped(stop)
}

impl Machine {
    /// Đo phần dọn được. seen nhận số file đã xem.
    pub fn junk(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Junk>, Fail> {
        let _low = BelowNormal::start();
        let mut out = ["temp", "crash", "shader", "browser", "bin"].map(|kind| Junk { kind, ..Default::default() });
        let mut total = 0;
        for d in dumps(&folder(&LOCAL), &folder(&LOCAL_LOW)) {
            let x = out.iter_mut().find(|x| x.kind == d.kind).unwrap();
            if !d.exe.is_empty() && self.running(d.exe) {
                if std::fs::symlink_metadata(&d.dir).is_ok() && !x.open.iter().any(|n| n == d.name) {
                    x.open.push(d.name.into());
                }
                continue;
            }
            each_heap(&d, stop, |h| {
                total += h.files.len();
                seen(total);
                if !h.whole || now_ms() - h.newest < d.age {
                    x.kept += h.bytes;
                } else {
                    x.bytes += h.bytes;
                    x.files += h.files.len();
                }
            })?;
        }
        (out[4].bytes, out[4].files) = bin_size();
        Ok(out.into())
    }

    /// Dọn các loại trong list, vốn là kết quả đo mà người dùng đã xem. Trả về số byte đã giải phóng, kể cả khi dừng giữa chừng.
    pub fn clean(&self, list: &[Junk], stop: &Stop) -> (u64, Result<(), Fail>) {
        let _low = BelowNormal::start();
        let bin = list.iter().find(|x| x.kind == "bin");
        // Thùng rác không có tuổi để xét. Thứ vừa được bỏ vào thêm thì người dùng chưa đồng ý mất nó.
        if bin.is_some_and(|x| bin_size() != (x.bytes, x.files)) {
            return (0, Err(Fail::Stale));
        }
        let mut freed = 0;
        for d in dumps(&folder(&LOCAL), &folder(&LOCAL_LOW)) {
            if !list.iter().any(|x| x.kind == d.kind) || !d.exe.is_empty() && self.running(d.exe) {
                continue;
            }
            if let Err(e) = sweep(&d, stop, &mut freed) {
                return (freed, Err(e));
            }
        }
        if bin.is_some() {
            const QUIET: u32 = 1 | 2 | 4; // không hỏi, không hiện tiến độ, không kêu
            let (before, _) = bin_size();
            let _com = Com::start(MULTI_THREADED);
            let r = hr(unsafe { SHEmptyRecycleBinW(0, std::ptr::null(), QUIET) }, "SHEmptyRecycleBin");
            let (after, _) = bin_size();
            if after < before {
                freed += before - after;
            } else if before > 0 && r.is_err() {
                return (freed, r);
            }
        }
        (freed, Ok(()))
    }
}

pub(super) fn bin_size() -> (u64, usize) {
    let mut q = BinInfo { size: size_of::<BinInfo>() as u32, ..Default::default() };
    if unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut q) } != 0 { (0, 0) } else { (q.bytes as u64, q.count as usize) }
}

const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const DELETE: u32 = 0x0001_0000;

/// Mở mà không cho ai dùng chung. Thư viện đang được nạp hoặc file đang mở ở bất kỳ đâu đều làm phép thử này hỏng.
fn open_alone(path: &str, access: u32) -> Option<Handle> {
    const OPEN_EXISTING: u32 = 3;
    let path = wide(&format!(r"\\?\{path}"));
    let h = unsafe { CreateFileW(path.as_ptr(), access, 0, 0, OPEN_EXISTING, OPEN_REPARSE_POINT | BACKUP_SEMANTICS, 0) };
    (h != INVALID).then_some(Handle(h))
}

/// File đang mở, hoặc thư mục mà một chương trình đang đứng trong đó. Bị từ chối quyền thì không biết chắc, nên cũng coi là có.
fn in_use(path: &str) -> bool {
    const READ_WRITE: u32 = 0xC000_0000;
    open_alone(path, READ_WRITE | DELETE).is_none()
}

/// Xóa đúng thứ nằm ở root\path. real là đường dẫn thật của root. Thư mục chỉ xóa được khi đã rỗng, nên file vừa được thêm vào
/// không mất theo.
fn remove(root: &str, real: &str, path: &str) -> bool {
    const DISPOSITION: u32 = 4;
    let Some(h) = open_alone(&format!(r"{root}\{path}"), DELETE) else { return false };
    if final_path(&h).to_lowercase() != format!(r"{real}\{path}").to_lowercase() {
        return false; // một thư mục ở giữa vừa bị đổi thành liên kết
    }
    let gone = 1u8;
    unsafe { SetFileInformationByHandle(h.0, DISPOSITION, (&raw const gone).cast(), 1) != 0 }
}

/// Xóa các heap đã đủ cũ trong một dump.
fn sweep(d: &Dump, stop: &Stop, freed: &mut u64) -> Result<(), Fail> {
    let Some(real) = real_dir(d) else { return Ok(()) };
    each_heap(d, stop, |h| {
        let mut all = h.files.iter().map(|(f, _)| f).chain(&h.dirs);
        if !h.whole || now_ms() - h.newest < d.age || all.any(|f| in_use(&format!(r"{}\{f}", d.dir))) {
            return;
        }
        for (f, size) in &h.files {
            if remove(&d.dir, &real, f) {
                *freed += size;
            }
        }
        // Từ trong ra ngoài: thư mục con luôn được ghi sau thư mục chứa nó.
        for dir in h.dirs.iter().rev() {
            remove(&d.dir, &real, dir);
        }
    })
}

// ---- Truy quét ----

/// Một thư mục mà người dùng thường ghi được, nơi mã độc hay đặt mình vào vì không cần quyền quản trị.
struct Spot {
    dir: String,
    depth: usize,
    lair: bool, // phần mềm bình thường không đặt file chạy ngay tại đây
    docs: bool, // có thể chứa file tải về, nên xem cả file đội lốt tài liệu
}

const PROGRAMS: &str = ".exe .scr .com .pif .cpl";
const SCRIPTS: &str = ".bat .cmd .js .vbs";
// Không có .tmp, .dat hay .log: nhiều bộ cài thật (như Inno Setup) chạy từ file .tmp.
const PAPERS: &str = ".pdf .doc .docx .xls .xlsx .jpg .jpeg .png .gif .txt .mp4 .mp3 .zip .rar";

fn spots() -> Vec<Spot> {
    let spot = |dir: String, depth, lair, docs| Spot { dir, depth, lair, docs };
    let mut out = vec![
        spot(folder(&LOCAL), 3, true, false),
        spot(folder(&LOCAL) + r"\Temp", 3, false, true),
        spot(folder(&ROAMING), 3, true, false),
        spot(folder(&LOCAL_LOW), 3, true, false),
        spot(folder(&PROGRAM_DATA), 3, true, false),
        spot(folder(&PUBLIC), 4, true, true),
        spot(folder(&DOWNLOADS), 3, false, true),
        spot(folder(&DESKTOP), 2, false, true),
        spot(folder(&PROFILE), 1, true, true),
        spot(folder(&STARTUP), 1, false, true),
        spot(folder(&COMMON_STARTUP), 1, false, true),
    ];
    out.retain(|s| s.dir.len() > 3 && s.dir.as_bytes()[1] == b':');
    out
}

/// File trông thế nào với việc truy quét.
enum Look {
    Program,
    Posing, // mang đuôi tài liệu, phải xem nội dung
    Skip,
}

fn look(name: &str, docs: bool) -> Look {
    let ext = ext_of(name);
    if ext.is_empty() {
        return Look::Skip;
    }
    // Kịch bản chỉ đáng xét khi giấu đuôi thật sau một đuôi tài liệu, như "hoa don.pdf   .js".
    let stem = name[..name.rfind('.').unwrap_or(0)].trim_end();
    if among(PROGRAMS, &ext) || among(SCRIPTS, &ext) && among(PAPERS, &ext_of(stem)) {
        Look::Program
    } else if docs && among(PAPERS, &ext) {
        Look::Posing
    } else {
        Look::Skip
    }
}

fn hunt_in(s: &Spot, stop: &Stop, found: &mut dyn FnMut(Stray), saw: &mut dyn FnMut()) -> Result<(), Fail> {
    const HIDDEN: u32 = 0x2;
    const ONLY_ONLINE: u32 = 0x1000 | 0x40000 | 0x400000;
    let mut todo = vec![(s.dir.clone(), 1)];
    while let Some((dir, depth)) = todo.pop() {
        for e in entries(&dir) {
            stopped(stop)?;
            let (Some(name), Ok(m)) = (name_of(&e), e.metadata()) else { continue };
            let path = format!(r"{dir}\{name}");
            if m.is_dir() {
                if !odd(&m) && depth < s.depth {
                    todo.push((path, depth + 1));
                }
                continue;
            }
            if odd(&m) {
                continue;
            }
            saw();
            let posing = match look(&name, s.docs) {
                Look::Skip => continue,
                Look::Program => false,
                Look::Posing => true,
            };
            // Đọc file chỉ có trên mạng là bắt OneDrive tải nó về.
            if m.file_attributes() & ONLY_ONLINE != 0 || posing && !open_file(&path, READ, 0).is_some_and(|h| is_program(&h)) {
                continue;
            }
            let hidden = m.file_attributes() & HIDDEN != 0;
            found(Stray { path: path.into(), hidden, lair: s.lair && depth == 1, posing, ..Default::default() });
        }
    }
    Ok(())
}

impl Machine {
    pub fn hunt(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Stray>, Fail> {
        let _low = BelowNormal::start();
        let p = Paths::new();
        let (mut total, mut out, mut done) = (0, vec![], HashSet::new());
        for s in spots() {
            if on_network(&p.drives.nt(&s.dir)) {
                continue;
            }
            hunt_in(
                &s,
                stop,
                &mut |mut x| {
                    let nt = p.drives.nt(&x.path);
                    // Temp nằm trong Local nên một file có thể gặp hai lần.
                    if !nt.is_empty() && done.insert(x.path.to_lowercase()) {
                        x.file = Some(inspect(&nt, self.files.last(&nt)));
                        out.push(x);
                    }
                },
                &mut || {
                    total += 1;
                    seen(total);
                },
            )?;
        }
        Ok(out)
    }

    /// Chuyển file vào Thùng rác.
    pub fn trash(&self, x: &Stray) -> Result<(), Fail> {
        let m = std::fs::symlink_metadata(&*x.path).ok().filter(|m| m.is_file() && !odd(m)).ok_or(Fail::Gone)?;
        // Không còn là file người dùng đã xem.
        if !x.file.as_ref().is_some_and(|f| f.size == m.len() as i64 && f.modified == unix_ms(m.last_write_time())) {
            return Err(Fail::Changed);
        }
        // Windows vẫn chuyển được file đang chạy, nhưng chương trình thì chạy tiếp.
        if self.running_from(&x.path) {
            return Err(Fail::InUse);
        }
        const TRASH: u32 = 3;
        const SHARING: i32 = 0x20;
        let flags = 0x4 | 0x10 | 0x40 | 0x400 | 0x4000; // im lặng, không hỏi, giữ để khôi phục, không báo lỗi, hỏi nếu mất hẳn
        let mut from = wide(&x.path);
        from.push(0); // danh sách kết thúc bằng hai ký tự NUL
        let mut op = FileOp { action: TRASH, from: from.as_ptr(), flags, ..unsafe { std::mem::zeroed() } };
        let code = {
            let _com = Com::start(MULTI_THREADED);
            unsafe { SHFileOperationW(&mut op) }
        };
        if std::fs::symlink_metadata(&*x.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            return Ok(());
        }
        Err(if op.aborted != 0 {
            Fail::Declined
        } else if code == SHARING {
            Fail::InUse
        } else {
            Fail::Denied
        })
    }
}

/// Mở trang của Windows. Địa chỉ cố định trong mã nên không ai chèn thêm được gì.
pub fn settings(page: &str) -> Result<(), Fail> {
    const SHOW_NORMAL: i32 = 1;
    let url = match page {
        "storage" => "ms-settings:storagesense",
        "defender" => "windowsdefender://threat/",
        _ => return Err(Fail::Gone),
    };
    let none = std::ptr::null();
    let r = unsafe { ShellExecuteW(0, wide("open").as_ptr(), wide(url).as_ptr(), none, none, SHOW_NORMAL) };
    if r <= 32 { Err(os_fail("ShellExecute")) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Thư mục riêng của một test, tự xóa khi xong.
    struct Dir(String);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("s-ware-test-{name}-{}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            Dir(d.to_string_lossy().into())
        }
        fn put(&self, name: &str, body: &[u8]) -> String {
            let path = format!(r"{}\{name}", self.0);
            fs::create_dir_all(dir_of(&path)).unwrap();
            fs::write(&path, body).unwrap();
            path
        }
        fn has(&self, name: &str) -> bool {
            fs::exists(format!(r"{}\{name}", self.0)).unwrap()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn clean(d: &Dir, age: i64) -> u64 {
        let mut freed = 0;
        sweep(&Dump { base: d.0.clone(), dir: format!(r"{}\dump", d.0), age, ..Default::default() }, &Stop::new(false), &mut freed).unwrap();
        freed
    }

    #[test]
    fn sweep_removes_only_old_and_closed() {
        let d = Dir::new("sweep");
        d.put(r"dump\a.tmp", b"123");
        d.put(r"dump\goi\x\b.tmp", b"45");
        assert_eq!(clean(&d, DAY), 0, "file vừa tạo chưa đủ cũ");
        assert!(d.has(r"dump\a.tmp"));

        let open = d.put(r"dump\dang-mo\c.tmp", b"6");
        d.put(r"dump\dang-mo\d.tmp", b"7");
        let held = open_file(&open, READ, 0).unwrap();
        assert_eq!(clean(&d, 0), 5);
        assert!(d.has("dump") && !d.has(r"dump\a.tmp") && !d.has(r"dump\goi"));
        assert!(d.has(r"dump\dang-mo\c.tmp") && d.has(r"dump\dang-mo\d.tmp"), "một file đang mở thì giữ nguyên cả thư mục");
        drop(held);
        // Chương trình đang đứng trong thư mục thì sắp cần tới file ở đó, dù chưa mở file nào.
        let inside = open_file(&format!(r"{}\dump\dang-mo", d.0), READ, BACKUP_SEMANTICS).unwrap();
        assert_eq!(clean(&d, 0), 0);
        drop(inside);
        assert_eq!(clean(&d, 0), 2);
    }

    #[test]
    fn sweep_keeps_folders_with_read_only_files() {
        let d = Dir::new("read-only");
        let locked = d.put(r"dump\kho\a.idx", b"1");
        d.put(r"dump\kho\b.txt", b"23");
        let set = |on| {
            let mut p = fs::metadata(&locked).unwrap().permissions();
            p.set_readonly(on);
            fs::set_permissions(&locked, p).unwrap();
        };
        set(true);
        let freed = clean(&d, 0);
        let kept = d.has(r"dump\kho\a.idx") && d.has(r"dump\kho\b.txt");
        set(false); // để thư mục của test xóa được
        assert!(freed == 0 && kept, "không xóa được hết thì phải giữ hết");
        assert_eq!(clean(&d, 0), 3);
    }

    #[test]
    fn sweep_ignores_moved_parents() {
        let d = Dir::new("moved");
        d.put(r"quy\cache\anh.jpg", b"gia dinh");
        fs::create_dir_all(format!(r"{}\local", d.0)).unwrap();
        let link = format!(r"{}\local\hang", d.0);
        let made =
            std::process::Command::new(format!(r"{}\cmd.exe", *SYS_DIR)).args(["/d", "/c", "mklink", "/j", &link, &format!(r"{}\quy", d.0)]).output().unwrap();
        assert!(made.status.success() && fs::exists(format!(r"{link}\cache\anh.jpg")).unwrap());
        let x = Dump { base: format!(r"{}\local", d.0), dir: format!(r"{link}\cache"), ..Default::default() };
        let (mut freed, mut seen) = (0, 0);
        sweep(&x, &Stop::new(false), &mut freed).unwrap();
        each_heap(&x, &Stop::new(false), |_| seen += 1).unwrap();
        assert!(freed == 0 && seen == 0 && d.has(r"quy\cache\anh.jpg"), "thư mục mẹ là liên kết thì không đo và không dọn");
        fs::remove_dir(link).unwrap();
    }

    #[test]
    fn sweep_never_follows_links() {
        let d = Dir::new("link");
        d.put(r"quy\anh.jpg", b"gia dinh");
        d.put(r"dump\goi\a.tmp", b"1");
        // Điểm nối thư mục, loại liên kết mà người dùng thường tạo được.
        let made = std::process::Command::new(format!(r"{}\cmd.exe", *SYS_DIR))
            .args(["/d", "/c", "mklink", "/j", &format!(r"{}\dump\goi\lien-ket", d.0), &format!(r"{}\quy", d.0)])
            .output()
            .unwrap();
        assert!(made.status.success() && d.has(r"dump\goi\lien-ket\anh.jpg"));
        assert_eq!(clean(&d, 0), 0);
        assert!(d.has(r"quy\anh.jpg") && d.has(r"dump\goi\a.tmp"), "có liên kết thì để nguyên cả thư mục");
        // Thư mục bị tráo thành liên kết ngay trước lúc xóa.
        let real = final_path(&open_file(&format!(r"{}\dump", d.0), 0, BACKUP_SEMANTICS).unwrap());
        assert!(!remove(&format!(r"{}\dump", d.0), &real, r"goi\lien-ket\anh.jpg"));
        assert!(d.has(r"quy\anh.jpg"));
        fs::remove_dir(format!(r"{}\dump\goi\lien-ket", d.0)).unwrap();
    }

    #[test]
    fn hunt_files() {
        let d = Dir::new("hunt");
        let mut exe = vec![0u8; 256];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 128;
        exe[128..132].copy_from_slice(b"PE\0\0");
        for (name, body) in [
            ("a.exe", &exe[..]),
            ("hoa don.pdf", &exe),
            ("that.pdf", b"%PDF"),
            ("MZ.txt", b"MZ la gi"),
            ("thu.pdf   .js", b"x"),
            ("app.js", b"x"),
            (r"sau\b.scr", &exe),
            (r"sau\sau\sau\c.exe", &exe),
            ("setup.tmp", &exe),
        ] {
            d.put(name, body);
        }
        let mut got = vec![];
        let mut count = 0;
        let s = Spot { dir: d.0.clone(), depth: 2, lair: true, docs: true };
        hunt_in(&s, &Stop::new(false), &mut |x| got.push((x.path[d.0.len() + 1..].to_string(), x.lair, x.posing)), &mut || count += 1).unwrap();
        got.sort();
        let want = [("a.exe", true, false), ("hoa don.pdf", true, true), (r"sau\b.scr", false, false), ("thu.pdf   .js", true, false)];
        assert_eq!(got, want.map(|(n, l, p)| (n.to_string(), l, p)));
        assert_eq!(count, 8);
        assert_eq!(hunt_in(&s, &Stop::new(true), &mut |_| (), &mut || ()), Err(Fail::Cancelled));
    }

    #[test]
    fn dumps_never_touch_user_data() {
        let d = Dir::new("dumps");
        d.put(r"Google\Chrome\User Data\Default\Cookies", b"x");
        for x in dumps(&d.0, "") {
            assert!(x.dir.starts_with(&d.0), "{}", x.dir);
            assert!(!x.dir.ends_with("Default") && !x.dir.contains("Cookies") && !x.dir.contains("Login"), "{}", x.dir);
            assert!(x.age > 0 || !x.exe.is_empty(), "{}", x.dir);
            assert!(!x.base.is_empty() && x.dir.starts_with(&x.base), "{}", x.dir);
        }
        assert!(dumps("", "").is_empty(), "không biết thư mục ở đâu thì không dọn gì");
    }
}
