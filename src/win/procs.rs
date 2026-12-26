//! Danh sách tiến trình, dừng và tạm dừng.

use super::ffi::*;
use super::sys::*;
use crate::model::{Fail, Id};

const LENGTH_MISMATCH: u32 = 0xC000_0004;
const CLASS_PROCESSES: u32 = 5;

pub const TERMINATE: u32 = 0x0001;
pub const SUSPEND: u32 = 0x0800;
pub const QUERY: u32 = 0x1000; // PROCESS_QUERY_LIMITED_INFORMATION
pub const SYNC: u32 = 0x0010_0000;

// Vị trí các trường trong SYSTEM_PROCESS_INFORMATION và SYSTEM_THREAD_INFORMATION bản 64 bit. Đọc bằng vị trí thay vì ép
// kiểu, để kiểm tra được biên và test được bằng dữ liệu dựng sẵn.
const PROC_SIZE: usize = 256;
const THREAD_SIZE: usize = 80;
const OFF_THREADS: usize = 4;
const OFF_PRIVATE: usize = 8;
const OFF_CREATE: usize = 32;
const OFF_USER: usize = 40;
const OFF_KERNEL: usize = 48;
const OFF_NAME_LEN: usize = 56;
const OFF_NAME_PTR: usize = 64;
const OFF_PID: usize = 80;
const OFF_PARENT: usize = 88;
const OFF_HANDLES: usize = 96;
const OFF_WORKING: usize = 144;
const OFF_COMMIT: usize = 200;
const OFF_READ: usize = 232;
const OFF_WRITTEN: usize = 240;
const OFF_THREAD_STATE: usize = 68;
const OFF_THREAD_WAIT: usize = 72;
const WAITING: u32 = 5;
const WAIT_SUSPENDED: u32 = 5;

#[derive(Debug, Default)]
pub struct Raw<'a> {
    pub id: Id,
    pub parent: u32,
    pub threads: u32,
    pub handles: u32,
    pub cpu: u64,
    pub mem: u64,
    pub working: u64,
    pub commit: u64,
    pub read: u64,
    pub written: u64,
    pub name: &'a [u8], // UTF-16
    pub suspended: bool,
}

/// Duyệt danh sách tiến trình trong buf. base là địa chỉ của buf lúc Windows ghi vào, cần để đổi con trỏ tên thành vị trí.
fn parse<'a>(buf: &'a [u8], base: u64, mut each: impl FnMut(Raw<'a>)) -> Result<(), Fail> {
    let mut at = 0usize;
    loop {
        let b = buf.get(at..).filter(|b| b.len() >= PROC_SIZE).ok_or_else(|| Fail::Os(at as u32, "danh sách tiến trình bị cắt cụt".into()))?;
        let mut p = Raw {
            id: Id { pid: u64at(b, OFF_PID) as u32, start: u64at(b, OFF_CREATE) },
            parent: u64at(b, OFF_PARENT) as u32,
            threads: u32at(b, OFF_THREADS),
            handles: u32at(b, OFF_HANDLES),
            cpu: u64at(b, OFF_USER).wrapping_add(u64at(b, OFF_KERNEL)),
            mem: u64at(b, OFF_PRIVATE),
            working: u64at(b, OFF_WORKING),
            commit: u64at(b, OFF_COMMIT),
            read: u64at(b, OFF_READ),
            written: u64at(b, OFF_WRITTEN),
            ..Default::default()
        };
        let n = u16at(b, OFF_NAME_LEN) as usize;
        if let Some(from) = u64at(b, OFF_NAME_PTR).checked_sub(base).filter(|f| *f <= buf.len() as u64) {
            p.name = buf.get(from as usize..from as usize + n).unwrap_or(&[]);
        }
        // Chỉ coi là tạm dừng khi mọi luồng đều đứng yên.
        p.suspended = p.threads > 0
            && b.get(PROC_SIZE..PROC_SIZE + p.threads as usize * THREAD_SIZE).is_some_and(|all| {
                all.chunks_exact(THREAD_SIZE).all(|t| u32at(t, OFF_THREAD_STATE) == WAITING && u32at(t, OFF_THREAD_WAIT) == WAIT_SUSPENDED)
            });
        each(p);
        match u32at(b, 0) {
            0 => return Ok(()),
            next => at += next as usize,
        }
    }
}

/// Vùng đệm cho danh sách tiến trình, dùng lại giữa các lần chụp.
pub struct List {
    buf: Blob,
    used: usize,
}

impl List {
    pub fn new() -> List {
        List { buf: Blob::new(384 << 10), used: 0 }
    }

    /// Lấy cả danh sách bằng một lời gọi, không phải mở từng tiến trình.
    pub fn load(&mut self) -> Result<(), Fail> {
        for _ in 0..8 {
            let mut n = 0;
            let room = self.buf.len();
            match unsafe { NtQuerySystemInformation(CLASS_PROCESSES, self.buf.ptr().cast(), room as u32, &mut n) } {
                0 => {
                    self.used = room.min(n as usize);
                    return Ok(());
                }
                // Chừa dư vì tiến trình mới có thể sinh ra trước lần gọi kế tiếp.
                LENGTH_MISMATCH => self.buf = Blob::new(room.max(n as usize) + (64 << 10)),
                e => return Err(Fail::Os(e, "NtQuerySystemInformation".into())),
            }
        }
        Err(Fail::Busy)
    }

    pub fn each(&self, f: impl FnMut(Raw)) -> Result<(), Fail> {
        let b = self.buf.bytes();
        parse(&b[..self.used], b.as_ptr() as u64, f)
    }
}

/// Hỏi đường dẫn từ nhân, dùng được cả với tiến trình mà tài khoản này không mở nổi. Trống nếu không có file.
pub fn image_path(pid: u32) -> String {
    const CLASS_IMAGE_NAME: u32 = 88;
    let mut name = vec![0u16; 32 << 10];
    let mut q = ImageName { pid: pid as usize, length: 0, capacity: u16::MAX - 1, buffer: name.as_mut_ptr() };
    let st = unsafe { NtQuerySystemInformation(CLASS_IMAGE_NAME, (&raw mut q).cast(), size_of::<ImageName>() as u32, std::ptr::null_mut()) };
    if st != 0 { String::new() } else { name.get(..q.length as usize / 2).map_or(String::new(), String::from_utf16_lossy) }
}

/// Mở tiến trình chỉ theo PID, để hỏi thông tin.
pub fn open_pid(pid: u32, access: u32) -> Option<Handle> {
    let h = unsafe { OpenProcess(access, 0, pid) };
    (h != 0).then_some(Handle(h))
}

/// Mở đúng tiến trình đã hiện cho người dùng. Khi đã giữ handle thì PID không bị cấp lại nữa, nên từ lúc kiểm tra tới lúc hành
/// động không thể nhầm sang chương trình khác.
pub fn open_process(id: Id, access: u32) -> Result<Handle, Fail> {
    let h = open_pid(id.pid, access | QUERY).ok_or_else(|| match last_error() {
        ERROR_INVALID_PARAMETER => Fail::Gone, // PID không còn
        e => fail(e, "OpenProcess"),
    })?;
    let mut t = [FileTime::default(); 4];
    let [created, exited, kernel, user] = &mut t;
    if unsafe { GetProcessTimes(h.0, created, exited, kernel, user) } == 0 {
        return Err(os_fail("GetProcessTimes"));
    }
    if t[0].get() != id.start || t[1].get() != 0 {
        return Err(Fail::Gone);
    }
    Ok(h)
}

/// Mở tiến trình để dừng hoặc tạm dừng, từ chối những tiến trình không được đụng tới.
fn open_exact(id: Id, access: u32) -> Result<Handle, Fail> {
    let h = open_process(id, access)?;
    // Dừng tiến trình mà Windows đánh dấu "critical" sẽ gây màn hình xanh. Không hỏi được thì coi như có, vì cái giá của việc
    // đoán sai là mất dữ liệu.
    let mut critical = 0;
    if unsafe { IsProcessCritical(h.0, &mut critical) } == 0 || critical != 0 || id.pid == std::process::id() {
        return Err(Fail::Locked);
    }
    Ok(h)
}

pub fn stop(id: Id) -> Result<(), Fail> {
    let h = open_exact(id, TERMINATE | SYNC)?;
    if unsafe { TerminateProcess(h.0, 1) } == 0 {
        return Err(os_fail("TerminateProcess"));
    }
    // TerminateProcess trả về trước khi tiến trình đóng hẳn; chờ để báo đúng kết quả.
    if unsafe { WaitForSingleObject(h.0, 3000) } != 0 {
        return Err(Fail::Slow);
    }
    Ok(())
}

pub fn suspend(id: Id) -> Result<(), Fail> {
    let h = open_exact(id, SUSPEND)?;
    match unsafe { NtSuspendProcess(h.0) } {
        0 => Ok(()),
        e => Err(Fail::Os(e, "NtSuspendProcess".into())),
    }
}

pub fn resume(id: Id) -> Result<(), Fail> {
    let h = open_exact(id, SUSPEND)?;
    match unsafe { NtResumeProcess(h.0) } {
        0 => Ok(()),
        e => Err(Fail::Os(e, "NtResumeProcess".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u64 = 0x7ff6_0000_0000;

    fn put(b: &mut [u8], at: usize, v: &[u8]) {
        b[at..at + v.len()].copy_from_slice(v);
    }

    /// Dựng một mục như Windows trả về: phần đầu, các luồng, rồi tới tên.
    fn entry(at: usize, last: bool, pid: u32, parent: u32, name: &str, threads: &[(u32, u32)]) -> Vec<u8> {
        let u: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let name_at = PROC_SIZE + THREAD_SIZE * threads.len();
        let mut b = vec![0; (name_at + u.len()).next_multiple_of(8)];
        if !last {
            let n = b.len() as u32;
            put(&mut b, 0, &n.to_le_bytes());
        }
        put(&mut b, OFF_THREADS, &(threads.len() as u32).to_le_bytes());
        for (at, v) in [
            (OFF_PRIVATE, 4096),
            (OFF_CREATE, pid as u64 * 1000),
            (OFF_USER, 7),
            (OFF_KERNEL, 3),
            (OFF_NAME_PTR, BASE + (at + name_at) as u64),
            (OFF_PID, pid as u64),
            (OFF_PARENT, parent as u64),
        ] {
            put(&mut b, at, &v.to_le_bytes());
        }
        put(&mut b, OFF_NAME_LEN, &(u.len() as u16).to_le_bytes());
        for (i, (state, wait)) in threads.iter().enumerate() {
            put(&mut b, PROC_SIZE + THREAD_SIZE * i + OFF_THREAD_STATE, &state.to_le_bytes());
            put(&mut b, PROC_SIZE + THREAD_SIZE * i + OFF_THREAD_WAIT, &wait.to_le_bytes());
        }
        put(&mut b, name_at, &u);
        b
    }

    #[test]
    fn reads_list() {
        let (frozen, running) = ((WAITING, WAIT_SUSPENDED), (2, 0));
        let mut buf = entry(0, false, 4, 0, "System", &[running]);
        buf.extend(entry(buf.len(), false, 50, 4, "máy tính.exe", &[frozen, frozen]));
        buf.extend(entry(buf.len(), true, 60, 50, "b.exe", &[frozen, running]));
        let mut got = vec![];
        parse(&buf, BASE, |p| got.push(p)).unwrap();
        assert_eq!(got.len(), 3);
        let p = &got[1];
        assert_eq!((p.id.pid, p.parent, p.id.start, p.cpu, p.mem, p.threads), (50, 4, 50000, 10, 4096, 2));
        assert_eq!(decode(p.name), "máy tính.exe");
        assert_eq!(got.iter().map(|p| p.suspended).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    fn rejects_bad_data() {
        let good = entry(0, true, 50, 4, "a.exe", &[]);
        assert!(parse(&good[..100], BASE, |_| ()).is_err() && parse(&[], BASE, |_| ()).is_err());
        let mut far = good.clone();
        put(&mut far, 0, &(1u32 << 30).to_le_bytes());
        assert!(parse(&far, BASE, |_| ()).is_err(), "mục kế tiếp nằm ngoài vùng nhớ phải báo lỗi");
        for ptr in [0, BASE - 8, BASE + good.len() as u64 - 2, u64::MAX] {
            let mut bad = good.clone();
            put(&mut bad, OFF_NAME_PTR, &ptr.to_le_bytes());
            parse(&bad, BASE, |p| assert!(p.name.is_empty(), "con trỏ tên {ptr:#x} nằm ngoài vùng nhớ mà vẫn được đọc")).unwrap();
        }
        let mut many = good.clone();
        put(&mut many, OFF_THREADS, &(u32::MAX >> 1).to_le_bytes());
        parse(&many, BASE, |p| assert!(!p.suspended, "số luồng sai không được kết luận là tạm dừng")).unwrap();
    }
}
