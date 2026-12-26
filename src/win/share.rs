//! Vùng nhớ chung giữa S-ware và một S-ware khác chạy bằng quyền quản trị, để bên kia trả lời được nhiều hơn một mã thoát.
//!
//! Vùng nhớ không có tên và do bên quyền thường tạo. Bên quyền cao chỉ nhân bản handle mà bên kia đã có sẵn, nên không ai mượn nó
//! để ghi vào chỗ vốn không ghi được.

use super::detail::is_elevated;
use super::ffi::*;
use super::procs::{image_path, open_pid};
use super::sys::*;
use crate::model::Fail;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};

pub struct Shared {
    section: Handle,
    at: *const AtomicU64,
    count: usize,
}

// Chỉ đụng tới vùng nhớ qua số nguyên tử, nên dùng được từ nhiều luồng và nhiều tiến trình.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    /// Tạo vùng gồm count ô, tất cả bằng 0.
    pub fn new(count: usize) -> Result<Shared, Fail> {
        const READ_WRITE: u32 = 4;
        let h = unsafe { CreateFileMappingW(-1, 0, READ_WRITE, 0, (count * 8) as u32, std::ptr::null()) };
        if h == 0 { Err(os_fail("CreateFileMapping")) } else { Shared::map(Handle(h), count) }
    }

    fn map(section: Handle, count: usize) -> Result<Shared, Fail> {
        const WRITE_READ: u32 = 2 | 4;
        // Vùng nhỏ hơn thế thì Windows từ chối, nên không đọc ghi ra ngoài được.
        let at = unsafe { MapViewOfFile(section.0, WRITE_READ, 0, 0, count * 8) };
        if at.is_null() { Err(os_fail("MapViewOfFile")) } else { Ok(Shared { section, at: at.cast(), count }) }
    }

    pub fn words(&self) -> &[AtomicU64] {
        unsafe { std::slice::from_raw_parts(self.at, self.count) }
    }

    /// Phần tham số nói cho bên có quyền cao biết vùng nhớ nằm ở đâu.
    pub fn order(&self) -> String {
        format!("{}:{}", std::process::id(), self.section.0)
    }

    /// Phía có quyền quản trị: nhận vùng nhớ theo tham số. Trả thêm handle của bên gọi, để biết lúc nó thoát.
    pub fn adopt(order: &str, count: usize) -> Result<(Handle, Shared), Fail> {
        const DUP_HANDLE: u32 = 0x40;
        const SYNCHRONIZE: u32 = 0x10_0000;
        const SAME_ACCESS: u32 = 2;
        let (pid, handle) = order.split_once(':').ok_or(Fail::Gone)?;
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
        Ok((caller, Shared::map(Handle(mine), count)?))
    }

    /// Ghi một đoạn chữ. Ô đầu giữ độ dài và được ghi sau cùng.
    pub fn put_text(&self, s: &str) -> Result<(), Fail> {
        let (head, body) = self.words().split_first().ok_or(Fail::Refused)?;
        if s.len() > body.len() * 8 {
            return Err(Fail::Refused);
        }
        for (w, b) in body.iter().zip(s.as_bytes().chunks(8)) {
            let mut one = [0; 8];
            one[..b.len()].copy_from_slice(b);
            w.store(u64::from_le_bytes(one), Relaxed);
        }
        head.store(s.len() as u64, Release);
        Ok(())
    }

    pub fn text(&self) -> Option<String> {
        let (head, body) = self.words().split_first()?;
        let n = head.load(Acquire) as usize;
        if n > body.len() * 8 {
            return None;
        }
        let mut b: Vec<u8> = body[..n.div_ceil(8)].iter().flat_map(|w| w.load(Relaxed).to_le_bytes()).collect();
        b.truncate(n);
        String::from_utf8(b).ok()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        unsafe { UnmapViewOfFile(self.at.cast_mut().cast()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_text() {
        let s = Shared::new(4).unwrap();
        assert_eq!(s.text().as_deref(), Some(""));
        for t in ["ổ đĩa", "12345678", "vừa khít hai", ""] {
            s.put_text(t).unwrap();
            assert_eq!(s.text().as_deref(), Some(t));
        }
        assert_eq!(s.put_text(&"x".repeat(25)), Err(Fail::Refused));
        s.words()[0].store(u64::MAX, Relaxed);
        assert_eq!(s.text(), None, "độ dài bịa ra không được làm đọc ra ngoài");
    }

    #[test]
    fn bad_orders() {
        for arg in ["", "1", "1:", "a:b", "1:0", "4:-1", "99999999999:4"] {
            assert_eq!(Shared::adopt(arg, 8).err(), Some(Fail::Gone), "{arg}");
        }
        if !is_elevated() {
            assert_eq!(Shared::adopt("4:4", 8).err(), Some(Fail::Denied));
        }
    }
}
