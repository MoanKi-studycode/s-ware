//! Cửa sổ đang mở của các chương trình khác, và biểu tượng của file.

use super::ffi::*;
use super::sys::{from_wide, wide};
use crate::model::Str;
use std::collections::HashMap;

#[derive(Clone, Default)]
pub struct Shown {
    pub title: Str,
    pub hung: bool,
}

unsafe extern "system" fn collect(h: H, out: isize) -> i32 {
    unsafe { (*(out as *mut Vec<H>)).push(h) };
    1
}

/// Cửa sổ chính của từng tiến trình, theo cách Alt+Tab chọn cửa sổ để hiện.
pub fn windows(out: &mut HashMap<u32, Shown>) {
    const OWNER: u32 = 4;
    const EX_STYLE: i32 = -20;
    const TOOL_WINDOW: isize = 0x80;
    const CLOAKED: u32 = 14;
    let mut all: Vec<H> = Vec::with_capacity(512);
    let mut old = std::mem::take(out);
    unsafe {
        EnumWindows(collect, &raw mut all as isize);
        let core = wide("Windows.UI.Core.CoreWindow");
        let mut buf = [0u16; 256];
        for h in all {
            if IsWindowVisible(h) == 0 || GetWindow(h, OWNER) != 0 || GetWindowLongPtrW(h, EX_STYLE) & TOOL_WINDOW != 0 {
                continue;
            }
            let mut hidden = 0u32; // cửa sổ ở màn hình nền ảo khác, hoặc ứng dụng Store đang ngủ
            DwmGetWindowAttribute(h, CLOAKED, (&raw mut hidden).cast(), 4);
            if hidden != 0 {
                continue;
            }
            // Tiêu đề lấy từ nhân, không phải hỏi chương trình kia, nên chương trình bị treo cũng không làm S-ware chờ.
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                continue;
            }
            let title = from_wide(&buf[..n as usize]);
            let n = GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32);
            let class = from_wide(&buf[..n.max(0) as usize]);
            if class == "Progman" {
                continue; // màn hình nền
            }
            let mut at = h;
            if class == "ApplicationFrameWindow" {
                // Khung chung của ứng dụng Store, chương trình thật nằm bên trong.
                let inner = FindWindowExW(h, 0, core.as_ptr(), std::ptr::null());
                if inner != 0 {
                    at = inner;
                }
            }
            let mut pid = 0;
            GetWindowThreadProcessId(at, &mut pid);
            if pid == 0 || out.contains_key(&pid) {
                continue; // cửa sổ đứng trước là cửa sổ dùng gần nhất
            }
            // Dùng lại chuỗi cũ khi tiêu đề không đổi, để không xin bộ nhớ mới mỗi nhịp.
            let title = old.remove(&pid).map(|o| o.title).filter(|t| **t == *title).unwrap_or_else(|| title.into());
            out.insert(pid, Shown { title, hung: IsHungAppWindow(h) != 0 });
        }
    }
}

/// Biểu tượng của file, tự hủy khi không dùng nữa.
pub struct Icon(pub H);

unsafe impl Send for Icon {}

impl Icon {
    pub fn of(path: &str, size: i32) -> Option<Icon> {
        let (mut h, mut id) = (0, 0);
        let n = unsafe { PrivateExtractIconsW(wide(path).as_ptr(), 0, size, size, &mut h, &mut id, 1, 0) };
        (n != 0 && n != u32::MAX && h != 0).then_some(Icon(h))
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe { DestroyIcon(self.0) };
    }
}
