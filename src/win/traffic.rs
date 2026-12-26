//! Đếm riêng byte gửi và byte nhận của từng tiến trình, chỉ khi người dùng bật.
//!
//! Số có sẵn của Windows chỉ là một tổng. Tách được hai chiều thì phải nghe sự kiện mạng của nhân (ETW), và Windows chỉ cho quản
//! trị viên nghe. Vì vậy có một S-ware thứ hai chạy bằng quyền quản trị, chỉ làm đúng việc đếm: nó cộng số byte vào một vùng nhớ
//! chung rồi thoát khi người dùng tắt hoặc khi S-ware chính đóng. Nó không đọc nội dung gói tin; sự kiện không có phần đó.
//!
//! Vùng nhớ không có tên và do bên quyền thường tạo. Bên quyền cao chỉ nhân bản handle mà bên kia đã có sẵn, nên không ai mượn nó
//! để ghi vào chỗ vốn không ghi được.

use super::change::{exit_code, launch_elevated, read_exit};
use super::detail::is_elevated;
use super::ffi::*;
use super::procs::{image_path, open_pid};
use super::sys::*;
use crate::model::Fail;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::time::{Duration, Instant};

/// Tên việc trong tham số của tiến trình có quyền quản trị. Theo sau là PID và handle của bên gọi.
pub const JOB: &str = "!mang:";

const SESSION: &str = "S-ware network";
const KERNEL_NETWORK: Guid = Guid(0x7DD42A49, 0x5329, 0x4832, [0x8D, 0xFD, 0x43, 0xD9, 0x79, 0x15, 0x3A, 0x88]);

// ---- Vùng nhớ chung ----

const STATE: usize = 0;
const STOP: usize = 1;
const HEAD: usize = 8;
const SLOTS: usize = 8192; // dư nhiều so với số tiến trình từng dùng mạng; Windows cấp lại PID cũ
const SLOT: usize = 3; // PID, byte gửi, byte nhận
const WORDS: usize = HEAD + SLOTS * SLOT;
const BYTES: usize = WORDS * 8;

struct Page {
    section: Handle,
    at: *const AtomicU64,
}

// Chỉ đụng tới vùng nhớ qua số nguyên tử, nên dùng được từ nhiều luồng và nhiều tiến trình.
unsafe impl Send for Page {}
unsafe impl Sync for Page {}

impl Page {
    fn new() -> Result<Page, Fail> {
        const READ_WRITE: u32 = 4;
        let h = unsafe { CreateFileMappingW(-1, 0, READ_WRITE, 0, BYTES as u32, std::ptr::null()) };
        if h == 0 { Err(os_fail("CreateFileMapping")) } else { Page::map(Handle(h)) }
    }

    fn map(section: Handle) -> Result<Page, Fail> {
        const WRITE_READ: u32 = 2 | 4;
        // Vùng nhỏ hơn BYTES thì Windows từ chối, nên không đọc ghi ra ngoài được.
        let at = unsafe { MapViewOfFile(section.0, WRITE_READ, 0, 0, BYTES) };
        if at.is_null() { Err(os_fail("MapViewOfFile")) } else { Ok(Page { section, at: at.cast() }) }
    }

    fn words(&self) -> &[AtomicU64] {
        unsafe { std::slice::from_raw_parts(self.at, WORDS) }
    }

    /// Ô của một tiến trình. Bên đếm là bên duy nhất thêm ô mới, nên PID đã ghi thì không đổi nữa.
    fn slot(&self, pid: u32, add: bool) -> Option<&[AtomicU64]> {
        const TRIES: usize = 64;
        if pid == 0 {
            return None;
        }
        let first = pid as usize / 4; // PID luôn chia hết cho 4
        for i in 0..TRIES {
            let s = &self.words()[HEAD + (first + i) % SLOTS * SLOT..][..SLOT];
            match s[0].load(Acquire) {
                0 if add => {
                    s[0].store(pid as u64, Release);
                    return Some(s);
                }
                0 => return None,
                p if p == pid as u64 => return Some(s),
                _ => {}
            }
        }
        None
    }

    fn add(&self, f: Flow) {
        if let Some(s) = self.slot(f.pid, true) {
            s[if f.out { 1 } else { 2 }].fetch_add(f.size as u64, Relaxed);
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe { UnmapViewOfFile(self.at.cast_mut().cast()) };
    }
}

// ---- Bên quyền thường ----

/// Đang đếm. Thả ra thì bên có quyền quản trị tự thoát.
pub struct Tap {
    page: Page,
    helper: Handle,
}

impl Tap {
    pub fn start() -> Result<Tap, Fail> {
        const PATIENCE: Duration = Duration::from_secs(20);
        let page = Page::new()?;
        let helper = launch_elevated(&format!("{JOB}{}:{}", std::process::id(), page.section.0))?;
        let tap = Tap { page, helper };
        let end = Instant::now() + PATIENCE;
        while tap.page.words()[STATE].load(Acquire) == 0 {
            if !tap.alive() {
                let mut code = 1;
                unsafe { GetExitCodeProcess(tap.helper.0, &mut code) };
                return Err(read_exit(code, 0).1.err().unwrap_or(Fail::Slow));
            }
            if Instant::now() > end {
                return Err(Fail::Slow);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(tap)
    }

    pub fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.helper.0, 0) != 0 }
    }

    /// Tổng byte đã gửi và đã nhận từ lúc bật.
    pub fn of(&self, pid: u32) -> (u64, u64) {
        self.page.slot(pid, false).map_or((0, 0), |s| (s[1].load(Relaxed), s[2].load(Relaxed)))
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.page.words()[STOP].store(1, Release);
    }
}

// ---- Bên có quyền quản trị ----

/// Đếm tới khi được bảo dừng hoặc bên gọi thoát. Trả về mã thoát của tiến trình.
pub fn run_job(arg: &str) -> i32 {
    exit_code(0, serve(arg))
}

fn serve(arg: &str) -> Result<(), Fail> {
    const DUP_HANDLE: u32 = 0x40;
    const SYNCHRONIZE: u32 = 0x10_0000;
    const SAME_ACCESS: u32 = 2;
    let (pid, handle) = arg.split_once(':').ok_or(Fail::Gone)?;
    let (pid, handle): (u32, H) = (pid.parse().map_err(|_| Fail::Gone)?, handle.parse().map_err(|_| Fail::Gone)?);
    // Handle âm là handle giả, chỉ vào chính tiến trình hoặc luồng.
    if handle <= 0 {
        return Err(Fail::Gone);
    }
    if !is_elevated() {
        return Err(Fail::Denied);
    }
    let caller = open_pid(pid, DUP_HANDLE | SYNCHRONIZE).ok_or(Fail::Denied)?;
    // Giữ handle của bên gọi rồi mới hỏi đường dẫn, để PID không kịp được cấp cho chương trình khác.
    if !image_path(pid).eq_ignore_ascii_case(&image_path(std::process::id())) {
        return Err(Fail::Denied);
    }
    let mut mine = 0;
    if unsafe { DuplicateHandle(caller.0, handle, GetCurrentProcess(), &mut mine, 0, 0, SAME_ACCESS) } == 0 {
        return Err(os_fail("DuplicateHandle"));
    }
    let page = Page::map(Handle(mine))?;
    listen(&page, || unsafe { WaitForSingleObject(caller.0, 500) } == 0)
}

/// Phiên nghe của Windows. Phiên sống lâu hơn tiến trình tạo ra nó, nên phải luôn được đóng.
struct Session;

impl Session {
    fn start() -> Result<Session, Fail> {
        Session::end(); // bản trước có thể đã bị dừng ngang và để phiên lại
        let mut h = 0;
        let mut p = props();
        check(unsafe { StartTraceW(&mut h, wide(SESSION).as_ptr(), p.ptr().cast()) }, "StartTrace")?;
        let s = Session; // từ đây lỗi giữa chừng thì phiên vẫn được đóng
        const ENABLE: u32 = 1;
        const INFORMATION: u8 = 4;
        const V4_V6: u64 = 0x10 | 0x20;
        check(unsafe { EnableTraceEx2(h, &KERNEL_NETWORK, ENABLE, INFORMATION, V4_V6, 0, 0, 0) }, "EnableTraceEx2")?;
        Ok(s)
    }
    fn end() {
        const STOP_SESSION: u32 = 1;
        unsafe { ControlTraceW(0, wide(SESSION).as_ptr(), props().ptr().cast(), STOP_SESSION) };
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        Session::end();
    }
}

/// EVENT_TRACE_PROPERTIES, theo sau là chỗ trống để Windows ghi tên phiên.
fn props() -> Blob {
    const SIZE: usize = size_of::<TraceProps>();
    const TRACED_GUID: u32 = 0x2_0000;
    const REAL_TIME: u32 = 0x100;
    let mut b = Blob::new(SIZE + 1024);
    let size = b.len() as u32;
    let p = TraceProps {
        size,
        clock: 1,
        flags: TRACED_GUID,
        buffer_kb: 64,
        least: 4,
        most: 32,
        mode: REAL_TIME,
        flush: 1,
        name_at: SIZE as u32,
        ..Default::default()
    };
    unsafe { b.ptr().cast::<TraceProps>().write(p) };
    b
}

/// Nghe tới khi over trả về true, hoặc bên kia bật cờ dừng.
fn listen(page: &Page, over: impl Fn() -> bool) -> Result<(), Fail> {
    const REAL_TIME: u32 = 0x100;
    const EVENT_RECORD: u32 = 0x1000_0000;
    let session = Session::start()?;
    let name = wide(SESSION);
    let mut log = TraceLog {
        logger: name.as_ptr(),
        mode: REAL_TIME | EVENT_RECORD,
        on_event: Some(on_event),
        context: (&raw const *page).cast(),
        ..unsafe { std::mem::zeroed() }
    };
    let h = unsafe { OpenTraceW(&mut log) };
    if h == u64::MAX {
        return Err(os_fail("OpenTrace"));
    }
    std::thread::scope(|s| {
        // ProcessTrace giữ luồng này tới khi phiên bị đóng.
        let feed = s.spawn(move || unsafe { ProcessTrace(&h, 1, 0, 0) });
        page.words()[STATE].store(1, Release);
        // S-ware ở một phiên đăng nhập khác có thể vừa giành lấy phiên nghe; khi đó feed tự xong.
        while page.words()[STOP].load(Acquire) == 0 && !feed.is_finished() {
            if over() {
                break;
            }
        }
        drop(session);
        _ = feed.join();
        unsafe { CloseTrace(h) };
    });
    Ok(())
}

extern "system" fn on_event(r: *const EventRecord) {
    // Windows chỉ gọi hàm này trong lúc ProcessTrace chạy, khi vùng nhớ chung vẫn còn.
    let r = unsafe { &*r };
    if r.provider != KERNEL_NETWORK || r.data.is_null() || r.context.is_null() {
        return;
    }
    let data = unsafe { std::slice::from_raw_parts(r.data, r.data_len as usize) };
    if let Some(f) = Flow::read(r.id, data) {
        unsafe { &*r.context.cast::<Page>() }.add(f);
    }
}

#[derive(Debug, PartialEq)]
struct Flow {
    pid: u32,
    size: u32,
    out: bool,
}

impl Flow {
    /// Đọc một sự kiện gửi hoặc nhận dữ liệu. Dữ liệu chạy vòng trong máy thì bỏ qua, vì nó không đi qua card mạng.
    fn read(id: u16, b: &[u8]) -> Option<Flow> {
        // TCP rồi UDP, số lẻ sau là IPv6.
        let (out, wide) = match id {
            10 | 42 => (true, false),
            11 | 43 => (false, false),
            26 | 58 => (true, true),
            27 | 59 => (false, true),
            _ => return None,
        };
        let n = if wide { 16 } else { 4 };
        let (to, from) = (b.get(8..8 + n)?, b.get(8 + n..8 + 2 * n)?);
        const LOCAL6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        if to == from || (wide && to == LOCAL6) || (!wide && to[0] == 127) {
            return None;
        }
        Some(Flow { pid: u32at(b, 0), size: u32at(b, 4), out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::live::on_ci;
    use std::process::Command;

    #[test]
    fn reads_events() {
        let v4 = |to: [u8; 4], from: [u8; 4]| [&1234u32.to_le_bytes()[..], &1500u32.to_le_bytes(), &to, &from, &[0; 20]].concat();
        let far = v4([1, 1, 1, 1], [192, 168, 1, 5]);
        for (id, out) in [(10, true), (11, false), (42, true), (43, false)] {
            assert_eq!(Flow::read(id, &far), Some(Flow { pid: 1234, size: 1500, out }), "{id}");
        }
        assert_eq!(Flow::read(12, &far), None, "mở kết nối không phải dữ liệu");
        assert_eq!(Flow::read(10, &far[..12]), None, "sự kiện cụt");
        assert_eq!(Flow::read(10, &v4([127, 0, 0, 1], [127, 0, 0, 1])), None);
        assert_eq!(Flow::read(10, &v4([192, 168, 1, 5], [192, 168, 1, 5])), None, "tự nói với chính mình");
        let v6 = |to: [u8; 16], from: [u8; 16]| [&8u32.to_le_bytes()[..], &9u32.to_le_bytes(), &to, &from, &[0; 20]].concat();
        let mut me = [0; 16];
        me[15] = 1;
        assert_eq!(Flow::read(26, &v6([0x20; 16], [0x21; 16])), Some(Flow { pid: 8, size: 9, out: true }));
        assert_eq!(Flow::read(59, &v6([0x20; 16], [0x21; 16])), Some(Flow { pid: 8, size: 9, out: false }));
        assert_eq!(Flow::read(27, &v6(me, me)), None);
        assert_eq!(Flow::read(26, &far[..36]), None);
    }

    #[test]
    fn counts_each_process() {
        let page = Page::new().unwrap();
        // 4 và 4 + 4 * SLOTS rơi vào cùng một ô.
        let twin = 4 + 4 * SLOTS as u32;
        for (pid, size, out) in [(4, 10, true), (twin, 7, false), (4, 5, true), (4, 3, false), (0, 99, true)] {
            page.add(Flow { pid, size, out });
        }
        let of = |pid| page.slot(pid, false).map(|s| (s[1].load(Relaxed), s[2].load(Relaxed)));
        assert_eq!((of(4), of(twin), of(8), of(0)), (Some((15, 3)), Some((0, 7)), None, None));
    }

    /// Bảng đầy hoặc bị ghi bậy thì chỉ thiếu số, không treo và không đọc ra ngoài.
    #[test]
    fn full_table() {
        let page = Page::new().unwrap();
        page.words().iter().for_each(|w| w.store(u64::MAX, Relaxed));
        page.add(Flow { pid: u32::MAX, size: 1, out: true });
        assert!(page.slot(u32::MAX, true).is_none());
    }

    /// Nhờ curl có sẵn của Windows tải một trang rồi xem số đếm được, qua đúng đường mà tiến trình có quyền quản trị đi.
    #[test]
    #[ignore = "chỉ chạy trên máy ảo của GitHub"]
    fn live_split() {
        on_ci();
        let sessions = || Command::new(format!(r"{}\logman.exe", *SYS_DIR)).args(["query", "-ets"]).output().unwrap().stdout;
        let has = || String::from_utf8_lossy(&sessions()).contains(SESSION);
        let page = Page::new().unwrap();
        let order = format!("{}:{}", std::process::id(), page.section.0);
        let work = std::thread::spawn(move || serve(&order));
        while page.words()[STATE].load(Acquire) == 0 {
            assert!(!work.is_finished(), "{:?}", work.join());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(has());
        let mut curl = Command::new(format!(r"{}\curl.exe", *SYS_DIR)).args(["-sL", "-o", "NUL", "https://github.com"]).spawn().unwrap();
        let pid = curl.id();
        assert!(curl.wait().unwrap().success());
        let of = || page.slot(pid, false).map_or((0, 0), |s| (s[1].load(Relaxed), s[2].load(Relaxed)));
        let end = Instant::now() + Duration::from_secs(10);
        while of().1 < 50_000 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100)); // Windows gom sự kiện rồi mới giao, chậm nhất một giây
        }
        let (up, down) = of();
        println!("curl gửi {up}, nhận {down}");
        assert!(up > 300 && down > 50_000 && down > 3 * up, "gửi {up}, nhận {down}");
        page.words()[STOP].store(1, Release);
        assert_eq!(work.join().unwrap(), Ok(()));
        assert!(!has(), "phiên nghe phải được đóng, nếu không Windows cứ ghi mãi");
    }

    #[test]
    fn bad_orders() {
        for arg in ["", "1", "1:", "a:b", "1:0", "4:-1", "99999999999:4"] {
            assert_eq!(serve(arg), Err(Fail::Gone), "{arg}");
        }
        if !is_elevated() {
            assert_eq!(serve("4:4"), Err(Fail::Denied));
        }
    }
}
