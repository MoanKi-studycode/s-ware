//! Thứ gì đang chiếm ổ đĩa. Chỉ đọc danh sách thư mục, không mở file nào và không xóa gì.
//!
//! Con số là phần thật sự nằm trên ổ: file nén, file rỗng ruột và file chỉ có trên mạng tính theo chỗ chúng đang chiếm, và một
//! file mang nhiều tên (liên kết cứng) chỉ tính một lần.

use super::Machine;
use super::clean::{BelowNormal, Stop};
use super::ffi::*;
use super::sys::*;
use crate::model::{Fail, Place, Space, Volume};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Thứ nhỏ hơn chừng này được gộp chung. Một ổ có hàng trăm nghìn thư mục, giữ hết thì tốn cả trăm MB RAM.
pub const FLOOR: u64 = 10 << 20;
/// Ngoài thư mục Windows, chỉ file từ chừng này mới được dò tên thứ hai.
const LINKED: u64 = 1 << 20;

const DIRECTORY: u32 = 0x10;
const REPARSE_POINT: u32 = 0x400;
const ONLY_ONLINE: u32 = 0x1000 | 0x40000; // liệt kê thư mục này là bắt chương trình đồng bộ đi hỏi máy chủ

/// Một dòng trong danh sách thư mục.
struct Entry {
    name: String,
    bytes: u64,
    id: u64,
    at: i64,
    dir: bool,
}

/// Đọc một dòng của FILE_ID_BOTH_DIR_INFO. Trả về chỗ của dòng sau, 0 là hết. None trong phần đầu nghĩa là bỏ qua dòng này.
fn parse(b: &[u8]) -> (Option<Entry>, usize) {
    const HEAD: usize = 104;
    if b.len() < HEAD {
        return (None, 0);
    }
    let next = u32at(b, 0) as usize;
    let (attr, len, tag) = (u32at(b, 56), u32at(b, 60) as usize, u32at(b, 64));
    let Some(name) = b.get(HEAD..HEAD + len) else { return (None, 0) };
    let name = decode(name);
    let dir = attr & DIRECTORY != 0;
    // Liên kết và điểm nối dẫn tới chỗ khác, nơi mọi thứ đã hoặc sẽ được tính. Thư mục của OneDrive cũng mang cờ này nhưng
    // không phải liên kết, nên phải xem cả loại của nó.
    let link = attr & REPARSE_POINT != 0 && tag & 0x2000_0000 != 0;
    let skip = name == "." || name == ".." || dir && (link || attr & ONLY_ONLINE != 0);
    let bytes = if dir || link { 0 } else { u64at(b, 48) };
    ((!skip).then(|| Entry { name, bytes, id: u64at(b, 96), at: unix_ms(u64at(b, 24)), dir }), next)
}

/// Liệt kê một thư mục. Sai nghĩa là không xem được hết.
fn list(path: &str, buf: &mut Blob, out: &mut Vec<Entry>) -> bool {
    const LIST: u32 = 1;
    const FLAGS: u32 = 0x0200_0000 | 0x0020_0000; // mở được thư mục, và không đi theo liên kết
    const ID_BOTH: u32 = 10;
    const NO_MORE_FILES: u32 = 18;
    let Some(h) = open_file(path, LIST, FLAGS) else { return false };
    loop {
        if unsafe { GetFileInformationByHandleEx(h.0, ID_BOTH, buf.ptr().cast(), buf.len() as u32) } == 0 {
            return last_error() == NO_MORE_FILES;
        }
        let mut at = 0;
        loop {
            let (e, next) = parse(&buf.bytes()[at..]);
            out.extend(e);
            if next == 0 || at + next >= buf.len() {
                break;
            }
            at += next;
        }
    }
}

/// Một thư mục còn thư mục con chưa đo xong.
struct Open {
    parent: usize,
    left: usize,
    place: Place,
}

struct Todo {
    path: String,
    at: usize,
    system: bool,
}

#[derive(Default)]
struct Board {
    open: Vec<Open>,
    free: Vec<usize>, // chỗ trống trong open, để dùng lại
    todo: Vec<Todo>,
    later: Vec<Todo>,
    seen: HashSet<u64>, // file có thể mang nhiều tên
    blind: usize,
    done: Option<Place>,
}

impl Board {
    fn add(&mut self, x: Open) -> usize {
        match self.free.pop() {
            Some(i) => {
                self.open[i] = x;
                i
            }
            None => {
                self.open.push(x);
                self.open.len() - 1
            }
        }
    }

    /// Thư mục đã đo xong thì cộng vào thư mục mẹ, cứ thế lên tới gốc.
    fn close(&mut self, mut at: usize) {
        while self.open[at].left == 0 {
            let parent = self.open[at].parent;
            let mut p = std::mem::take(&mut self.open[at].place);
            p.inside.sort_by_key(|x| std::cmp::Reverse(x.bytes));
            p.inside.shrink_to_fit();
            if parent == usize::MAX {
                self.done = Some(p);
                return;
            }
            self.free.push(at);
            let up = &mut self.open[parent];
            up.left -= 1;
            up.place.take_in(p);
            at = parent;
        }
    }
}

impl Place {
    /// Thêm một thứ nằm ngay trong thư mục này. Thứ nhỏ chỉ còn lại con số.
    fn take_in(&mut self, x: Place) {
        self.bytes += x.bytes;
        self.files += x.files;
        self.at = self.at.max(x.at);
        if x.bytes >= FLOOR {
            self.inside.push(x);
        }
    }
}

struct Shared<'a> {
    board: Mutex<Board>,
    wake: Condvar,
    stop: &'a Stop,
    files: AtomicU64,
    bytes: AtomicU64,
    system: String, // thư mục Windows, viết thường
}

impl Shared<'_> {
    fn next(&self) -> Option<Todo> {
        let mut b = self.board.lock().unwrap();
        loop {
            if b.done.is_some() || self.stop.load(Relaxed) {
                self.wake.notify_all();
                return None;
            }
            if let Some(t) = b.todo.pop().or_else(|| b.later.pop()) {
                return Some(t);
            }
            // Có hẹn giờ để còn nhận ra người dùng đã bấm dừng.
            b = self.wake.wait_timeout(b, Duration::from_millis(100)).unwrap().0;
        }
    }

    fn work(&self) {
        let _low = BelowNormal::start();
        let (mut buf, mut found) = (Blob::new(64 << 10), vec![]);
        while let Some(t) = self.next() {
            let whole = list(&t.path, &mut buf, &mut found);
            let (mut files, mut bytes) = (0, 0);
            let mut b = self.board.lock().unwrap();
            b.blind += !whole as usize;
            for e in found.drain(..) {
                if e.dir {
                    let path = format!(r"{}\{}", t.path.trim_end_matches('\\'), e.name);
                    let low = path[4..].to_lowercase();
                    let system = t.system || low == self.system;
                    let place = Place { name: e.name.as_str().into(), dir: true, ..Default::default() };
                    let at = b.add(Open { parent: t.at, left: 1, place });
                    b.open[t.at].left += 1;
                    // Phần lớn WinSxS là tên thứ hai của file trong System32. Đo nó sau cùng thì nó chỉ còn phần của riêng nó.
                    let last = t.system && low.ends_with(r"\winsxs");
                    let next = Todo { path, at, system };
                    if last {
                        b.later.push(next)
                    } else {
                        b.todo.push(next)
                    }
                    continue;
                }
                let again = (t.system || e.bytes >= LINKED) && e.id != 0 && !b.seen.insert(e.id);
                let size = if again { 0 } else { e.bytes };
                (files, bytes) = (files + 1, bytes + size);
                let name = if size >= FLOOR { e.name.as_str().into() } else { Default::default() };
                b.open[t.at].place.take_in(Place { name, bytes: size, files: 1, at: e.at, ..Default::default() });
            }
            b.open[t.at].left -= 1;
            b.close(t.at);
            drop(b);
            self.files.fetch_add(files, Relaxed);
            self.bytes.fetch_add(bytes, Relaxed);
            self.wake.notify_all();
        }
    }
}

/// Đo một thư mục. seen nhận số file và số byte đã thấy.
fn measure(root: &str, system: &str, stop: &Stop, seen: &dyn Fn(u64, u64)) -> Result<(Place, usize), Fail> {
    let s = Shared { board: Mutex::default(), wake: Condvar::new(), stop, files: AtomicU64::new(0), bytes: AtomicU64::new(0), system: system.to_lowercase() };
    {
        let mut b = s.board.lock().unwrap();
        let at = b.add(Open { parent: usize::MAX, left: 1, place: Place { name: root.into(), dir: true, ..Default::default() } });
        b.todo.push(Todo { path: format!(r"\\?\{root}"), at, system: root.eq_ignore_ascii_case(system) });
    }
    // Ổ SSD trả lời nhiều câu hỏi cùng lúc. Quá bốn luồng thì không nhanh hơn mà máy bắt đầu khựng.
    let n = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4);
    std::thread::scope(|t| {
        let crew: Vec<_> = (0..n).map(|_| t.spawn(|| s.work())).collect();
        while !crew.iter().all(|c| c.is_finished()) {
            std::thread::sleep(Duration::from_millis(50));
            seen(s.files.load(Relaxed), s.bytes.load(Relaxed));
        }
    });
    let b = s.board.into_inner().unwrap();
    b.done.map(|p| (p, b.blind)).ok_or(Fail::Cancelled)
}

/// Các ổ nằm trong máy hoặc cắm vào máy. Ổ mạng thì không: đo nó là kéo dữ liệu qua mạng.
pub fn volumes() -> Vec<Volume> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let drives = Drives::load();
    let mut out = vec![];
    for name in drive_letters() {
        let root = wide(&format!(r"{name}\"));
        // Ổ do lệnh subst tạo ra chỉ là một thư mục của ổ khác.
        if drives.nt(&format!(r"{name}\")).is_empty() || !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, REMOVABLE | FIXED) {
            continue;
        }
        let (mut v, mut label) = (Volume { name: name.as_str().into(), ..Default::default() }, [0u16; 64]);
        unsafe {
            if GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &raw mut v.total as usize, &raw mut v.free as usize) == 0 {
                continue; // khe đọc thẻ đang trống, hoặc ổ còn khóa BitLocker
            }
            GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr() as usize, label.len() as u32, 0, 0, std::ptr::null_mut(), 0, 0);
        }
        v.label = from_wide(&label).as_str().into();
        v.system = win_dir().to_uppercase().starts_with(&name);
        out.push(v);
    }
    out
}

impl Machine {
    pub fn space(&self, drive: &str, stop: &Stop, seen: &dyn Fn(u64, u64)) -> Result<Space, Fail> {
        let volume = volumes().into_iter().find(|v| *v.name == *drive).ok_or(Fail::Gone)?;
        let (root, blind) = measure(&format!(r"{}\", volume.name), win_dir(), stop, seen)?;
        Ok(Space { volume, root, blind, at: now_ms() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const MB: usize = 1 << 20;

    struct Dir(String);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn measures_what_is_on_disk() {
        let d = Dir(std::env::temp_dir().join(format!("s-ware-test-space-{}", std::process::id())).to_string_lossy().into());
        let put = |name: &str, size: usize| {
            let path = format!(r"{}\{name}", d.0);
            fs::create_dir_all(dir_of(&path)).unwrap();
            fs::write(path, vec![7u8; size]).unwrap();
        };
        put(r"to\phim.mkv", 12 * MB);
        put(r"to\sau\sau\anh.raw", 11 * MB);
        for i in 0..5 {
            put(&format!(r"vun\{i}.bin"), 3 * MB);
        }
        put("le.txt", 10);
        fs::hard_link(format!(r"{}\to\phim.mkv", d.0), format!(r"{}\ten-khac.mkv", d.0)).unwrap();
        let link = format!(r"{}\noi", d.0);
        let made = std::process::Command::new(format!(r"{}\cmd.exe", *SYS_DIR)).args(["/d", "/c", "mklink", "/j", &link, &format!(r"{}\to", d.0)]).output();
        assert!(made.unwrap().status.success() && fs::exists(format!(r"{link}\phim.mkv")).unwrap());

        let (p, blind) = measure(&d.0, r"C:\khong-co", &Stop::new(false), &|_, _| ()).unwrap();
        fs::remove_dir(link).unwrap();
        assert_eq!((p.files, blind), (9, 0), "điểm nối thư mục thì không đi vào");
        let near = |a: u64, mb: usize| a.abs_diff((mb * MB) as u64) < 100_000;
        assert!(near(p.bytes, 38), "file mang hai tên chỉ tính một lần: {}", p.bytes);
        let find = |p: &Place, name: &str| p.inside.iter().find(|x| &*x.name == name).cloned();
        let vun = find(&p, "vun").unwrap();
        assert!(vun.inside.is_empty() && vun.files == 5 && near(vun.bytes, 15), "file nhỏ chỉ còn con số");
        let raw = find(&find(&find(&find(&p, "to").unwrap(), "sau").unwrap(), "sau").unwrap(), "anh.raw").unwrap();
        assert!(!raw.dir && near(raw.bytes, 11) && raw.at > 0);
        assert!(p.inside.is_sorted_by_key(|x| std::cmp::Reverse(x.bytes)));
        assert_eq!(measure(&d.0, "", &Stop::new(true), &|_, _| ()).unwrap_err(), Fail::Cancelled);
    }

    #[test]
    fn folder_entries() {
        let row = |attr: u32, tag: u32, name: &str| {
            let mut b = vec![0u8; 104];
            b[48..56].copy_from_slice(&4096u64.to_le_bytes());
            b[56..60].copy_from_slice(&attr.to_le_bytes());
            b[60..64].copy_from_slice(&(name.len() as u32 * 2).to_le_bytes());
            b[64..68].copy_from_slice(&tag.to_le_bytes());
            b.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            b
        };
        let got = |attr, tag, name| parse(&row(attr, tag, name)).0;
        assert!(got(DIRECTORY, 0, "..").is_none());
        assert!(got(DIRECTORY | REPARSE_POINT, 0xA000_0003, "noi").is_none(), "điểm nối");
        assert!(got(DIRECTORY | REPARSE_POINT, 0x9000_001A, "OneDrive").unwrap().dir, "thư mục đồng bộ không phải liên kết");
        assert!(got(DIRECTORY | 0x40000, 0, "xa").is_none(), "liệt kê thư mục chỉ có trên mạng là gọi mạng");
        assert_eq!(got(REPARSE_POINT, 0xA000_000C, "l").unwrap().bytes, 0, "file liên kết không chiếm chỗ");
        assert_eq!(got(0, 0, "a").unwrap().bytes, 4096);
        // Dữ liệu cụt thì dừng, không đọc lố.
        let mut b = row(0, 0, "abc");
        b.truncate(106);
        assert!(parse(&b).0.is_none() && parse(&b[..50]).0.is_none());
    }

    /// Đo thử mọi ổ trên máy này. Chỉ đọc nên chạy ở đâu cũng được: cargo test --release -- --ignored --nocapture space_speed
    #[test]
    #[ignore]
    fn space_speed() {
        for v in volumes() {
            let start = std::time::Instant::now();
            let (p, blind) = measure(&format!(r"{}\", v.name), win_dir(), &Stop::new(false), &|_, _| ()).unwrap();
            let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
            fn count(p: &Place) -> usize {
                1 + p.inside.iter().map(count).sum::<usize>()
            }
            println!(
                "{} {:.1}s: {} file, {:.1} GB / {:.1} GB đang dùng, {blind} thư mục không xem được, giữ {} mục",
                v.name,
                start.elapsed().as_secs_f64(),
                p.files,
                gb(p.bytes),
                gb(v.total - v.free),
                count(&p)
            );
            for x in p.inside.iter().take(8) {
                println!("   {:8.2} GB  {}", gb(x.bytes), x.name);
                for y in x.inside.iter().take(4) {
                    println!("      {:8.2} GB  {}", gb(y.bytes), y.name);
                }
            }
        }
    }
}
